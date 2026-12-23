use super::*;
use std::collections::HashSet;

type Ready = HashSet<String>;
type Signatures = HashMap<String, (Vec<Ty>, Option<Ty>)>;

struct Scope<'a> {
    sigs: &'a Signatures,
    display: &'a HashMap<String, String>,
    records: &'a HashMap<String, RecordDef>,
    enums: &'a HashMap<String, EnumDef>,
    vars: HashMap<String, Ty>,
    result: Option<Option<Ty>>,
}

// The checker is the only constructor. No program enters the runtime before
// all expressions and assignment destinations have been annotated.
pub struct Typed(Program);
impl Typed {
    pub fn into_program(self) -> Program {
        self.0
    }
}

fn compatible(p: Pos, actual: &Ty, want: &Ty) -> Res<()> {
    if actual == want || (*actual == Ty::Whole && *want == Ty::Decimal) {
        Ok(())
    } else {
        Err(p.err(2001, format!("Expected {want:?}, found {actual:?}")))
    }
}

fn check_ty(
    p: Pos,
    ty: &Ty,
    records: &HashMap<String, RecordDef>,
    enums: &HashMap<String, EnumDef>,
) -> Res<()> {
    match ty {
        Ty::Whole | Ty::Decimal | Ty::Text | Ty::Boolean | Ty::Error | Ty::Nothing => Ok(()),
        Ty::List(inner) => check_ty(p, inner, records, enums),
        Ty::Map(k, v) => {
            check_ty(p, k, records, enums)?;
            k.check_map_key(p)?;
            check_ty(p, v, records, enums)
        }
        Ty::Record(name) => {
            if records.contains_key(name) {
                Ok(())
            } else {
                Err(p.err(2003, format!("Unknown record '{name}'")))
            }
        }
        Ty::Enum(name) => {
            if enums.contains_key(name) {
                Ok(())
            } else {
                Err(p.err(2003, format!("Unknown choice '{name}'")))
            }
        }
    }
}

fn check_record_cycles(records: &HashMap<String, RecordDef>, order: &[String]) -> Res<()> {
    fn visit(
        name: &str,
        records: &HashMap<String, RecordDef>,
        visiting: &mut HashSet<String>,
        visited: &mut HashSet<String>,
    ) -> Res<()> {
        if visited.contains(name) {
            return Ok(());
        }
        let def = &records[name];
        if !visiting.insert(name.to_string()) {
            return Err(def
                .p
                .err(2001, format!("Recursive record cycle involving '{name}'")));
        }
        for (_, fty) in &def.fields {
            if let Ty::Record(target) = fty {
                if records.contains_key(target) {
                    visit(target, records, visiting, visited)?;
                }
            }
        }
        visiting.remove(name);
        visited.insert(name.to_string());
        Ok(())
    }
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for name in order {
        visit(name, records, &mut visiting, &mut visited)?;
    }
    Ok(())
}

enum BuiltinParam {
    Exact(Ty),
    Any,
}

fn builtin_sig(name: &str) -> Option<(Vec<BuiltinParam>, Option<Ty>)> {
    use BuiltinParam::{Any, Exact};
    let sig = match name {
        // RFC 8259 JSON built-ins
        "json parse" => (vec![Exact(Ty::Text)], Some(Ty::Text)),
        "json format" => (vec![Any], Some(Ty::Text)),
        "json get" => (vec![Exact(Ty::Text), Exact(Ty::Text)], Some(Ty::Text)),
        "json valid" => (vec![Exact(Ty::Text)], Some(Ty::Boolean)),
        // Capability-gated HTTP/1.1 built-ins (--net)
        "http get" => (vec![Exact(Ty::Text)], Some(Ty::Text)),
        "http get status" => (vec![Exact(Ty::Text)], Some(Ty::Whole)),
        "http post" => (vec![Exact(Ty::Text), Exact(Ty::Text)], Some(Ty::Text)),
        "http request" => (
            vec![Exact(Ty::Text), Exact(Ty::Text), Exact(Ty::Text)],
            Some(Ty::Text),
        ),
        "http listen" => (vec![Exact(Ty::Text)], Some(Ty::Whole)),
        "http server port" => (vec![Exact(Ty::Whole)], Some(Ty::Whole)),
        "http accept" => (vec![Exact(Ty::Whole), Exact(Ty::Whole)], Some(Ty::Whole)),
        "http request info" => (vec![Exact(Ty::Whole)], Some(Ty::Text)),
        "http respond" => (
            vec![
                Exact(Ty::Whole),
                Exact(Ty::Whole),
                Exact(Ty::Text),
                Exact(Ty::Text),
            ],
            None,
        ),
        "http close" => (vec![Exact(Ty::Whole)], None),
        // Capability-gated Concurrency built-ins (--concurrency)
        "channel new" => (vec![], Some(Ty::Whole)),
        "channel send" => (vec![Exact(Ty::Whole), Exact(Ty::Text)], None),
        "channel recv" => (vec![Exact(Ty::Whole), Exact(Ty::Whole)], Some(Ty::Text)),
        "channel try recv" => (vec![Exact(Ty::Whole)], Some(Ty::Text)),
        "task spawn" => (vec![Exact(Ty::Text), Exact(Ty::Text)], Some(Ty::Whole)),
        "task join" => (vec![Exact(Ty::Whole), Exact(Ty::Whole)], Some(Ty::Text)),
        _ => return None,
    };
    Some(sig)
}

