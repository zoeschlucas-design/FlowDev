use super::*;
use std::io::{BufRead, Read};
type Frame = HashMap<String, Value>;
enum Signal {
    Next,
    Break,
    Continue,
    Return(Value),
}
enum Stop {
    Halt,
    Fault(Error),
}
impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Fault(e)
    }
}
type Run<T> = Result<T, Stop>;
struct Vm<'a> {
    defs: &'a HashMap<String, Def>,
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
    steps: u64,
    calls: usize,
    depth: usize,
    output_left: usize,
    text_left: usize,
}
impl Vm<'_> {
    fn tick(&mut self, p: Pos) -> Run<()> {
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
    fn ask(&mut self, p: Pos, prompt: &str, t: Ty) -> Run<Value> {
        self.write(p, prompt)?;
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
        if t == Ty::Text {
            self.charge_text(p, line.len())?;
            return Ok(Value::Text(line.into()));
        }
        let s = line.trim_matches([' ', '\t']);
        if t == Ty::Boolean {
            if s.eq_ignore_ascii_case("true") {
                return Ok(Value::Boolean(true));
            }
            if s.eq_ignore_ascii_case("false") {
                return Ok(Value::Boolean(false));
            }
        } else if let Ok(v) = number(s, p).and_then(|x| x.widen(t, p)) {
            if v.ty() == t {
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
            local.insert(name.clone(), self.eval(arg, env)?.widen(*ty, arg.p)?);
        }
        self.calls += 1;
        let signal = self.block(&d.body, &mut local)?;
        self.calls -= 1;
        match (signal, d.result) {
            (Signal::Return(v), Some(t)) => Ok(v.widen(t, p)?),
            _ => Ok(Value::Nothing),
        }
    }
    fn eval(&mut self, e: &Expr, env: &Frame) -> Run<Value> {
        self.tick(e.p)?;
        self.depth += 1;
        let v = match &e.kind {
            Kind::Lit(v) => v.clone(),
            Kind::Read(n) => env[n].clone(),
            Kind::Call(n, args) => self.call(e.p, n, args, env)?,
            Kind::Apply(op, args) => {
                let left = self.eval(&args[0], env)?;
                match (*op, &left) {
                    (Op::Not, Value::Boolean(v)) => Value::Boolean(!v),
                    (Op::And, Value::Boolean(false)) | (Op::Or, Value::Boolean(true)) => left,
                    (Op::And | Op::Or, _) => self.eval(&args[1], env)?,
                    _ => left.apply(*op, self.eval(&args[1], env)?, e.p)?,
                }
            }
        };
        self.depth -= 1;
        if let (Kind::Apply(Op::Concat, _), Value::Text(s)) = (&e.kind, &v) {
            self.charge_text(e.p, s.len())?
        }
        debug_assert_eq!(Some(v.ty()), e.ty);
        Ok(v)
    }
    fn block(&mut self, body: &Block, env: &mut Frame) -> Run<Signal> {
        self.depth += 1;
        let s = self.execute(body, env)?;
        self.depth -= 1;
        Ok(s)
    }
    fn execute(&mut self, body: &Block, env: &mut Frame) -> Run<Signal> {
        for (p, s) in body {
            self.tick(*p)?;
            match s {
                Stmt::Say(e) => {
                    let v = self.eval(e, env)?;
                    self.write(*p, &v.display())?
                }
                Stmt::Set(n, t, e) => {
                    let v = self.eval(e, env)?.widen(t.unwrap(), *p)?;
                    env.insert(n.clone(), v);
                }
                Stmt::Ask(prompt, n, t) => {
                    let v = self.ask(*p, prompt, *t)?;
                    env.insert(n.clone(), v);
                }
                Stmt::Run(n, args) => {
                    self.call(*p, n, args, env)?;
                }
                Stmt::Return(e) => {
                    return Ok(Signal::Return(if let Some(x) = e {
                        self.eval(x, env)?
                    } else {
                        Value::Nothing
                    }))
                }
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
pub fn run(
    typed: check::Typed,
    mut input: impl BufRead,
    mut output: impl Write,
    steps: u64,
) -> Res<()> {
    let program = typed.into_program();
    let mut vm = Vm {
        defs: &program.defs,
        input: &mut input,
        output: &mut output,
        steps,
        calls: 0,
        depth: 0,
        text_left: 64 * 1048576,
        output_left: 4 * 1048576,
    };
    match vm.block(&program.body, &mut Frame::new()) {
        Err(Stop::Fault(e)) => Err(e),
        _ => Ok(()),
    }
}
