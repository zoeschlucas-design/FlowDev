// Compile-time static-storage validator for the embedded target.
// Enforces zero dynamic heap allocation, acyclic bounded call stacks,
// and explicit static stack and image memory budgets.
use super::*;
use std::collections::HashSet;

pub const DEFAULT_STACK_LIMIT: usize = 4096;
pub const DEFAULT_STATIC_LIMIT: usize = 65536;
pub const EMBEDDED_FRAME_BYTES: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct EmbeddedLimits {
    pub stack_limit: usize,
    pub static_limit: usize,
}

impl Default for EmbeddedLimits {
    fn default() -> Self {
        Self {
            stack_limit: DEFAULT_STACK_LIMIT,
            static_limit: DEFAULT_STATIC_LIMIT,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EmbeddedReport {
    pub worst_case_stack: usize,
    pub max_call_depth: usize,
}

fn heap_err(p: Pos, detail: &str) -> Error {
    p.err(
        5002,
        format!("Embedded target forbids dynamic heap allocation: {detail}."),
    )
}

fn stack_err(p: Pos, detail: impl Into<String>) -> Error {
    p.err(5003, detail)
}

pub(super) fn static_limit_err(used: usize, limit: usize) -> Error {
    Pos { file: 0, line: 1, col: 1 }.err(
        5004,
        format!(
            "Embedded target static memory usage ({used} bytes) exceeds static limit ({limit} bytes)."
        ),
    )
}

struct FrameStats {
    slots: usize,
    max_depth: usize,
    callees: Vec<(Pos, String)>,
}

fn check_expr(e: &Expr, depth: usize, stats: &mut FrameStats, allow_lit_text: bool) -> Res<()> {
    stats.max_depth = stats.max_depth.max(depth);
    if matches!(e.ty, Some(Ty::List(_))) {
        return Err(heap_err(e.p, "dynamic list value"));
    }
    if matches!(e.ty, Some(Ty::Text))
        && !(allow_lit_text && matches!(e.kind, Kind::Lit(Value::Text(_))))
    {
        return Err(heap_err(e.p, "dynamic text storage"));
    }
    match &e.kind {
        Kind::List(_, _) => return Err(heap_err(e.p, "list literal")),
        Kind::Item(_, _) => return Err(heap_err(e.p, "dynamic list indexing")),
        Kind::Length(_) => return Err(heap_err(e.p, "dynamic list length")),
        Kind::Lit(Value::Whole(_) | Value::Boolean(_)) => {}
        Kind::Lit(Value::Text(_)) => {
            if !allow_lit_text {
                return Err(heap_err(e.p, "non-literal text value"));
            }
        }
        Kind::Lit(_) => return Err(heap_err(e.p, "non-scalar literal")),
        Kind::Read(_) => {}
        Kind::Call(name, args) | Kind::QualifiedCall(_, name, args) => {
            stats.callees.push((e.p, name.clone()));
            for arg in args {
                check_expr(arg, depth + 1, stats, false)?;
            }
        }
        Kind::Apply(Op::Concat, _) => {
            return Err(heap_err(e.p, "dynamic text concatenation"));
        }
        Kind::Apply(_, args) => {
            for arg in args {
                check_expr(arg, depth + 1, stats, false)?;
            }
        }
    }
    Ok(())
}

fn check_block(body: &Block, vars: &mut HashSet<String>, stats: &mut FrameStats) -> Res<()> {
    for (p, stmt) in body {
        match stmt {
            Stmt::Append(_, _) => return Err(heap_err(*p, "list append")),
            Stmt::Ask(_, _, _) => return Err(heap_err(*p, "interactive runtime input")),
            Stmt::Say(e) => check_expr(e, 1, stats, true)?,
            Stmt::Set(name, ty, e) => {
                if !matches!(ty, Some(Ty::Whole | Ty::Boolean)) {
                    return Err(heap_err(*p, "non-scalar variable storage"));
                }
                check_expr(e, 1, stats, false)?;
                if vars.insert(name.clone()) {
                    stats.slots += 1;
                }
            }
            Stmt::Run(name, args) | Stmt::QualifiedRun(_, name, args) => {
                stats.callees.push((*p, name.clone()));
                for arg in args {
                    check_expr(arg, 1, stats, false)?;
                }
            }
            Stmt::Return(value) => {
                if let Some(e) = value {
                    check_expr(e, 1, stats, false)?;
                }
            }
            Stmt::If(arms) => {
                for (cond, b) in arms {
                    if let Some(e) = cond {
                        check_expr(e, 1, stats, false)?;
                    }
                    check_block(b, vars, stats)?;
                }
            }
            Stmt::Loop(fixed, e, b) => {
                check_expr(e, 1, stats, false)?;
                if *fixed {
                    stats.slots += 1;
                }
                check_block(b, vars, stats)?;
            }
            Stmt::Break | Stmt::Continue | Stmt::Halt => {}
        }
    }
    Ok(())
}

fn worst_stack(
    node: &str,
    frames: &HashMap<String, FrameStats>,
    visiting: &mut HashSet<String>,
    memo: &mut HashMap<String, (usize, usize)>,
) -> Res<(usize, usize)> {
    if let Some(&cached) = memo.get(node) {
        return Ok(cached);
    }
    visiting.insert(node.to_owned());
    let stats = &frames[node];
    // Each emitted frame reserves EMBEDDED_FRAME_BYTES plus 16 bytes for return/saved rbp
    // and worst-case expression spill/call argument pushes.
    let self_bytes = EMBEDDED_FRAME_BYTES + 16 + (stats.max_depth * 16);
    let mut best_child = 0usize;
    let mut best_depth = 0usize;
    for (p, callee) in &stats.callees {
        if visiting.contains(callee) {
            return Err(stack_err(
                *p,
                format!(
                    "Embedded target requires bounded static stack: unbounded recursion in '{callee}'."
                ),
            ));
        }
        let (child_bytes, child_depth) = worst_stack(callee, frames, visiting, memo)?;
        best_child = best_child.max(child_bytes);
        best_depth = best_depth.max(child_depth + 1);
    }
    visiting.remove(node);
    let result = (self_bytes + best_child, best_depth);
    memo.insert(node.to_owned(), result);
    Ok(result)
}

pub(super) fn validate(program: &Program, limits: EmbeddedLimits) -> Res<EmbeddedReport> {
    let mut frames = HashMap::new();
    let mut main_vars = HashSet::new();
    let mut main_stats = FrameStats {
        slots: 0,
        max_depth: 0,
        callees: Vec::new(),
    };
    check_block(&program.body, &mut main_vars, &mut main_stats)?;
    frames.insert(String::new(), main_stats);

    for name in &program.order {
        let def = &program.defs[name];
        if def
            .params
            .iter()
            .map(|p| p.1)
            .chain(def.result)
            .any(|t| !matches!(t, Ty::Whole | Ty::Boolean))
        {
            return Err(heap_err(def.p, "non-scalar function signature"));
        }
        let mut vars = HashSet::new();
        for (param, _) in &def.params {
            vars.insert(param.clone());
        }
        let mut stats = FrameStats {
            slots: 0,
            max_depth: 0,
            callees: Vec::new(),
        };
        check_block(&def.body, &mut vars, &mut stats)?;
        frames.insert(name.clone(), stats);
    }

    let mut visiting = HashSet::new();
    let mut memo = HashMap::new();
    let (worst_case_stack, max_call_depth) = worst_stack("", &frames, &mut visiting, &mut memo)?;
    if worst_case_stack > limits.stack_limit {
        return Err(stack_err(
            Pos { file: 0, line: 1, col: 1 },
            format!(
                "Embedded target stack usage ({worst_case_stack} bytes) exceeds static stack limit ({} bytes).",
                limits.stack_limit
            ),
        ));
    }
    Ok(EmbeddedReport {
        worst_case_stack,
        max_call_depth,
    })
}
