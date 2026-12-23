pub mod format;
pub(crate) mod specialize;
use super::*;
use lexer::Token;
use vocabulary::registry;
struct Line<'a> {
    bindings: Option<&'a specialize::Bindings>,
    tokens: &'a [Token],
    i: usize,
    end: usize,
    collections: bool,
    modules: bool,
    depth: usize,
}
impl<'a> Line<'a> {
    fn new(tokens: &'a [Token], collections: bool) -> Self {
        Self::with_profile(tokens, collections, false)
    }
    fn with_profile(tokens: &'a [Token], collections: bool, modules: bool) -> Self {
        Self {
            bindings: None,
            tokens,
            i: 0,
            end: tokens.len() - 1,
            collections,
            modules,
            depth: 0,
        }
    }
    fn t(&self) -> &'a Token {
        &self.tokens[self.i.min(self.end)]
    }
    fn key(&self) -> &'a str {
        if self.i >= self.end {
            ""
        } else {
            &self.t().key
        }
    }
    fn matches(&self, s: &str) -> bool {
        s.split_whitespace()
            .enumerate()
            .all(|(j, w)| self.i + j < self.end && self.tokens[self.i + j].key == w)
    }
    fn take(&mut self, s: &str) -> bool {
        if !self.matches(s) {
            return false;
        }
        self.i += s.split_whitespace().count();
        true
    }
    fn need(&mut self, s: &str) -> Res<()> {
        if self.take(s) {
            Ok(())
        } else {
            Err(self.t().p.err(1002, format!("Expected '{s}'")))
        }
    }
    fn lookup(&self) -> (&'static str, &'static str) {
        registry()
            .index
            .get(self.key())
            .and_then(|list| list.iter().find(|(phrase, _)| self.matches(phrase)))
            .copied()
            .unwrap_or(("", ""))
    }
    fn finish(&self) -> Res<()> {
        if self.i == self.end {
            Ok(())
        } else {
            Err(self
                .t()
                .p
                .err(1002, format!("Unexpected '{}'", self.t().raw)))
        }
    }
    fn reserved(&self) -> bool {
        registry().reserved.contains(self.key())
            || (self.collections && matches!(self.key(), "append" | "list" | "length" | "item"))
            || (self.modules && matches!(self.key(), "use" | "export"))
    }
    fn call_target(&mut self) -> Res<(Option<String>, String)> {
        let first = self.name()?;
        if self.modules && self.take("'s") {
            Ok((Some(first), self.name()?))
        } else {
            Ok((None, first))
        }
    }
    fn name(&mut self) -> Res<String> {
        let start = self.i;
        while self.key().starts_with(|c: char| c.is_ascii_alphabetic()) && !self.reserved() {
            self.i += 1
        }
        if start == self.i {
            return Err(self.t().p.err(
                if self.reserved() { 1004 } else { 1002 },
                "Expected a name without reserved words",
            ));
        }
        Ok(self.tokens[start..self.i]
            .iter()
            .map(|x| x.key.as_str())
            .collect::<Vec<_>>()
            .join(" "))
    }
    fn ty(&mut self) -> Res<Ty> {
        self.take("a");
        let list = self.collections && self.take("list of");
        for (word, ty) in [
            ("whole number", Ty::Whole),
            ("decimal", Ty::Decimal),
            ("text", Ty::Text),
            ("boolean", Ty::Boolean),
            ("nothing", Ty::Nothing),
        ] {
            if self.take(word) {
                return if list { ty.list(self.t().p) } else { Ok(ty) };
            }
        }
        if let Some(bindings) = self.bindings {
            if let Some(ty) = bindings.resolve(self.t()) {
                self.i += 1;
                return if list { ty.list(self.t().p) } else { Ok(ty) };
            }
        }
        Err(self.t().p.err(2001, "Expected a Flow type"))
    }
    fn args(&mut self) -> Res<Vec<Expr>> {
        let mut args = vec![self.expr(0)?];
        while self.take(",") {
            args.push(self.expr(0)?)
        }
        Ok(args)
    }
    fn atom(&mut self) -> Res<Expr> {
        let t = self.t();
        let p = t.p;
        if self.key().is_empty() {
            return Err(p.err(1002, "Expected an expression"));
        }
        if self.take("(") {
            let e = self.expr(0)?;
            self.need(")")?;
            return Ok(e);
        }
        if self.collections && self.take("list of") {
            let element = self.ty()?.scalar(p)?;
            self.need("(")?;
            let items = if self.take(")") {
                vec![]
            } else {
                let xs = self.args()?;
                self.need(")")?;
                xs
            };
            return Ok(Expr::new(p, Kind::List(element, items)));
        }
        if self.collections && self.take("length of") {
            let x = Expr::new(self.t().p, Kind::Read(self.name()?));
            return Ok(Expr::new(p, Kind::Length(Box::new(x))));
        }
        if self.collections && self.take("item") {
            let index = self.expr(0)?;
            self.need("of")?;
            let x = Expr::new(self.t().p, Kind::Read(self.name()?));
            return Ok(Expr::new(p, Kind::Item(Box::new(index), Box::new(x))));
        }
        if self.take("result of") {
            let (alias, name) = self.call_target()?;
            let args = if self.take("with") {
                self.need("(")?;
                let a = self.args()?;
                self.need(")")?;
                a
            } else {
                vec![]
            };
            return Ok(Expr::new(
                p,
                match alias {
                    Some(alias) => Kind::QualifiedCall(alias, name, args),
                    None => Kind::Call(name, args),
                },
            ));
        }
        let v = if let Some(s) = &t.text {
            self.i += 1;
            Value::Text(s.as_str().into())
        } else if self.take("true") {
            Value::Boolean(true)
        } else if self.take("false") {
            Value::Boolean(false)
        } else if self.take("nothing") {
            Value::Nothing
        } else if self
            .key()
            .starts_with(|c: char| c.is_ascii_digit() || c == '-')
        {
            self.i += 1;
            number(&t.raw, p)?
        } else {
            let neg = self.take("negative");
            if self.reserved() {
                for len in (1..=4.min(self.end - self.i)).rev() {
                    let words = self.tokens[self.i..self.i + len]
                        .iter()
                        .map(|x| x.key.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    if let Some(&n) = registry().numbers.get(&words) {
                        self.i += len;
                        return Ok(Expr::new(
                            p,
                            Kind::Lit(Value::Whole(if neg { -n } else { n })),
                        ));
                    }
                }
                return Err(p.err(1002, "Expected a literal, name or grouped expression"));
            }
            if neg {
                return Err(p.err(1001, "Expected a written number after negative"));
            }
            return Ok(Expr::new(p, Kind::Read(self.name()?)));
        };
        Ok(Expr::new(p, Kind::Lit(v)))
    }
    fn expr(&mut self, min: u8) -> Res<Expr> {
        self.depth += 1;
        if self.depth > 64 {
            return Err(self.t().p.err(3008, "Expression nesting exceeds 64"));
        }
        let p = self.t().p;
        let mut e = if min <= 3 && self.take("not") {
            Expr::new(p, Kind::Apply(Op::Not, vec![self.expr(3)?]))
        } else {
            self.atom()?
        };
        let mut compared = false;
        let mut count = 0;
        loop {
            let (phrase, op) = self.lookup();
            use Op::*;
            let (prec, op) = match op {
                "or" => (1, Or),
                "and" => (2, And),
                "eq" => (4, Eq),
                "ne" => (4, Ne),
                "gt" => (4, Gt),
                "lt" => (4, Lt),
                "ge" => (4, Ge),
                "le" => (4, Le),
                "concat" => (5, Concat),
                "plus" => (6, Plus),
                "minus" => (6, Minus),
                "times" => (7, Times),
                "divide" => (7, Divide),
                _ => break,
            };
            if prec < min {
                break;
            }
            let p = self.t().p;
            if prec == 4 {
                if compared {
                    return Err(p.err(1002, "Use 'and' between comparisons"));
                }
                compared = true
            }
            count += 1;
            if count > 128 {
                return Err(p.err(3008, "Too many consecutive operators"));
            }
            self.take(phrase);
            e = Expr::new(p, Kind::Apply(op, vec![e, self.expr(prec + 1)?]));
        }
        self.depth -= 1;
        Ok(e)
    }
    fn assignment(&mut self, phrase: &str, op: &str, p: Pos) -> Res<Stmt> {
        let mut ty = None;
        let (target, name, e) = if matches!(phrase, "assign" | "add" | "subtract") {
            let delim = if phrase == "subtract" { "from" } else { "to" };
            let end = self.end;
            let split = self.tokens[..end]
                .iter()
                .rposition(|t| t.key == delim)
                .ok_or_else(|| p.err(1002, format!("Expected {delim}")))?;
            self.end = split;
            let e = self.expr(0)?;
            self.finish()?;
            self.end = end;
            self.i = split + 1;
            (self.t().p, self.name()?, e)
        } else {
            let target = self.t().p;
            let name = self.name()?;
            if phrase == "set" && self.take("as") {
                ty = Some(self.ty()?)
            }
            self.need(match phrase {
                "set" => "to",
                "let" => "be",
                "make" => "equal to",
                "" => "is",
                _ => "by",
            })?;
            (target, name, self.expr(0)?)
        };
        let e = match op {
            "set" | "" => e,
            _ => {
                let op = match op {
                    "add" => Op::Plus,
                    "sub" => Op::Minus,
                    "mul" => Op::Times,
                    _ => Op::Divide,
                };
                Expr::new(
                    p,
                    Kind::Apply(op, vec![Expr::new(target, Kind::Read(name.clone())), e]),
                )
            }
        };
        Ok(Stmt::Set(name, ty, e))
    }
}
struct Parser<'a> {
    bindings: Option<&'a specialize::Bindings>,
    collections: bool,
    modules: bool,
    lines: Vec<Vec<Token>>,
    i: usize,
    defs: HashMap<String, Def>,
    order: Vec<String>,
    imports: Vec<Import>,
    exports: Vec<Export>,
}
impl Parser<'_> {
    fn block(&mut self, depth: usize) -> Res<Block> {
        let mut body = vec![];
        while let Some(tokens) = self.lines.get(self.i) {
            let mut l = Line::with_profile(tokens, self.collections, self.modules);
            l.bindings = self.bindings;
            let p = l.t().p;
            if depth > 64 || tokens.len() > 257 {
                return Err(p.err(
                    3008,
                    "Limit of 64 nested blocks or 256 tokens per line exceeded",
                ));
            }
            let (mut phrase, mut op) = if self.collections && l.key() == "append" {
                ("append", "append")
            } else if self.modules && l.key() == "use" {
                ("use", "use")
            } else if self.modules && l.key() == "export" {
                ("export", "export")
            } else {
                l.lookup()
            };
            if matches!(
                op,
                "else" | "elseif" | "endif" | "endrepeat" | "endwhile" | "enddef"
            ) {
                if depth == 0 {
                    return Err(p.err(1003, "Unexpected block marker"));
                }
                break;
            }
            if !matches!(
                op,
                "say"
                    | "append"
                    | "set"
                    | "add"
                    | "sub"
                    | "mul"
                    | "div"
                    | "ask"
                    | "run"
                    | "return"
                    | "break"
                    | "continue"
                    | "halt"
                    | "use"
                    | "export"
                    | "define"
                    | "if"
                    | "while"
                    | "repeat"
            ) {
                if l.key() == "end" {
                    return Err(p.err(1003, "Unknown end marker"));
                }
                if registry().reserved.contains(l.key()) {
                    return Err(p.err(1002, "Expected a Flow instruction"));
                }
                phrase = "";
                op = ""
            } else {
                l.take(phrase);
            }
            self.i += 1;
            let stmt = match op {
                "use" => {
                    if depth != 0 {
                        return Err(p.err(1003, "Imports must be at top level"));
                    }
                    let package = l
                        .t()
                        .text
                        .clone()
                        .ok_or_else(|| l.t().p.err(1002, "Expected a quoted package name"))?;
                    l.i += 1;
                    l.need("as")?;
                    let alias = l.name()?;
                    l.finish()?;
                    if self.imports.iter().any(|x| x.alias == alias) {
                        return Err(p.err(2003, format!("Duplicate import alias '{alias}'")));
                    }
                    self.imports.push(Import { p, package, alias });
                    continue;
                }
                "export" => {
                    if depth != 0 {
                        return Err(p.err(1003, "Exports must be at top level"));
                    }
                    let name = l.name()?;
                    l.finish()?;
                    if self.exports.iter().any(|x| x.name == name) {
                        return Err(p.err(2003, format!("Duplicate export '{name}'")));
                    }
                    self.exports.push(Export { p, name });
                    continue;
                }
                "define" => {
                    if depth != 0 {
                        return Err(p.err(1003, "Definitions must be at top level"));
                    }
                    let name = l.name()?;
                    if self.defs.contains_key(&name) {
                        return Err(p.err(2003, "Duplicate definition"));
                    }
                    let mut params = vec![];
                    if l.take("with") {
                        loop {
                            let n = l.name()?;
                            l.need("as")?;
                            if params.iter().any(|(k, _)| *k == n) {
                                return Err(p.err(2003, "Duplicate parameter"));
                            }
                            params.push((n, l.ty()?));
                            if !l.take(",") && !l.take("and") {
                                break;
                            }
                        }
                    }
                    let result = if l.take("returning") {
                        Some(l.ty()?)
                    } else {
                        None
                    };
                    l.finish()?;
                    let body = self.block(depth + 1)?;
                    self.close("end definition", p)?;
                    self.order.push(name.clone());
                    self.defs.insert(
                        name,
                        Def {
                            p,
                            params,
                            result,
                            body,
                        },
                    );
                    continue;
                }
                "if" => {
                    let mut cond = Some(l.expr(0)?);
                    l.finish()?;
                    let mut arms = vec![];
                    loop {
                        let last = cond.is_none();
                        arms.push((cond, self.block(depth + 1)?));
                        if last {
                            break;
                        }
                        let Some(tokens) = self.lines.get(self.i) else {
                            break;
                        };
                        let mut marker = Line::with_profile(tokens, self.collections, self.modules);
                        marker.bindings = self.bindings;
                        let (s, kind) = marker.lookup();
                        if !matches!(kind, "else" | "elseif") {
                            break;
                        }
                        marker.take(s);
                        cond = if kind == "elseif" {
                            Some(marker.expr(0)?)
                        } else {
                            None
                        };
                        marker.finish()?;
                        self.i += 1
                    }
                    self.close("end if", p)?;
                    body.push((p, Stmt::If(arms)));
                    continue;
                }
                "repeat" | "while" => {
                    let fixed = op == "repeat";
                    if fixed {
                        if tokens[l.end - 1].key != "times" {
                            return Err(p.err(1002, "Repeat must end in times"));
                        }
                        l.end -= 1;
                    }
                    let cond = l.expr(0)?;
                    l.finish()?;
                    let inner = self.block(depth + 1)?;
                    self.close(if fixed { "end repeat" } else { "end while" }, p)?;
                    body.push((p, Stmt::Loop(fixed, cond, inner)));
                    continue;
                }
                "append" => {
                    let value = l.expr(0)?;
                    l.need("to")?;
                    Stmt::Append(l.name()?, value)
                }
                "say" => Stmt::Say(l.expr(0)?),
                "break" => Stmt::Break,
                "continue" => Stmt::Continue,
                "halt" => Stmt::Halt,
                "return" => Stmt::Return(if l.key().is_empty() {
                    None
                } else {
                    Some(l.expr(0)?)
                }),
                "run" => {
                    let (alias, name) = l.call_target()?;
                    let args = if l.take("with") { l.args()? } else { vec![] };
                    match alias {
                        Some(alias) => Stmt::QualifiedRun(alias, name, args),
                        None => Stmt::Run(name, args),
                    }
                }
                "ask" => {
                    let prompt = l
                        .t()
                        .text
                        .clone()
                        .ok_or_else(|| p.err(1002, "Expected a quoted prompt"))?;
                    l.i += 1;
                    l.need("and save the answer as")?;
                    Stmt::Ask(
                        prompt,
                        l.name()?,
                        if l.take("as") { l.ty()? } else { Ty::Text },
                    )
                }
                _ => l.assignment(phrase, op, p)?,
            };
            l.finish()?;
            body.push((p, stmt))
        }
        Ok(body)
    }
    fn close(&mut self, phrase: &str, p: Pos) -> Res<()> {
        let error = |pos: Pos| pos.err(1003, format!("Expected '{phrase}'"));
        let tokens = self.lines.get(self.i).ok_or_else(|| error(p))?;
        let mut l = Line::with_profile(tokens, self.collections, self.modules);
        l.bindings = self.bindings;
        if !l.take(phrase) {
            return Err(error(l.t().p));
        }
        l.finish()?;
        self.i += 1;
        Ok(())
    }
}
pub fn parse(lines: Vec<Vec<Token>>, collections: bool) -> Res<Program> {
    parse_profile(lines, collections, false)
}
pub fn parse_profile(lines: Vec<Vec<Token>>, collections: bool, modules: bool) -> Res<Program> {
    parse_bound_profile(lines, collections, modules, None)
}
fn parse_bound(
    lines: Vec<Vec<Token>>,
    collections: bool,
    bindings: Option<&specialize::Bindings>,
) -> Res<Program> {
    parse_bound_profile(lines, collections, false, bindings)
}
fn parse_bound_profile(
    lines: Vec<Vec<Token>>,
    collections: bool,
    modules: bool,
    bindings: Option<&specialize::Bindings>,
) -> Res<Program> {
    let mut parser = Parser {
        bindings,
        collections,
        modules,
        lines,
        i: 0,
        defs: HashMap::new(),
        order: vec![],
        imports: vec![],
        exports: vec![],
    };
    let body = parser.block(0)?;
    Ok(Program {
        body,
        defs: parser.defs,
        order: parser.order,
        imports: parser.imports,
        exports: parser.exports,
    })
}

