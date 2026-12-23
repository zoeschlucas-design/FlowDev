// The debugger uses a private, line-oriented channel on stderr. User output
// stays on stdout. The host sends one resume command on stdin at each stop.
use super::*;
use std::collections::BTreeSet;
pub(super) struct Debugger {
    stack: Vec<(String, Pos, Vec<String>)>,
    breakpoints: BTreeSet<usize>,
    stop_depth: Option<usize>,
    entry: bool,
}
fn preview(value: &Value) -> String {
    match value {
        Value::Text(s) => {
            let mut text: String = s.chars().take(160).collect();
            if text.len() < s.len() {
                text.push('…')
            }
            format!("{text:?}")
        }
        Value::List(_, items) => format!("{} items", items.len()),
        _ => value.display(),
    }
}
fn locals(frame: &Frame) -> Vec<String> {
    let mut names: Vec<_> = frame.keys().collect();
    names.sort_unstable();
    names
        .into_iter()
        .take(128)
        .map(|name| {
            let value = &frame[name];
            format!(
                "@local\t{}\t{:?}\t{}",
                name.chars().take(256).collect::<String>(),
                value.ty(),
                preview(value)
            )
        })
        .collect()
}
impl Debugger {
    pub(super) fn new(program: &Program) -> Self {
        // Report only locations where Vm::block invokes before().
        fn collect(body: &Block, lines: &mut BTreeSet<usize>) {
            for (pos, stmt) in body {
                lines.insert(pos.line);
                match stmt {
                    Stmt::If(arms) => {
                        for (_, body) in arms {
                            collect(body, lines);
                        }
                    }
                    Stmt::Loop(_, _, body) => collect(body, lines),
                    Stmt::Match(_, arms, otherwise) => {
                        for (_, body) in arms {
                            collect(body, lines);
                        }
                        if let Some(body) = otherwise {
                            collect(body, lines);
                        }
                    }
                    Stmt::Try(try_body, _, catch_body) => {
                        collect(try_body, lines);
                        collect(catch_body, lines);
                    }
                    _ => {}
                }
            }
        }
        let mut lines = BTreeSet::new();
        collect(&program.body, &mut lines);
        for def in program.defs.values() {
            collect(&def.body, &mut lines);
        }
        eprintln!(
            "@lines\t{}",
            lines
                .into_iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
        Self {
            stack: vec![("program".into(), Pos::default(), vec![])],
            breakpoints: BTreeSet::new(),
            stop_depth: None,
            entry: true,
        }
    }
    pub(super) fn enter(&mut self, name: &str, p: Pos, caller: &Frame) {
        let f = self.stack.last_mut().unwrap();
        f.1 = p;
        f.2 = locals(caller);
        self.stack
            .push((name.chars().take(256).collect(), p, vec![]))
    }
    pub(super) fn leave(&mut self) {
        self.stack.pop();
    }
    pub(super) fn before(&mut self, p: Pos, frame: &Frame, input: &mut dyn BufRead) -> Run<()> {
        let reason = if self.entry {
            "entry"
        } else if self.breakpoints.contains(&p.line) {
            "breakpoint"
        } else if self.stop_depth.is_some_and(|n| self.stack.len() <= n) {
            "step"
        } else {
            return Ok(());
        };
        self.entry = false;
        let current = self.stack.last_mut().unwrap();
        current.1 = p;
        current.2 = locals(frame);
        for (name, pos, vars) in self.stack.iter().rev() {
            eprintln!("@frame\t{name}\t{}\t{}", pos.line, pos.col);
            for var in vars {
                eprintln!("{var}")
            }
        }
        eprintln!("@stop\t{reason}");
        let mut line = String::new();
        let n = input
            .take(65537)
            .read_line(&mut line)
            .map_err(|_| p.err(3008, "Debugger disconnected"))?;
        if n == 0 {
            return Err(Stop::Halt);
        }
        if n > 65536 {
            return Err(p.err(3008, "Debugger command too long").into());
        }
        let mut fields = line.split_whitespace();
        self.stop_depth = match fields.next() {
            Some("go") => None,
            Some("step") => Some(usize::MAX),
            Some("next") => Some(self.stack.len()),
            Some("out") => Some(self.stack.len() - 1),
            Some("quit") => return Err(Stop::Halt),
            _ => return Err(p.err(3008, "Expected go, step, next, out or quit").into()),
        };
        self.breakpoints = fields
            .map(|s| {
                s.parse::<usize>()
                    .map_err(|_| p.err(3008, "Invalid breakpoint"))
            })
            .collect::<Res<_>>()?;
        Ok(())
    }
}
