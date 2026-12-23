use super::*;
use std::collections::HashSet;
type Ready = HashSet<String>;
type Signatures = HashMap<String, (Vec<Ty>, Option<Ty>)>;
struct Scope<'a> {
    sigs: &'a Signatures,
    display: &'a HashMap<String, String>,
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
fn compatible(p: Pos, actual: Ty, want: Ty) -> Res<()> {
    if actual == want || (actual == Ty::Whole && want == Ty::Decimal) {
        Ok(())
    } else {
        Err(p.err(2001, format!("Expected {want:?}, found {actual:?}")))
    }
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
            compatible(arg.p, self.expr(arg, ready)?, *want)?
        }
        Ok(*ty)
    }
    fn expr(&self, e: &mut Expr, ready: &Ready) -> Res<Ty> {
        let p = e.p;
        let ty = match &mut e.kind {
            Kind::List(element, values) => {
                for e in values {
                    compatible(e.p, self.expr(e, ready)?, *element)?
                }
                element.list(p)?
            }
            Kind::Item(index, list) => {
                compatible(index.p, self.expr(index, ready)?, Ty::Whole)?;
                self.expr(list, ready)?.element(p)?
            }
            Kind::Length(list) => {
                self.expr(list, ready)?.element(p)?;
                Ty::Whole
            }
            Kind::Lit(v) => v.ty(),
            Kind::Read(n) => {
                if !ready.contains(n) {
                    return Err(p.err(
                        2002,
                        format!("'{n}' needs a value on every path before this read"),
                    ));
                }
                self.vars[n]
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
                    a
                };
                a.scalar(p)?;
                b.scalar(p)?;
                match op{
Not|Or|And=>{compatible(p,a,Ty::Boolean)?;compatible(p,b,Ty::Boolean)?;Ty::Boolean},
Concat=>Ty::Text,
Eq|Ne if a==b=>Ty::Boolean,
_ if !a.numeric()||!b.numeric()=>return Err(p.err(2001,format!("{op:?} needs numeric operands, found {a:?} and {b:?}. Use 'followed by' to join text."))),
Eq|Ne|Lt|Le|Gt|Ge=>Ty::Boolean,
Divide=>Ty::Decimal,
_ if a==Ty::Decimal||b==Ty::Decimal=>Ty::Decimal,
_=>Ty::Whole
}
            }
        };
        e.ty = Some(ty);
        Ok(ty)
    }
    fn bind(&mut self, p: Pos, n: &str, ann: Option<Ty>, actual: Ty, ready: &mut Ready) -> Res<Ty> {
        let ty = *self
            .vars
            .entry(n.to_string())
            .or_insert(ann.unwrap_or(actual));
        if ann.is_some_and(|a| a != ty) {
            return Err(p.err(2001, format!("Conflicting annotation for '{n}'")));
        }
        compatible(p, actual, ty)?;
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
                    compatible(e.p, self.expr(e, ready)?, element)?;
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
                    *t = Some(self.bind(*p, n, *t, actual, ready)?);
                }
                Stmt::Ask(_, n, t) => {
                    if t.scalar(*p)? == Ty::Nothing {
                        return Err(p.err(2001, "Cannot read Nothing"));
                    }
                    self.bind(*p, n, Some(*t), *t, ready)?;
                }
                Stmt::If(arms) => {
                    let mut joined: Option<Ready> = None;
                    let exhaustive = arms.last().unwrap().0.is_none();
                    for (cond, block) in arms {
                        if let Some(e) = cond {
                            compatible(e.p, self.expr(e, ready)?, Ty::Boolean)?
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
                Stmt::Loop(fixed, e, body) => {
                    compatible(
                        e.p,
                        self.expr(e, ready)?,
                        if *fixed { Ty::Whole } else { Ty::Boolean },
                    )?;
                    self.block(body, &mut ready.clone(), true)?;
                }
                Stmt::Return(expr) => {
                    match (self.result, expr) {
                        (Some(None), None) => (),
                        (Some(Some(t)), Some(e)) => compatible(e.p, self.expr(e, ready)?, t)?,
                        _ => return Err(p.err(2004, "Return must match its enclosing definition")),
                    }
                    falls = false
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
    let sigs = program
        .defs
        .iter()
        .map(|(k, d)| {
            (
                k.clone(),
                (d.params.iter().map(|x| x.1).collect(), d.result),
            )
        })
        .collect();
    for n in &program.order {
        let d = program.defs.get_mut(n).unwrap();
        let mut scope = Scope {
            sigs: &sigs,
            display,
            vars: d.params.iter().cloned().collect(),
            result: Some(d.result),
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
        vars: HashMap::new(),
        result: None,
    }
    .block(&mut program.body, &mut Ready::new(), false)?;
    Ok(Typed(program))
}
