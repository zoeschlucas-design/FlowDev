mod debug;
use super::*;
use std::collections::BTreeMap;
use std::io::{BufRead, Read};
use std::sync::Arc;

pub(super) type Frame = HashMap<String, Value>;

enum Signal {
    Next,
    Break,
    Continue,
    Return(Value),
}

pub(super) enum Stop {
    Halt,
    Fault(Error),
    Raised {
        pos: Pos,
        code: Arc<str>,
        message: Arc<str>,
    },
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Fault(e)
    }
}

impl Stop {
    fn into_error(self) -> Option<Error> {
        match self {
            Stop::Halt => None,
            Stop::Fault(e) => Some(e),
            Stop::Raised { pos, code, message } => {
                Some(pos.err(3011, format!("[{code}] {message}")))
            }
        }
    }
}

type Run<T> = Result<T, Stop>;

pub(super) struct Vm<'a> {
    defs: &'a HashMap<String, Def>,
    records: &'a HashMap<String, RecordDef>,
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
    debug: Option<debug::Debugger>,
    cancelled: Option<&'a std::sync::atomic::AtomicBool>,
    steps: u64,
    calls: usize,
    depth: usize,
    output_left: usize,
    text_left: usize,
    elements_left: usize,
}

impl Vm<'_> {
    fn charge_items(&mut self, p: Pos, n: usize) -> Run<()> {
        self.elements_left = self
            .elements_left
            .checked_sub(n)
            .ok_or_else(|| p.err(3008, "List allocation budget exhausted"))?;
        Ok(())
    }
    fn tick(&mut self, p: Pos) -> Run<()> {
        if self.steps & 255 == 0
            && self
                .cancelled
                .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(Stop::Halt);
        }
        self.steps = self
            .steps
            .checked_sub(1)
            .ok_or_else(|| p.err(3008, "Step budget exhausted"))?;
        if self.depth >= 256 {
            return Err(p.err(3008, "Evaluation stack limit reached").into());
        }
        Ok(())
    }
    fn charge_text(&mut self, p: Pos, len: usize) -> Run<()> {
        self.text_left = self
            .text_left
            .checked_sub(len)
            .ok_or_else(|| p.err(3008, "Cumulative text allocation exceeds 64 MiB"))?;
        Ok(())
    }
    fn write(&mut self, p: Pos, s: &str) -> Run<()> {
        self.output_left = self
            .output_left
            .checked_sub(s.len() + 1)
            .ok_or_else(|| p.err(3008, "Output exceeds 4 MiB"))?;
        writeln!(self.output, "{s}")
            .and_then(|_| self.output.flush())
            .map_err(|_| p.err(3008, "Output unavailable"))?;
        Ok(())
    }
    fn ask(&mut self, p: Pos, prompt: &str, t: &Ty) -> Run<Value> {
        self.write(p, prompt)?;
        if self.debug.is_some() {
            eprintln!("@input")
        }
        let mut line = String::new();
        let n = (&mut *self.input)
            .take(1048579)
            .read_line(&mut line)
            .map_err(|_| p.err(3006, "Cannot read a UTF-8 answer"))?;
        if n == 0 {
            return Err(p.err(3007, "Input ended before the answer").into());
        }
        if line.ends_with('\n') {
            line.pop();
            if line.ends_with('\r') {
                line.pop();
            }
        }
        if line.len() > 1048576 {
            return Err(p.err(3008, "Input exceeds 1 MiB").into());
        }
        if *t == Ty::Text {
            self.charge_text(p, line.len())?;
            return Ok(Value::Text(line.into()));
        }
        let s = line.trim_matches([' ', '\t']);
        if *t == Ty::Boolean {
            if s.eq_ignore_ascii_case("true") {
                return Ok(Value::Boolean(true));
            }
            if s.eq_ignore_ascii_case("false") {
                return Ok(Value::Boolean(false));
            }
        } else if let Ok(v) = number(s, p).and_then(|x| x.widen(t, p)) {
            if v.ty() == *t {
                return Ok(v);
            }
        }
        Err(p.err(3006, format!("Expected a valid {t:?} answer")).into())
    }
    fn call(&mut self, p: Pos, n: &str, args: &[Expr], env: &Frame) -> Run<Value> {
        if self.calls >= 64 {
            return Err(p.err(3008, "Call limit of 64 reached").into());
        }
        let d = &self.defs[n];
        let mut local = Frame::new();
        for ((name, ty), arg) in d.params.iter().zip(args) {
            local.insert(name.clone(), self.eval(arg, env)?.widen(ty, arg.p)?);
        }
        if let Some(debug) = &mut self.debug {
            debug.enter(n, p, env)
        }
        self.calls += 1;
        let res = self.block(&d.body, &mut local);
        self.calls -= 1;
        if let Some(debug) = &mut self.debug {
            debug.leave()
        }
        let signal = res?;
        match (signal, &d.result) {
            (Signal::Return(v), Some(t)) => Ok(v.widen(t, p)?),
            _ => Ok(Value::Nothing),
        }
    }
    fn eval(&mut self, e: &Expr, env: &Frame) -> Run<Value> {
        self.tick(e.p)?;
        self.depth += 1;
        let res = self.eval_inner(e, env);
        self.depth -= 1;
        let v = res?;
        if let (Kind::Apply(Op::Concat, _), Value::Text(s)) = (&e.kind, &v) {
            self.charge_text(e.p, s.len())?
        }
        debug_assert_eq!(e.ty.as_ref(), Some(&v.ty()));
        Ok(v)
    }
    fn eval_inner(&mut self, e: &Expr, env: &Frame) -> Run<Value> {
        Ok(match &e.kind {
            Kind::List(t, items) => {
                self.charge_items(e.p, items.len())?;
                let mut vs = Vec::with_capacity(items.len());
                for item in items {
                    vs.push(self.eval(item, env)?.widen(t, item.p)?)
                }
                Value::List(e.ty.clone().unwrap(), Arc::new(vs))
            }
            Kind::Length(target) => match self.eval(target, env)? {
                Value::List(_, vs) => Value::Whole(vs.len() as i64),
                Value::Text(s) => Value::Whole(s.len() as i64),
                _ => unreachable!(),
            },
            Kind::Byte(index, text) => {
                let Value::Whole(i) = self.eval(index, env)? else {
                    unreachable!()
                };
                let Value::Text(s) = self.eval(text, env)? else {
                    unreachable!()
                };
                let idx = usize::try_from(i).ok().and_then(|x| x.checked_sub(1));
                Value::Whole(*idx.and_then(|x| s.as_bytes().get(x)).ok_or_else(|| {
                    e.p.err(
                        3009,
                        format!("Byte {i} is outside text of length {}", s.len()),
                    )
                })? as i64)
            }
            Kind::Item(index, list) => {
                let Value::Whole(i) = self.eval(index, env)? else {
                    unreachable!()
                };
                let Value::List(_, vs) = self.eval(list, env)? else {
                    unreachable!()
                };
                let idx = usize::try_from(i).ok().and_then(|x| x.checked_sub(1));
                idx.and_then(|x| vs.get(x))
                    .ok_or_else(|| {
                        e.p.err(
                            3009,
                            format!("Item {i} is outside a list of length {}", vs.len()),
                        )
                    })?
                    .clone()
            }
            Kind::Map(k_ty, v_ty, entries) => {
                self.charge_items(e.p, entries.len())?;
                let mut map = BTreeMap::new();
                for (k_expr, v_expr) in entries {
                    let k = self
                        .eval(k_expr, env)?
                        .widen(k_ty, k_expr.p)?
                        .into_map_key(k_expr.p)?;
                    let v = self.eval(v_expr, env)?.widen(v_ty, v_expr.p)?;
                    map.insert(k, v);
                }
                Value::Map(e.ty.clone().unwrap(), Arc::new(map))
            }
            Kind::MapGet(key_expr, map_expr) => {
                let Value::Map(m_ty, entries) = self.eval(map_expr, env)? else {
                    unreachable!()
                };
                let (k_ty, _) = m_ty.map_parts(e.p)?;
                let key = self
                    .eval(key_expr, env)?
                    .widen(&k_ty, key_expr.p)?
                    .into_map_key(key_expr.p)?;
                entries
                    .get(&key)
                    .ok_or_else(|| {
                        e.p.err(3010, format!("Key '{}' not found in map", key.display()))
                    })?
                    .clone()
            }
            Kind::MapHas(key_expr, map_expr) => {
                let Value::Map(m_ty, entries) = self.eval(map_expr, env)? else {
                    unreachable!()
                };
                let (k_ty, _) = m_ty.map_parts(e.p)?;
                let key = self
                    .eval(key_expr, env)?
                    .widen(&k_ty, key_expr.p)?
                    .into_map_key(key_expr.p)?;
                Value::Boolean(entries.contains_key(&key))
            }
            Kind::Count(target) => match self.eval(target, env)? {
                Value::Map(_, entries) => Value::Whole(entries.len() as i64),
                Value::List(_, vs) => Value::Whole(vs.len() as i64),
                _ => unreachable!(),
            },
            Kind::RecordNew(rname, init_fields) => {
                let def = &self.records[rname];
                self.charge_items(e.p, def.fields.len())?;
                let mut evaluated: HashMap<&str, Value> = HashMap::with_capacity(init_fields.len());
                for (fname, fexpr) in init_fields {
                    let (_, want) = def.fields.iter().find(|(k, _)| k == fname).unwrap();
                    let val = self.eval(fexpr, env)?.widen(want, fexpr.p)?;
                    evaluated.insert(fname.as_str(), val);
                }
                let mut ordered = Vec::with_capacity(def.fields.len());
                for (fname, _) in &def.fields {
                    let val = evaluated.remove(fname.as_str()).unwrap();
                    ordered.push((fname.clone(), val));
                }
                Value::Record(rname.clone(), Arc::new(ordered))
            }
            Kind::Field(fname, target) => match self.eval(target, env)? {
                Value::Error { code, message } => match fname.as_str() {
                    "code" => Value::Text(code),
                    "message" => Value::Text(message),
                    _ => unreachable!(),
                },
                Value::Record(_, fields) => fields
                    .iter()
                    .find(|(k, _)| k == fname)
                    .map(|(_, v)| v.clone())
                    .unwrap(),
                _ => unreachable!(),
            },
            Kind::EnumLit(ename, vname) => Value::Enum(ename.clone(), vname.clone()),
            Kind::Lit(v) => v.clone(),
            Kind::Read(n) => env[n].clone(),
            Kind::Call(n, args) => self.call(e.p, n, args, env)?,
            Kind::QualifiedCall(..) => unreachable!("qualified calls are lowered before execution"),
            Kind::Apply(op, args) => {
                let left = self.eval(&args[0], env)?;
                match (*op, &left) {
                    (Op::Not, Value::Boolean(v)) => Value::Boolean(!v),
                    (Op::And, Value::Boolean(false)) | (Op::Or, Value::Boolean(true)) => left,
                    (Op::And | Op::Or, _) => self.eval(&args[1], env)?,
                    _ => left.apply(*op, self.eval(&args[1], env)?, e.p)?,
                }
            }
        })
    }
    fn block(&mut self, body: &[(Pos, Stmt)], env: &mut Frame) -> Run<Signal> {
        self.depth += 1;
        let s = self.execute(body, env);
        self.depth -= 1;
        s
    }
    fn execute(&mut self, body: &[(Pos, Stmt)], env: &mut Frame) -> Run<Signal> {
        for (p, s) in body {
            if let Some(debug) = &mut self.debug {
                debug.before(*p, env, self.input)?
            }
            self.tick(*p)?;
            match s {
                Stmt::Append(n, e) => {
                    let value = self.eval(e, env)?;
                    let Some(Value::List(t, vs)) = env.get_mut(n) else {
                        unreachable!()
                    };
                    let elem = t.element(*p)?;
                    let value = value.widen(&elem, e.p)?;
                    let copies = if Arc::strong_count(vs) > 1 {
                        vs.len()
                    } else {
                        0
                    };
                    self.charge_items(*p, 1 + copies)?;
                    Arc::make_mut(vs).push(value)
                }
                Stmt::SetField(var, fname, val_expr) => {
                    let val = self.eval(val_expr, env)?;
                    let Some(Value::Record(rname, fields)) = env.get_mut(var) else {
                        unreachable!()
                    };
                    let def = &self.records[rname.as_str()];
                    let (_, fty) = def.fields.iter().find(|(k, _)| k == fname).unwrap();
                    let val = val.widen(fty, val_expr.p)?;
                    let copies = if Arc::strong_count(fields) > 1 {
                        fields.len()
                    } else {
                        0
                    };
                    self.charge_items(*p, copies)?;
                    let slot = Arc::make_mut(fields)
                        .iter_mut()
                        .find(|(k, _)| k == fname)
                        .unwrap();
                    slot.1 = val;
                }
                Stmt::SetEntry(var, key_expr, val_expr) => {
                    let raw_key = self.eval(key_expr, env)?;
                    let raw_val = self.eval(val_expr, env)?;
                    let Some(Value::Map(m_ty, entries)) = env.get_mut(var) else {
                        unreachable!()
                    };
                    let (k_ty, v_ty) = m_ty.map_parts(*p)?;
                    let key = raw_key.widen(&k_ty, key_expr.p)?.into_map_key(key_expr.p)?;
                    let val = raw_val.widen(&v_ty, val_expr.p)?;
                    let is_new = !entries.contains_key(&key);
                    let copies = if Arc::strong_count(entries) > 1 {
                        entries.len()
                    } else {
                        0
                    };
                    self.charge_items(*p, usize::from(is_new) + copies)?;
                    Arc::make_mut(entries).insert(key, val);
                }
                Stmt::RemoveEntry(var, key_expr) => {
                    let raw_key = self.eval(key_expr, env)?;
                    let Some(Value::Map(m_ty, entries)) = env.get_mut(var) else {
                        unreachable!()
                    };
                    let (k_ty, _) = m_ty.map_parts(*p)?;
                    let key = raw_key.widen(&k_ty, key_expr.p)?.into_map_key(key_expr.p)?;
                    if entries.contains_key(&key) {
                        let copies = if Arc::strong_count(entries) > 1 {
                            entries.len()
                        } else {
                            0
                        };
                        self.charge_items(*p, copies)?;
                        Arc::make_mut(entries).remove(&key);
                    }
                }
                Stmt::Say(e) => {
                    let v = self.eval(e, env)?;
                    self.write(*p, &v.display())?
                }
                Stmt::Set(n, t, e) => {
                    let v = self.eval(e, env)?.widen(t.as_ref().unwrap(), *p)?;
                    env.insert(n.clone(), v);
                }
                Stmt::Ask(prompt, n, t) => {
                    let v = self.ask(*p, prompt, t)?;
                    env.insert(n.clone(), v);
                }
                Stmt::Run(n, args) => {
                    self.call(*p, n, args, env)?;
                }
                Stmt::QualifiedRun(..) => {
                    unreachable!("qualified calls are lowered before execution")
                }
                Stmt::Return(e) => {
                    return Ok(Signal::Return(if let Some(x) = e {
                        self.eval(x, env)?
                    } else {
                        Value::Nothing
                    }))
                }
                Stmt::Fail(code_expr, msg_expr) => {
                    let Value::Text(code) = self.eval(code_expr, env)? else {
                        unreachable!()
                    };
                    let Value::Text(message) = self.eval(msg_expr, env)? else {
                        unreachable!()
                    };
                    return Err(Stop::Raised {
                        pos: *p,
                        code,
                        message,
                    });
                }
                Stmt::Try(try_body, err_name, catch_body) => match self.block(try_body, env) {
                    Ok(Signal::Next) => {}
                    Ok(s) => return Ok(s),
                    Err(Stop::Raised { code, message, .. }) => {
                        env.insert(err_name.clone(), Value::Error { code, message });
                        match self.block(catch_body, env)? {
                            Signal::Next => {}
                            s => return Ok(s),
                        }
                    }
                    Err(Stop::Fault(Error(_, code, message))) if code != 3008 => {
                        env.insert(
                            err_name.clone(),
                            Value::Error {
                                code: format!("F{code}").into(),
                                message: message.into(),
                            },
                        );
                        match self.block(catch_body, env)? {
                            Signal::Next => {}
                            s => return Ok(s),
                        }
                    }
                    Err(other) => return Err(other),
                },
                Stmt::Break => return Ok(Signal::Break),
                Stmt::Continue => return Ok(Signal::Continue),
                Stmt::Halt => return Err(Stop::Halt),
                Stmt::If(arms) => {
                    for (cond, b) in arms {
                        if let Some(e) = cond {
                            if self.eval(e, env)? == Value::Boolean(false) {
                                continue;
                            }
                        }
                        match self.block(b, env)? {
                            Signal::Next => break,
                            s => return Ok(s),
                        }
                    }
                }
                Stmt::Match(target, arms, otherwise) => {
                    let Value::Enum(_, variant) = self.eval(target, env)? else {
                        unreachable!()
                    };
                    let mut matched = false;
                    for (vname, b) in arms {
                        if vname == &variant {
                            matched = true;
                            match self.block(b, env)? {
                                Signal::Next => break,
                                s => return Ok(s),
                            }
                        }
                    }
                    if !matched {
                        if let Some(b) = otherwise {
                            match self.block(b, env)? {
                                Signal::Next => {}
                                s => return Ok(s),
                            }
                        }
                    }
                }
                Stmt::Loop(fixed, e, b) => {
                    let mut count = if *fixed {
                        let Value::Whole(n) = self.eval(e, env)? else {
                            unreachable!()
                        };
                        if n < 0 {
                            return Err(e.p.err(3005, "Repeat count cannot be negative").into());
                        }
                        Some(n)
                    } else {
                        None
                    };
                    loop {
                        if let Some(n) = &mut count {
                            if *n == 0 {
                                break;
                            }
                            *n -= 1
                        } else if self.eval(e, env)? == Value::Boolean(false) {
                            break;
                        }
                        self.tick(*p)?;
                        match self.block(b, env)? {
                            Signal::Return(v) => return Ok(Signal::Return(v)),
                            Signal::Break => break,
                            _ => (),
                        }
                    }
                }
            }
        }
        Ok(Signal::Next)
    }
}

