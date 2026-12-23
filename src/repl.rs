// The REPL reads Flow statements from standard input and keeps definitions,
// variables and resource allowances between entries. Every entry is checked as
// part of the whole session with the ordinary lexer, parser and checker, so
// interactive results match running the same statements from a file.
use super::*;
use runtime::Session;
use std::io::{BufRead, IsTerminal};

const HELP: &str = "REPL commands:
  :help          Show this list
  :vars, :state  Show the variables defined so far
  :clear         Forget all definitions and variables
  :quit, :exit   Leave the REPL (end of input also leaves)
Enter a block such as If, Repeat, While or Define over several lines. The entry
runs once its closing marker arrives. Failed entries change nothing.";

fn incomplete(source: &str, error: &Error) -> bool {
    if error.1 != 1003
        || (!error.2.starts_with("Expected 'end ") && error.2 != "Expected 'On error as'")
    {
        return false;
    }
    // A missing closing marker at the end of input points at the opening
    // statement. A mismatched marker points at a line that starts with "end".
    source
        .lines()
        .nth(error.0.line.saturating_sub(1))
        .is_some_and(|line| !line.trim_start().to_lowercase().starts_with("end"))
}

pub(super) fn run(collections: bool, budget: u64) -> Result<(), String> {
    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut session = Session::default();
    let mut committed = String::new();
    let mut executed_defs = 0;
    let mut pending = String::new();
    if interactive {
        eprintln!(
            "Flow {} REPL. Type :help for commands, :quit to leave.",
            env!("CARGO_PKG_VERSION")
        );
    }
    loop {
        if interactive {
            eprint!(
                "{}",
                if pending.is_empty() {
                    "flow> "
                } else {
                    "...> "
                }
            );
            let _ = io::stderr().flush();
        }
        let mut line = String::new();
        let read = input
            .by_ref()
            .take(MAX_SOURCE + 1)
            .read_line(&mut line)
            .map_err(|e| format!("Cannot read REPL input: {e}"))?;
        if read == 0 {
            if !pending.trim().is_empty() {
                let source = format!("{committed}{pending}");
                if let Err(e) = compile_profile(&source, collections) {
                    eprintln!("{}", e.render("<repl>", &source));
                }
            }
            return Ok(());
        }
        if line.len() as u64 > MAX_SOURCE {
            eprintln!("Flow error F3008 — REPL entry exceeds 8 MiB");
            pending.clear();
            continue;
        }
        let trimmed = line.trim();
        if pending.is_empty() && trimmed.starts_with(':') {
            match trimmed {
                ":help" => println!("{HELP}"),
                ":vars" | ":state" => {
                    let vars = session.variables();
                    if vars.is_empty() {
                        println!("No variables defined");
                    }
                    for v in vars {
                        println!("{v}")
                    }
                }
                ":clear" => {
                    session = Session::default();
                    committed.clear();
                    executed_defs = 0;
                    println!("Session cleared");
                }
                ":quit" | ":exit" => return Ok(()),
                other => eprintln!("Unknown REPL command '{other}'. Type :help for commands."),
            }
            continue;
        }
        if pending.is_empty() && trimmed.is_empty() {
            continue;
        }
        pending.push_str(&line);
        if committed.len() + pending.len() > MAX_SOURCE as usize {
            eprintln!("Flow error F3008 — Session source exceeds 8 MiB");
            pending.clear();
            continue;
        }
        let source = format!("{committed}{pending}");
        let typed = match compile_profile(&source, collections) {
            Ok(typed) => typed,
            Err(e) => {
                if incomplete(&source, &e) {
                    continue;
                }
                eprintln!("{}", e.render("<repl>", &source));
                pending.clear();
                continue;
            }
        };
        let program = typed.into_program();
        match session.run(&program, budget, &mut input, &mut io::stdout().lock()) {
            Ok(halted) => {
                for name in &program.order[executed_defs.min(program.order.len())..] {
                    println!("Defined {name}")
                }
                executed_defs = program.order.len();
                committed = source;
                pending.clear();
                if halted {
                    return Ok(());
                }
            }
            Err(e) => {
                eprintln!("{}", e.render("<repl>", &source));
                pending.clear();
            }
        }
    }
}
