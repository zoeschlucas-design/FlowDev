#![forbid(unsafe_code)]
mod check;
mod editor;
mod lexer;
mod parser;
mod runtime;
mod value;
mod vocabulary;
use std::collections::HashMap;
use std::io::{self, Write};
use value::*;
mod ast;
mod diagnostic;
use ast::*;
use diagnostic::*;
use std::io::Read;
fn compile(source: &str) -> Res<check::Typed> {
    let lines = lexer::lex(source)?;
    check::analyze(parser::parse(lines)?)
}
pub fn cli(runtime_only: bool) -> Result<(), String> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    if !runtime_only && args.first().is_some_and(|s| s == "--editor") {
        let size = args
            .get(1)
            .map(|s| s.parse::<u64>())
            .transpose()
            .map_err(|_| "Invalid document length")?
            .unwrap_or(u64::MAX);
        return editor::inspect(io::stdin().lock().take(size), io::stdout().lock())
            .map_err(|e| e.to_string());
    }
    if !runtime_only && args == ["--vocabulary"] {
        print!("{}", include_str!("../vocabulary/fsv.tsv"));
        return Ok(());
    }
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
            println!(
                "{} {}",
                if runtime_only { "FlowVM" } else { "Flow" },
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        [a] if a != "run" && a != "check" => (a, false),
        [a, b] if a == "check" || a == "run" => (b, a == "check"),
        _ => return Err("Usage: flow [run|check] FILE [--budget N] or flow --version".into()),
    };
    const MAX_SOURCE: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_SOURCE + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > MAX_SOURCE {
        return Err(format!("Flow error F3008 — Source exceeds 8 MiB in {path}"));
    }
    let source = std::str::from_utf8(&bytes).map_err(|e| {
        let prefix = std::str::from_utf8(&bytes[..e.valid_up_to()])
            .unwrap()
            .trim_start_matches('\u{feff}');
        let line = prefix.bytes().filter(|&c| c == b'\n').count() + 1;
        let col = prefix.rsplit('\n').next().unwrap().chars().count() + 1;
        format!(
            "Flow error F1001 — Invalid UTF-8 at byte {}\n{path}:{line}:{col}",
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
        .map_err(|error| error.render(path, source))
}
#[cfg(test)]
mod tests;
