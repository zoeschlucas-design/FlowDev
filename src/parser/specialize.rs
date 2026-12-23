// Compile-time type parameters for source templates. The parser records only
// actual type positions. Ordinary identifiers, comments and text stay intact.
use super::*;
use std::cell::RefCell;
struct Parameter {
    ty: Ty,
    spelling: &'static str,
}
#[derive(Default)]
pub(super) struct Bindings {
    types: HashMap<String, Parameter>,
    uses: RefCell<Vec<(Pos, usize, &'static str)>>,
}
impl Bindings {
    pub(super) fn resolve(&self, t: &Token) -> Option<Ty> {
        let param = self.types.get(&t.key)?;
        self.uses
            .borrow_mut()
            .push((t.p, t.raw.len(), param.spelling));
        Some(param.ty.clone())
    }
    fn add(&mut self, s: &str) -> Result<(), String> {
        let (name, value) = s.split_once('=').ok_or_else(usage)?;
        let name = name.to_ascii_lowercase();
        if name.len() > 64
            || !name.starts_with(|c: char| c.is_ascii_lowercase())
            || !name.bytes().all(|b| b.is_ascii_alphanumeric())
            || registry().reserved.contains(name.as_str())
            || matches!(name.as_str(), "list" | "of" | "append" | "item" | "length")
        {
            return Err(format!("Invalid type parameter '{name}'"));
        }
        let (ty, spelling) = match value.to_ascii_lowercase().as_str() {
            "whole number" | "whole" => (Ty::Whole, "whole number"),
            "decimal" => (Ty::Decimal, "decimal"),
            "text" => (Ty::Text, "text"),
            "boolean" => (Ty::Boolean, "boolean"),
            "nothing" => (Ty::Nothing, "nothing"),
            _ => return Err(format!("Unknown scalar type '{value}'")),
        };
        if self
            .types
            .insert(name.clone(), Parameter { ty, spelling })
            .is_some()
        {
            return Err(format!("Duplicate type parameter '{name}'"));
        }
        Ok(())
    }
    fn expand(mut self, source: &str) -> Result<String, String> {
        let mut uses = self.uses.into_inner();
        uses.sort_by_key(|(p, _, _)| (p.line, p.col));
        let mut pending = uses.into_iter().peekable();
        let mut expanded = String::new();
        let mut start = 0;
        let mut line = 1;
        let mut col = 1;
        for (offset, ch) in source.char_indices() {
            if let Some(&(p, len, spelling)) = pending.peek() {
                if (p.line, p.col) == (line, col) {
                    expanded.push_str(&source[start..offset]);
                    expanded.push_str(spelling);
                    self.types
                        .remove(&source[offset..offset + len].to_ascii_lowercase());
                    start = offset + len;
                    pending.next();
                }
            }
            if ch == '\n' {
                line += 1;
                col = 1
            } else {
                col += 1
            }
        }
        expanded.push_str(&source[start..]);
        if let Some(name) = self.types.keys().min() {
            return Err(format!("Unused type parameter {name}"));
        }
        if pending.next().is_some() || expanded.len() > MAX_SOURCE as usize {
            return Err("Specialized source exceeds limits or contains invalid spans".into());
        }
        Ok(expanded)
    }
}
fn usage() -> String {
    "Usage: flow specialize FILE.flowtemplate element=text [other=whole ...] -o NEW.flow".into()
}
pub(crate) fn run(args: &[String], collections: bool) -> Result<(), String> {
    let [path, params @ .., flag, dest] = args else {
        return Err(usage());
    };
    if !path.ends_with(".flowtemplate")
        || !dest.ends_with(".flow")
        || flag != "-o"
        || params.is_empty()
        || params.len() > 16
    {
        return Err(usage());
    }
    let mut bindings = Bindings::default();
    for param in params {
        bindings.add(param)?;
    }
    let text = read_source(path)?;
    let source = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let typed = lexer::lex(source)
        .and_then(|lines| super::parse_bound(lines, collections, Some(&bindings)))
        .and_then(check::analyze)
        .map_err(|e| e.render(path, source))?;
    let expanded = bindings.expand(source)?;
    let checked = compile_profile(&expanded, collections).map_err(|e| e.render(dest, &expanded))?;
    if bytecode::normalized(typed) != bytecode::normalized(checked) {
        return Err("Specialization changed the typed program".into());
    }
    std::fs::File::create_new(dest)
        .and_then(|mut f| f.write_all(expanded.as_bytes()))
        .map_err(|e| format!("{dest}: {e}"))
}
