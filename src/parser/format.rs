// Formatter operates on validated tokens so strings, names and comments
// retain their original spelling. Emit only semantically checked rewrites.
use super::*;

fn words(tokens: &[Token], collections: bool, modules: bool) -> String {
    let mut l = Line::with_profile(tokens, collections, modules);
    let mut text = String::new();
    while l.i < l.end {
        let token = l.t();
        if !text.is_empty()
            && !text.ends_with('(')
            && !matches!(l.key(), "," | ")")
            && !(modules && l.key() == "'s")
        {
            text.push(' ')
        }
        if modules && l.key() == "'s" {
            text.push_str("'s");
            l.i += 1;
            continue;
        }
        let (phrase, op) = l.lookup();
        if !op.is_empty() {
            text.push_str(registry().preferred[op]);
            l.take(phrase);
        } else {
            text.push_str(if l.reserved() { &token.key } else { &token.raw });
            l.i += 1;
        }
    }
    text
}
fn statement(
    tokens: &[Token],
    collections: bool,
    modules: bool,
    in_record: bool,
    in_choice: bool,
) -> (String, &'static str) {
    let mut l = Line::with_profile(tokens, collections, modules);
    let render = |start: usize, end: usize| {
        // The slice includes one extra token as Line's end sentinel.
        words(&tokens[start..=end], collections, modules)
    };
    if l.matches("end record") {
        return ("End record".into(), "endrecord");
    }
    if l.matches("end choice") {
        return ("End choice".into(), "endchoice");
    }
    if l.matches("end match") {
        return ("End match".into(), "endmatch");
    }
    if l.matches("end try") {
        return ("End try".into(), "endtry");
    }
    if in_record {
        return (render(0, l.end), "fielddecl");
    }
    if in_choice {
        return (render(0, l.end), "variantdecl");
    }
    if l.matches("on error as") {
        return (format!("On error as {}", render(3, l.end)), "onerror");
    }
    if l.key() == "when" && !is_bare_assign(tokens) {
        return (format!("When {}", render(1, l.end)), "when");
    }
    if l.key() == "match" && !is_bare_assign(tokens) {
        return (format!("Match {}", render(1, l.end)), "match");
    }
    if l.key() == "try" && !is_bare_assign(tokens) {
        return ("Try".into(), "try");
    }
    if l.matches("fail with code") {
        return (format!("Fail with code {}", render(3, l.end)), "fail");
    }
    if l.matches("remove entry") {
        return (format!("Remove entry {}", render(2, l.end)), "removeentry");
    }
    if collections && l.key() == "append" {
        return (format!("Append {}", render(1, l.end)), "append");
    }
    if modules && l.key() == "use" {
        return (format!("Use {}", render(1, l.end)), "use");
    }
    if modules && l.key() == "export" {
        return (format!("Export {}", render(1, l.end)), "export");
    }
    let (phrase, op) = l.lookup();
    if op == "define" {
        l.take(phrase);
        if l.take("record") {
            return (format!("Define record {}", render(l.i, l.end)), "record");
        }
        if l.take("choice") {
            return (format!("Define choice {}", render(l.i, l.end)), "choice");
        }
        return (format!("Define {}", render(l.i, l.end)), "define");
    }
    if op == "set"
        && phrase == "set"
        && tokens.len() > 2
        && matches!(tokens[1].key.as_str(), "field" | "entry")
    {
        return (format!("Set {}", render(1, l.end)), "set");
    }
    if op.is_empty()
        || matches!(
            phrase,
            "let" | "make" | "increase" | "increment" | "decrease" | "reduce"
        )
    {
        let start = usize::from(!phrase.is_empty());
        l.i = start;
        let _ = l.name().expect("validated assignment");
        let n = render(start, l.i);
        let rhs = render(l.i + if phrase == "make" { 2 } else { 1 }, l.end);
        let s = match op {
            "add" => format!("Add {rhs} to {n}"),
            "sub" => format!("Subtract {rhs} from {n}"),
            _ => format!("Set {n} to {rhs}"),
        };
        return (s, op);
    }
    if phrase == "assign" {
        let split = tokens.iter().rposition(|t| t.key == "to").unwrap();
        return (
            format!("Set {} to {}", render(split + 1, l.end), render(1, split)),
            op,
        );
    }
    l.take(phrase);
    let mut s = registry().preferred[op].to_string();
    s[..1].make_ascii_uppercase();
    let end = l.end - usize::from(op == "repeat");
    if l.i < end {
        s.push(' ');
        s.push_str(&render(l.i, end))
    }
    if op == "repeat" {
        s.push_str(" times")
    }
    (s, op)
}

