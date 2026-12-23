// Read a single unsaved document. Never execute its statements.
use super::*;
pub fn inspect(collections: bool, mut input: impl Read, mut out: impl Write) -> io::Result<()> {
    let mut text = String::new();
    input
        .by_ref()
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut text)?;
    if text.len() > 8 * 1024 * 1024 {
        return writeln!(out, "E\t1\t1\t3008\tSource exceeds 8 MiB");
    }
    let source = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let result = match lexer::lex(source) {
        Ok(lines) => {
            parser::editor_lines(collections, &lines, &mut out)?;
            parser::parse(lines, collections).and_then(check::analyze)
        }
        Err(err) => Err(err),
    };
    if let Err(Error(p, code, message)) = result {
        writeln!(
            out,
            "E\t{}\t{}\t{code}\t{}",
            p.line,
            p.col,
            message.replace(['\t', '\r', '\n'], " ")
        )?;
    }
    Ok(())
}