impl Scope<'_> {
    fn call(
        &self,
        p: Pos,
        name: &str,
        args: &mut [Expr],
        ready: &Ready,
        result: bool,
    ) -> Res<Option<Ty>> {
        let label = self.display.get(name).map_or(name, String::as_str);
        if !self.sigs.contains_key(name) {
            if let Some((params, ty)) = builtin_sig(name) {
                if ty.is_some() != result || args.len() != params.len() {
                    return Err(p.err(
                        2003,
                        format!(
                            "Use {} '{label}' with {} arguments",
                            if ty.is_some() { "result of" } else { "Run" },
                            params.len()
                        ),
                    ));
                }
                for (arg, want) in args.iter_mut().zip(params) {
                    let actual = self.expr(arg, ready)?;
                    if let BuiltinParam::Exact(ref expected) = want {
                        compatible(arg.p, &actual, expected)?;
                    }
                }
                return Ok(ty);
            }
        }
        let (params, ty) = self
            .sigs
            .get(name)
            .ok_or_else(|| p.err(2003, format!("Unknown definition '{label}'")))?;
        if ty.is_some() != result || args.len() != params.len() {
            return Err(p.err(
                2003,
                format!(
                    "Use {} '{label}' with {} arguments",
                    if ty.is_some() { "result of" } else { "Run" },
                    params.len()
                ),
            ));
        }
        for (arg, want) in args.iter_mut().zip(params) {
            let actual = self.expr(arg, ready)?;
            compatible(arg.p, &actual, want)?
        }
        Ok(ty.clone())
    }
    fn expr(&self, e: &mut Expr, ready: &Ready) -> Res<Ty> {
        let p = e.p;
        let ty = match &mut e.kind {
            Kind::List(element, values) => {
                check_ty(p, element, self.records, self.enums)?;
                for item in values {
                    let actual = self.expr(item, ready)?;
                    compatible(item.p, &actual, element)?
                }
                element.clone().list()
            }
            Kind::Item(index, list) => {
                let idx_ty = self.expr(index, ready)?;
                compatible(index.p, &idx_ty, &Ty::Whole)?;
                self.expr(list, ready)?.element(p)?
            }
            Kind::Length(target) => {
                let t = self.expr(target, ready)?;
                if t != Ty::Text {
                    t.element(p)?;
                }
                Ty::Whole
            }
            Kind::Byte(index, text) => {
                let idx_ty = self.expr(index, ready)?;
                compatible(index.p, &idx_ty, &Ty::Whole)?;
                let txt_ty = self.expr(text, ready)?;
                compatible(text.p, &txt_ty, &Ty::Text)?;
                Ty::Whole
            }
            Kind::Map(k_ty, v_ty, entries) => {
                check_ty(p, k_ty, self.records, self.enums)?;
                k_ty.check_map_key(p)?;
                check_ty(p, v_ty, self.records, self.enums)?;
                for (k, v) in entries {
                    let kt = self.expr(k, ready)?;
                    compatible(k.p, &kt, k_ty)?;
                    let vt = self.expr(v, ready)?;
                    compatible(v.p, &vt, v_ty)?;
                }
                Ty::map(k_ty.clone(), v_ty.clone())
            }
            Kind::MapGet(key, map) => {
                let (k_ty, v_ty) = self.expr(map, ready)?.map_parts(p)?;
                let kt = self.expr(key, ready)?;
                compatible(key.p, &kt, &k_ty)?;
                v_ty
            }
            Kind::MapHas(key, map) => {
                let (k_ty, _) = self.expr(map, ready)?.map_parts(p)?;
                let kt = self.expr(key, ready)?;
                compatible(key.p, &kt, &k_ty)?;
                Ty::Boolean
            }
            Kind::Count(target) => {
                let t = self.expr(target, ready)?;
                match t {
                    Ty::Map(_, _) | Ty::List(_) => Ty::Whole,
                    _ => return Err(p.err(2001, "Expected a map or list")),
                }
            }
            Kind::RecordNew(rname, fields) => {
                let def = self
                    .records
                    .get(rname.as_str())
                    .ok_or_else(|| p.err(2003, format!("Unknown record '{rname}'")))?;
                let mut seen = HashSet::new();
                for (fname, val) in fields {
                    if !seen.insert(fname.clone()) {
                        return Err(val.p.err(
                            2003,
                            format!("Duplicate field '{fname}' in record '{rname}'"),
                        ));
                    }
                    let (_, want) =
                        def.fields.iter().find(|(k, _)| k == fname).ok_or_else(|| {
                            val.p
                                .err(2003, format!("Unknown field '{fname}' on record '{rname}'"))
                        })?;
                    let actual = self.expr(val, ready)?;
                    compatible(val.p, &actual, want)?;
                }
                for (fname, _) in &def.fields {
                    if !seen.contains(fname) {
                        return Err(p.err(
                            2003,
                            format!("Missing field '{fname}' for record '{rname}'"),
                        ));
                    }
                }
                Ty::Record(rname.clone())
            }
            Kind::Field(fname, target) => {
                let t = self.expr(target, ready)?;
                match t {
                    Ty::Error => match fname.as_str() {
                        "code" | "message" => Ty::Text,
                        _ => {
                            return Err(p.err(
                                2003,
                                format!(
                                "Unknown field '{fname}' on error (expected 'code' or 'message')"
                            ),
                            ))
                        }
                    },
                    Ty::Record(rname) => {
                        let def = &self.records[&rname];
                        def.fields
                            .iter()
                            .find(|(k, _)| k == fname)
                            .map(|(_, ty)| ty.clone())
                            .ok_or_else(|| {
                                p.err(2003, format!("Unknown field '{fname}' on record '{rname}'"))
                            })?
                    }
                    _ => return Err(p.err(2001, "Expected a record or error")),
                }
            }
            Kind::EnumLit(ename, vname) => {
                let def = self
                    .enums
                    .get(ename.as_str())
                    .ok_or_else(|| p.err(2003, format!("Unknown choice '{ename}'")))?;
                if !def.variants.iter().any(|v| v == vname) {
                    return Err(p.err(
                        2003,
                        format!("Unknown variant '{vname}' for choice '{ename}'"),
                    ));
                }
                Ty::Enum(ename.clone())
            }
            Kind::Lit(v) => v.ty(),
            Kind::Read(n) => {
                if !ready.contains(n) {
                    return Err(p.err(
                        2002,
                        format!("'{n}' needs a value on every path before this read"),
                    ));
                }
                self.vars[n].clone()
            }
            Kind::Call(n, args) => self.call(p, n, args, ready, true)?.unwrap(),
            Kind::QualifiedCall(alias, n, _) => {
                return Err(p.err(2003, format!("Unresolved module call '{alias}'s {n}'")));
            }
            Kind::Apply(op, args) => {
                use Op::*;
                let a = self.expr(&mut args[0], ready)?;
                let b = if args.len() > 1 {
                    self.expr(&mut args[1], ready)?
                } else {
                    a.clone()
                };
                a.scalar(p)?;
                b.scalar(p)?;
                match op {
                    Not | Or | And => {
                        compatible(p, &a, &Ty::Boolean)?;
                        compatible(p, &b, &Ty::Boolean)?;
                        Ty::Boolean
                    }
                    Concat => Ty::Text,
                    Eq | Ne if a == b => Ty::Boolean,
                    _ if !a.numeric() || !b.numeric() => {
                        return Err(p.err(
                            2001,
                            format!(
                                "{op:?} needs numeric operands, found {a:?} and {b:?}. Use 'followed by' to join text."
                            ),
                        ))
                    }
                    Eq | Ne | Lt | Le | Gt | Ge => Ty::Boolean,
                    Divide => Ty::Decimal,
                    _ if a == Ty::Decimal || b == Ty::Decimal => Ty::Decimal,
                    _ => Ty::Whole,
                }
            }
        };
        e.ty = Some(ty.clone());
        Ok(ty)
    }
    fn bind(
        &mut self,
        p: Pos,
        n: &str,
        ann: Option<&Ty>,
        actual: &Ty,
        ready: &mut Ready,
    ) -> Res<Ty> {
        if let Some(a) = ann {
            check_ty(p, a, self.records, self.enums)?;
        }
        let ty = self
            .vars
            .entry(n.to_string())
            .or_insert_with(|| ann.unwrap_or(actual).clone())
            .clone();
        if ann.is_some_and(|a| *a != ty) {
            return Err(p.err(2001, format!("Conflicting annotation for '{n}'")));
        }
        compatible(p, actual, &ty)?;
        ready.insert(n.to_string());
        Ok(ty)
    }
    fn block(&mut self, body: &mut Block, ready: &mut Ready, in_loop: bool) -> Res<bool> {
        let mut falls = true;
        for (p, stmt) in body {
            match stmt {
                Stmt::Append(n, e) => {
                    if !ready.contains(n) {
                        return Err(p.err(2002, format!("Initialize '{n}' before appending")));
                    }
                    let element = self.vars[n].element(*p)?;
                    let actual = self.expr(e, ready)?;
                    compatible(e.p, &actual, &element)?;
                }
                Stmt::SetField(var, fname, val) => {
                    if !ready.contains(var) {
                        return Err(
                            p.err(2002, format!("Initialize '{var}' before updating fields"))
                        );
                    }
                    let Ty::Record(rname) = self.vars[var].clone() else {
                        return Err(p.err(2001, format!("'{var}' is not a record")));
                    };
                    let def = &self.records[&rname];
                    let (_, fty) =
                        def.fields.iter().find(|(k, _)| k == fname).ok_or_else(|| {
                            p.err(2003, format!("Unknown field '{fname}' on record '{rname}'"))
                        })?;
                    let actual = self.expr(val, ready)?;
                    compatible(val.p, &actual, fty)?;
                }
                Stmt::SetEntry(var, key, val) => {
                    if !ready.contains(var) {
                        return Err(p.err(2002, format!("Initialize '{var}' before updating map")));
                    }
                    let (k_ty, v_ty) = self.vars[var].map_parts(*p)?;
                    let kt = self.expr(key, ready)?;
                    compatible(key.p, &kt, &k_ty)?;
                    let vt = self.expr(val, ready)?;
                    compatible(val.p, &vt, &v_ty)?;
                }
                Stmt::RemoveEntry(var, key) => {
                    if !ready.contains(var) {
                        return Err(
                            p.err(2002, format!("Initialize '{var}' before removing entry"))
                        );
                    }
                    let (k_ty, _) = self.vars[var].map_parts(*p)?;
                    let kt = self.expr(key, ready)?;
                    compatible(key.p, &kt, &k_ty)?;
                }
                Stmt::Say(e) => {
                    self.expr(e, ready)?.scalar(e.p)?;
                }
                Stmt::Run(n, args) => {
                    self.call(*p, n, args, ready, false)?;
                }
                Stmt::QualifiedRun(alias, n, _) => {
                    return Err(p.err(2003, format!("Unresolved module call '{alias}'s {n}'")));
                }
                Stmt::Set(n, t, e) => {
                    let actual = self.expr(e, ready)?;
                    let bound = self.bind(*p, n, t.as_ref(), &actual, ready)?;
                    *t = Some(bound);
                }
                Stmt::Ask(_, n, t) => {
                    t.askable(*p)?;
                    self.bind(*p, n, Some(t), t, ready)?;
                }
                Stmt::If(arms) => {
                    let mut joined: Option<Ready> = None;
                    let exhaustive = arms.last().unwrap().0.is_none();
                    for (cond, block) in arms {
                        if let Some(e) = cond {
                            let ct = self.expr(e, ready)?;
                            compatible(e.p, &ct, &Ty::Boolean)?
                        }
                        let mut path = ready.clone();
                        if self.block(block, &mut path, in_loop)? {
                            if let Some(set) = &mut joined {
                                set.retain(|n| path.contains(n))
                            } else {
                                joined = Some(path)
                            }
                        }
                    }
                    if exhaustive {
                        if let Some(set) = joined {
                            *ready = set
                        } else {
                            falls = false
                        }
                    }
                }
                Stmt::Match(target, arms, otherwise) => {
                    let t = self.expr(target, ready)?;
                    let Ty::Enum(ename) = t else {
                        return Err(target.p.err(2001, "Match target must be a choice"));
                    };
                    let def = &self.enums[&ename];
                    let mut seen = HashSet::new();
                    let mut joined: Option<Ready> = None;
                    for (variant, block) in arms {
                        if !def.variants.iter().any(|v| v == variant) {
                            return Err(p.err(
                                2003,
                                format!("Unknown variant '{variant}' for choice '{ename}'"),
                            ));
                        }
                        if !seen.insert(variant.clone()) {
                            return Err(p.err(
                                2003,
                                format!("Duplicate match arm for variant '{variant}'"),
                            ));
                        }
                        let mut path = ready.clone();
                        if self.block(block, &mut path, in_loop)? {
                            if let Some(set) = &mut joined {
                                set.retain(|n| path.contains(n))
                            } else {
                                joined = Some(path)
                            }
                        }
                    }
                    if let Some(block) = otherwise {
                        let mut path = ready.clone();
                        if self.block(block, &mut path, in_loop)? {
                            if let Some(set) = &mut joined {
                                set.retain(|n| path.contains(n))
                            } else {
                                joined = Some(path)
                            }
                        }
                    }
                    let exhaustive = otherwise.is_some() || seen.len() == def.variants.len();
                    if exhaustive {
                        if let Some(set) = joined {
                            *ready = set
                        } else {
                            falls = false
                        }
                    }
                }
                Stmt::Loop(fixed, e, body) => {
                    let ct = self.expr(e, ready)?;
                    compatible(e.p, &ct, if *fixed { &Ty::Whole } else { &Ty::Boolean })?;
                    self.block(body, &mut ready.clone(), true)?;
                }
                Stmt::Return(expr) => {
                    match (&self.result, expr) {
                        (Some(None), None) => (),
                        (Some(Some(t)), Some(e)) => {
                            let actual = self.expr(e, ready)?;
                            compatible(e.p, &actual, t)?
                        }
                        _ => return Err(p.err(2004, "Return must match its enclosing definition")),
                    }
                    falls = false
                }
                Stmt::Fail(code, msg) => {
                    let ct = self.expr(code, ready)?;
                    compatible(code.p, &ct, &Ty::Text)?;
                    let mt = self.expr(msg, ready)?;
                    compatible(msg.p, &mt, &Ty::Text)?;
                    falls = false
                }
                Stmt::Try(try_body, err_name, catch_body) => {
                    let mut try_ready = ready.clone();
                    let try_falls = self.block(try_body, &mut try_ready, in_loop)?;
                    let mut catch_ready = ready.clone();
                    self.bind(*p, err_name, Some(&Ty::Error), &Ty::Error, &mut catch_ready)?;
                    let catch_falls = self.block(catch_body, &mut catch_ready, in_loop)?;
                    match (try_falls, catch_falls) {
                        (true, true) => {
                            try_ready.retain(|n| catch_ready.contains(n));
                            *ready = try_ready;
                        }
                        (true, false) => *ready = try_ready,
                        (false, true) => *ready = catch_ready,
                        (false, false) => falls = false,
                    }
                }
                Stmt::Break | Stmt::Continue => {
                    if !in_loop {
                        return Err(p.err(2004, "Loop control requires an enclosing loop"));
                    }
                    falls = false
                }
                Stmt::Halt => falls = false,
            }
        }
        Ok(falls)
    }
}
pub fn analyze(program: Program) -> Res<Typed> {
    analyze_with_names(program, &HashMap::new())
}
pub fn analyze_with_names(mut program: Program, display: &HashMap<String, String>) -> Res<Typed> {
    for rname in &program.record_order {
        let def = &program.records[rname];
        for (_, fty) in &def.fields {
            check_ty(def.p, fty, &program.records, &program.enums)?;
        }
    }
    check_record_cycles(&program.records, &program.record_order)?;
    let sigs: Signatures = program
        .defs
        .iter()
        .map(|(k, d)| {
            (
                k.clone(),
                (
                    d.params.iter().map(|x| x.1.clone()).collect(),
                    d.result.clone(),
                ),
            )
        })
        .collect();
    for n in &program.order {
        let d = program.defs.get_mut(n).unwrap();
        for (_, pty) in &d.params {
            check_ty(d.p, pty, &program.records, &program.enums)?;
        }
        if let Some(rty) = &d.result {
            check_ty(d.p, rty, &program.records, &program.enums)?;
        }
        let mut scope = Scope {
            sigs: &sigs,
            display,
            records: &program.records,
            enums: &program.enums,
            vars: d.params.iter().cloned().collect(),
            result: Some(d.result.clone()),
        };
        let mut ready = scope.vars.keys().cloned().collect();
        if scope.block(&mut d.body, &mut ready, false)? && d.result.is_some() {
            let label = display.get(n).map_or(n.as_str(), String::as_str);
            return Err(d.p.err(
                2004,
                format!("'{label}' can finish without returning a value"),
            ));
        }
    }
    Scope {
        sigs: &sigs,
        display,
        records: &program.records,
        enums: &program.enums,
        vars: HashMap::new(),
        result: None,
    }
    .block(&mut program.body, &mut Ready::new(), false)?;
    Ok(Typed(program))
}