fn rewrite_lines(source: &str, collections: bool, modules: bool, unit: &str) -> Res<String> {
    let lines = lexer::lex_in(source, 0, modules)?;
    let mut lines = lines.iter().peekable();
    let mut depth = 0usize;
    let mut in_record = false;
    let mut in_choice = false;
    let mut in_match_arm: Vec<bool> = vec![];
    let mut out = String::new();
    for (i, raw) in source.split_inclusive('\n').enumerate() {
        let row = raw.trim_end_matches(['\r', '\n']);
        let ending = &raw[row.len()..];
        if lines.peek().is_some_and(|ts| ts[0].p.line == i + 1) {
            let tokens = lines.next().unwrap();
            let (s, op) = statement(tokens, collections, modules, in_record, in_choice);
            let alt = matches!(op, "elseif" | "else" | "onerror");
            if op == "when" {
                if let Some(has_arm) = in_match_arm.last_mut() {
                    if *has_arm {
                        depth -= 1;
                    }
                    *has_arm = true;
                }
            } else if alt
                || matches!(
                    op,
                    "endif"
                        | "endwhile"
                        | "endrepeat"
                        | "enddef"
                        | "endrecord"
                        | "endchoice"
                        | "endtry"
                )
            {
                depth -= 1;
            } else if op == "endmatch" {
                if in_match_arm.pop().unwrap_or(false) {
                    depth -= 1;
                }
                depth -= 1;
            }
            if op == "endrecord" {
                in_record = false;
            }
            if op == "endchoice" {
                in_choice = false;
            }
            out.push_str(&unit.repeat(depth));
            out.push_str(&s);
            let last = &tokens[tokens.len() - 2];
            let tail = row
                .chars()
                .skip(last.p.col - 1 + last.raw.chars().count())
                .collect::<String>();
            let tail = tail.trim_start_matches([' ', '\t']);
            if tail.starts_with('.') {
                out.push('.')
            }
            if let Some((_, comment)) = tail.split_once('#') {
                out.push_str(" #");
                out.push_str(comment)
            }
            if op == "when"
                || alt
                || matches!(
                    op,
                    "if" | "while" | "repeat" | "define" | "record" | "choice" | "match" | "try"
                )
            {
                depth += 1;
            }
            if op == "record" {
                in_record = true;
            }
            if op == "choice" {
                in_choice = true;
            }
            if op == "match" {
                in_match_arm.push(false);
            }
        } else if !row.trim().is_empty() {
            out.push_str(&unit.repeat(depth));
            out.push_str(row.trim_start_matches([' ', '\t']));
        }
        out.push_str(ending);
        if out.len() > 8388608 {
            return Err(Pos {
                file: 0,
                line: i + 1,
                col: 1,
            }
            .err(3008, "Formatted document exceeds 8 MiB"));
        }
    }
    Ok(out)
}

pub fn document(source: &str, collections: bool, unit: &str) -> Res<String> {
    let before = compile_profile(source, collections)?;
    let out = rewrite_lines(source, collections, false, unit)?;
    let after = compile_profile(&out, collections)?;
    if bytecode::normalized(before) != bytecode::normalized(after) {
        return Err(Pos {
            file: 0,
            line: 1,
            col: 1,
        }
        .err(1004, "Cannot format without changing program meaning"));
    }
    Ok(out)
}

pub fn document_modules(
    path: &str,
    source: &str,
    collections: bool,
    unit: &str,
) -> Result<String, String> {
    let (before, _) = modules::compile_source(path, source, collections)?;
    let out = rewrite_lines(source, collections, true, unit).map_err(|e| e.render(path, source))?;
    let (after, _) = modules::compile_source(path, &out, collections)?;
    if bytecode::normalized(before) != bytecode::normalized(after) {
        return Err(Pos {
            file: 0,
            line: 1,
            col: 1,
        }
        .err(1004, "Cannot format without changing program meaning")
        .render(path, source));
    }
    Ok(out)
}