pub fn run(typed: check::Typed, input: impl BufRead, output: impl Write, steps: u64) -> Res<()> {
    execute(typed, input, output, steps, false)
}

pub fn execute(
    typed: check::Typed,
    input: impl BufRead,
    output: impl Write,
    steps: u64,
    debug: bool,
) -> Res<()> {
    run_program(&typed.into_program(), input, output, steps, debug, None)
}

pub(super) fn run_program(
    program: &Program,
    mut input: impl BufRead,
    mut output: impl Write,
    steps: u64,
    debug: bool,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
) -> Res<()> {
    let mut vm = Vm {
        cancelled,
        debug: debug.then(|| debug::Debugger::new(program)),
        defs: &program.defs,
        records: &program.records,
        input: &mut input,
        output: &mut output,
        steps,
        calls: 0,
        depth: 0,
        elements_left: 1_000_000,
        text_left: 64 * 1048576,
        output_left: 4 * 1048576,
    };
    match vm.block(&program.body, &mut Frame::new()) {
        Err(stop) => {
            if let Some(e) = stop.into_error() {
                Err(e)
            } else {
                Ok(())
            }
        }
        Ok(_) => Ok(()),
    }
}

// An interactive session keeps one checked program, its top-level frame and
// its resource counters between entries. Each entry runs only the statements
// added since the previous successful entry.
#[derive(Default)]
pub(crate) struct Session {
    env: Frame,
    executed: usize,
    steps: Option<u64>,
    text_left: Option<usize>,
    elements_left: Option<usize>,
    output_left: Option<usize>,
}

