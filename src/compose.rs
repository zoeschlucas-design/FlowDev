// Explicit source composition only. No package lookup, imports or hidden scope.
use super::*;
pub(super) fn run(args: &[String], collections: bool) -> Result<(), String> {
    let [app, libs @ .., flag, dest] = args else {
        return Err(usage());
    };
    if libs.is_empty() || libs.len() > 128 || flag != "-o" || !dest.ends_with(".flow") {
        return Err(usage());
    }
    let mut joined = String::new();
    for (i, path) in std::iter::once(app).chain(libs).enumerate() {
        if !path.ends_with(".flow") {
            return Err(usage());
        }
        let text = read_source(path)?;
        let source = text.strip_prefix('\u{feff}').unwrap_or(&text);
        if joined.len() + source.len() + usize::from(!source.ends_with('\n')) > MAX_SOURCE as usize
        {
            return Err("Flow error F3008 — Combined source exceeds 8 MiB".into());
        }
        let parsed = lexer::lex(source)
            .and_then(|lines| parser::parse(lines, collections))
            .map_err(|e| e.render(path, source))?;
        if i != 0 && (!parsed.body.is_empty() || parsed.defs.is_empty()) {
            return Err(format!("{path}: expected definitions only in a library"));
        }
        joined.push_str(source);
        if !source.ends_with('\n') {
            joined.push('\n')
        }
    }
    // Check the exact text that will be written, including duplicate names.
    compile_profile(&joined, collections).map_err(|e| e.render(dest, &joined))?;
    std::fs::File::create_new(dest)
        .and_then(|mut f| f.write_all(joined.as_bytes()))
        .map_err(|e| format!("{dest}: {e}"))
}
fn usage() -> String {
    "Usage: flow compose APP.flow LIB.flow [LIB.flow ...] -o NEW.flow".into()
}