// Editor metadata uses the same token boundaries, phrase index and name
// recognizer as parsing. It remains available during incomplete edits.
pub fn editor_lines(
    collections: bool,
    lines: &[Vec<Token>],
    out: &mut impl Write,
) -> io::Result<()> {
    let mut scope = 0;
    for tokens in lines {
        let mut l = Line::new(tokens, collections);
        let line = l.t().p.line;
        let (_, op) = l.lookup();
        if op == "define" {
            scope = line
        }
        writeln!(out, "L\t{line}\t{op}")?;
        let mut first = true;
        while l.i < l.end {
            let i = l.i;
            let start = l.t().p.col;
            let word = l.key();
            if !word.starts_with(|c: char| c.is_ascii_alphabetic()) || l.reserved() {
                l.i += 1;
                continue;
            }
            let Ok(name) = l.name() else {
                l.i += 1;
                continue;
            };
            let last = &tokens[l.i - 1];
            let end = last.p.col + last.raw.len();
            let prev = if i == 0 { "" } else { &tokens[i - 1].key };
            let (kind, owner) = if op == "define" && first {
                ("definition", 0)
            } else if (i >= 2 && tokens[i - 2].key == "result" && prev == "of")
                || (op == "run" && first)
            {
                ("call", 0)
            } else {
                ("variable", scope)
            };
            writeln!(out, "N\t{line}\t{start}\t{end}\t{kind}\t{owner}\t{name}")?;
            first = false;
        }
        if op == "enddef" {
            scope = 0
        }
    }
    Ok(())
}