impl Session {
    /// Runs the top-level statements from `executed` onward. Returns Ok(true)
    /// when the program halted. The frame is restored if the entry fails.
    pub(crate) fn run(
        &mut self,
        program: &Program,
        budget: u64,
        input: &mut dyn BufRead,
        output: &mut dyn Write,
    ) -> Res<bool> {
        let mut vm = Vm {
            cancelled: None,
            debug: None,
            defs: &program.defs,
            records: &program.records,
            input,
            output,
            steps: self.steps.unwrap_or(budget),
            calls: 0,
            depth: 0,
            elements_left: self.elements_left.unwrap_or(1_000_000),
            text_left: self.text_left.unwrap_or(64 * 1048576),
            output_left: self.output_left.unwrap_or(4 * 1048576),
        };
        let saved = self.env.clone();
        let start = self.executed.min(program.body.len());
        let result = vm.block(&program.body[start..], &mut self.env);
        // Steps, text, list and output allowances accumulate across entries.
        self.steps = Some(vm.steps);
        self.text_left = Some(vm.text_left);
        self.elements_left = Some(vm.elements_left);
        self.output_left = Some(vm.output_left);
        match result {
            Ok(_) => {
                self.executed = program.body.len();
                Ok(false)
            }
            Err(Stop::Halt) => Ok(true),
            Err(stop) => {
                self.env = saved;
                Err(stop.into_error().unwrap())
            }
        }
    }
    /// Lists top-level variables in name order for `:vars`.
    pub(crate) fn variables(&self) -> Vec<String> {
        let mut names: Vec<_> = self.env.keys().collect();
        names.sort_unstable();
        names
            .into_iter()
            .map(|name| {
                let value = &self.env[name];
                let shown = match value {
                    Value::Text(s) => format!("{s:?}"),
                    Value::List(_, items) => format!(
                        "[{}]",
                        items
                            .iter()
                            .map(|v| match v {
                                Value::Text(s) => format!("{s:?}"),
                                _ => v.display(),
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    _ => value.display(),
                };
                format!("{name} = {shown}")
            })
            .collect()
    }
}
