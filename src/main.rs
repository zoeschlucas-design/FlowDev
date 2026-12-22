#![forbid(unsafe_code)]
mod check;
mod lexer;
mod parser;
mod runtime;
mod value;
mod vocabulary;
use std::collections::HashMap;
use std::io::{self, Write};
use value::*;
#[derive(Clone, Copy, Debug, Default)]
struct Pos {
    line: usize,
    col: usize,
}
#[derive(Debug)]
struct Error(Pos, u16, String);
type Res<T> = Result<T, Error>;
impl Pos {
    fn err(self, code: u16, msg: impl Into<String>) -> Error {
        Error(self, code, msg.into())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Or,
    And,
    Not,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    Concat,
    Plus,
    Minus,
    Times,
    Divide,
}
struct Expr {
    p: Pos,
    kind: Kind,
    ty: Option<Ty>,
}
enum Kind {
    Lit(Value),
    Read(String),
    Call(String, Vec<Expr>),
    Apply(Op, Vec<Expr>),
}
impl Expr {
    fn new(p: Pos, kind: Kind) -> Self {
        Self { p, kind, ty: None }
    }
}
type Block = Vec<(Pos, Stmt)>;
enum Stmt {
    Say(Expr),
    Set(String, Option<Ty>, Expr),
    Ask(String, String, Ty),
    If(Vec<(Option<Expr>, Block)>),
    Loop(bool, Expr, Block),
    Run(String, Vec<Expr>),
    Return(Option<Expr>),
    Break,
    Continue,
    Halt,
}
struct Def {
    p: Pos,
    params: Vec<(String, Ty)>,
    result: Option<Ty>,
    body: Block,
}
struct Program {
    body: Block,
    defs: HashMap<String, Def>,
    order: Vec<String>,
}
fn compile(source: &str) -> Res<check::Typed> {
    let lines = lexer::lex(source)?;
    check::analyze(parser::parse(lines)?)
}
fn cli() -> Result<(), String> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let mut budget = 1_000_000;
    if let Some(i) = args.iter().position(|x| x == "--budget") {
        budget = args
            .get(i + 1)
            .and_then(|s| s.parse().ok())
            .ok_or("Expected an unsigned step budget")?;
        args.drain(i..=i + 1);
    }
    let (path, check) = match &args[..] {
        [a] if a == "--version" => {
            println!("Flow {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [a] if a != "run" && a != "check" => (a, false),
        [a, b] if a == "check" || a == "run" => (b, a == "check"),
        _ => return Err("Usage: flow [run|check] FILE [--budget N] or flow --version".into()),
    };
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let source = std::str::from_utf8(&bytes).map_err(|e| {
        format!(
            "Flow error F1001 — Invalid UTF-8 in {path} at byte {}",
            e.valid_up_to()
        )
    })?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    compile(source)
        .and_then(|typed| {
            if check {
                Ok(())
            } else {
                runtime::run(typed, io::stdin().lock(), io::stdout().lock(), budget)
            }
        })
        .map_err(|Error(p, c, m)| {
            format!(
                "Flow error F{c} — {m}\n{path}:{}:{}\n  {}",
                p.line,
                p.col,
                source.lines().nth(p.line.saturating_sub(1)).unwrap_or("")
            )
        })
}
fn main() {
    if let Err(e) = cli() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests;
