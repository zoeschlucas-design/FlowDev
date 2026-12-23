pub mod format;
pub(crate) mod specialize;
use super::*;
use lexer::Token;
use std::collections::HashSet;
use vocabulary::registry;

#[derive(Clone)]
struct TypeIndex {
    records: HashSet<String>,
    enums: HashSet<String>,
}

struct Line<'a> {
    bindings: Option<&'a specialize::Bindings>,
    types: Option<&'a TypeIndex>,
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
            types: None,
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
            || (self.collections
                && matches!(self.key(), "append" | "list" | "length" | "item" | "byte"))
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
    fn has_ahead_at_top(&self, target: &str) -> bool {
        let mut parens = 0usize;
        for tok in &self.tokens[self.i + 1..self.end] {
            match tok.key.as_str() {
                "(" => parens += 1,
                ")" => parens = parens.saturating_sub(1),
                k if parens == 0 && k == target => return true,
                _ => {}
            }
        }
        false
    }
    fn looks_like_new_record(&self) -> bool {
        if self.key() != "new" || self.i + 2 >= self.end {
            return false;
        }
        // new <name words...> (
        let mut j = self.i + 1;
        let mut words = 0usize;
        while j < self.end {
            let k = self.tokens[j].key.as_str();
            if k == "(" {
                return words > 0;
            }
            if !k.starts_with(|c: char| c.is_ascii_alphabetic())
                || registry().reserved.contains(k)
                || (self.collections && matches!(k, "append" | "list" | "length" | "item" | "byte"))
            {
                return false;
            }
            words += 1;
            j += 1;
        }
        false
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
        self.ty_depth(0)
    }
    fn ty_depth(&mut self, depth: usize) -> Res<Ty> {
        if depth > 16 {
            return Err(self.t().p.err(3008, "Type nesting exceeds 16"));
        }
        self.take("a");
        if self.collections && self.take("list of") {
            return Ok(self.ty_depth(depth + 1)?.list());
        }
        if self.take("map of") {
            let k = self.ty_depth(depth + 1)?;
            self.need("to")?;
            let v = self.ty_depth(depth + 1)?;
            return Ok(Ty::map(k, v));
        }
        for (word, ty) in [
            ("whole number", Ty::Whole),
            ("decimal", Ty::Decimal),
            ("text", Ty::Text),
            ("boolean", Ty::Boolean),
            ("nothing", Ty::Nothing),
            ("error", Ty::Error),
        ] {
            if self.take(word) {
                return Ok(ty);
            }
        }
        if let Some(bindings) = self.bindings {
            if let Some(ty) = bindings.resolve(self.t()) {
                self.i += 1;
                return Ok(ty);
            }
        }
        if let Some(types) = self.types {
            let start = self.i;
            let mut best: Option<(usize, Ty)> = None;
            let mut j = start;
            let mut parts = Vec::new();
            while j < self.end {
                let k = self.tokens[j].key.as_str();
                if !k.starts_with(|c: char| c.is_ascii_alphabetic())
                    || registry().reserved.contains(k)
                    || (self.collections && matches!(k, "append" | "list" | "length" | "item"))
                {
                    break;
                }
                parts.push(k);
                let candidate = parts.join(" ");
                if types.records.contains(&candidate) {
                    best = Some((j + 1, Ty::Record(candidate)));
                } else if types.enums.contains(&candidate) {
                    best = Some((j + 1, Ty::Enum(candidate)));
                }
                j += 1;
            }
            if let Some((next_i, ty)) = best {
                self.i = next_i;
                return Ok(ty);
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
    // The bulky atom branches live in `#[inline(never)]` helpers so that the
    // recursive `atom` frame stays small in unoptimized (debug) builds, where
    // every branch's temporaries would otherwise be reserved on each frame.
    fn atom(&mut self) -> Res<Expr> {
        let p = self.t().p;
        if self.key().is_empty() {
            return Err(p.err(1002, "Expected an expression"));
        }
        if self.take("(") {
            return self.grouped();
        }
        if self.collections && self.take("list of") {
            return self.list_literal(p);
        }
        if self.collections && self.take("length of") {
            return self.length_of(p);
        }
        if self.collections && self.take("item") {
            return self.item_of(p);
        }
        if self.take("map of") {
            return self.map_literal(p);
        }
        if self.take("count of") {
            return self.count_of(p);
        }
        if self.take("has entry") {
            return self.has_entry(p);
        }
        if self.key() == "entry" && self.has_ahead_at_top("of") {
            return self.entry_of(p);
        }
        if self.key() == "field" && self.has_ahead_at_top("of") {
            return self.field_of(p);
        }
        if self.looks_like_new_record() {
            return self.record_new(p);
        }
        if self.key() == "choice" && self.has_ahead_at_top("of") {
            return self.choice_of(p);
        }
        if self.collections && self.take("byte") {
            let index = self.expr(0)?;
            self.need("of")?;
            let x = Expr::new(self.t().p, Kind::Read(self.name()?));
            return Ok(Expr::new(p, Kind::Byte(Box::new(index), Box::new(x))));
        }
        if self.take("parse json") {
            let arg = self.atom()?;
            return Ok(Expr::new(p, Kind::Call("json parse".into(), vec![arg])));
        }
        if self.take("format json") {
            let arg = self.atom()?;
            return Ok(Expr::new(p, Kind::Call("json format".into(), vec![arg])));
        }
        if self.take("json field") {
            let key = self.expr(0)?;
            self.need("of")?;
            let target = self.atom()?;
            return Ok(Expr::new(
                p,
                Kind::Call("json get".into(), vec![target, key]),
            ));
        }
        if self.take("http get") {
            let url = self.atom()?;
            return Ok(Expr::new(p, Kind::Call("http get".into(), vec![url])));
        }
        if self.take("http post") {
            let url = self.expr(0)?;
            self.need("with")?;
            let body = self.atom()?;
            return Ok(Expr::new(
                p,
                Kind::Call("http post".into(), vec![url, body]),
            ));
        }
        if self.take("new channel") {
            return Ok(Expr::new(p, Kind::Call("channel new".into(), vec![])));
        }
        if self.take("receive from channel") {
            let ch = self.atom()?;
            return Ok(Expr::new(
                p,
                Kind::Call(
                    "channel recv".into(),
                    vec![ch, Expr::new(p, Kind::Lit(Value::Whole(5000)))],
                ),
            ));
        }
        if self.take("spawn task") {
            let fn_name = self.expr(0)?;
            self.need("with")?;
            let arg = self.atom()?;
            return Ok(Expr::new(
                p,
                Kind::Call("task spawn".into(), vec![fn_name, arg]),
            ));
        }
        if self.take("join task") {
            let task = self.atom()?;
            return Ok(Expr::new(
                p,
                Kind::Call(
                    "task join".into(),
                    vec![task, Expr::new(p, Kind::Lit(Value::Whole(5000)))],
                ),
            ));
        }
        if self.take("result of") {
            return self.result_of(p);
        }
        self.literal_or_name()
    }
    #[inline(never)]
    fn grouped(&mut self) -> Res<Expr> {
        let e = self.expr(0)?;
        self.need(")")?;
        Ok(e)
    }
    #[inline(never)]
    fn list_literal(&mut self, p: Pos) -> Res<Expr> {
        let element = self.ty()?;
        self.need("(")?;
        let items = if self.take(")") {
            vec![]
        } else {
            let xs = self.args()?;
            self.need(")")?;
            xs
        };
        Ok(Expr::new(p, Kind::List(element, items)))
    }
    #[inline(never)]
    fn length_of(&mut self, p: Pos) -> Res<Expr> {
        let x = self.atom()?;
        Ok(Expr::new(p, Kind::Length(Box::new(x))))
    }
    #[inline(never)]
    fn item_of(&mut self, p: Pos) -> Res<Expr> {
        let index = self.expr(0)?;
        self.need("of")?;
        let x = self.atom()?;
        Ok(Expr::new(p, Kind::Item(Box::new(index), Box::new(x))))
    }
    #[inline(never)]
    fn map_literal(&mut self, p: Pos) -> Res<Expr> {
        let k_ty = self.ty()?;
        self.need("to")?;
        let v_ty = self.ty()?;
        self.need("(")?;
        let mut entries = vec![];
        if !self.take(")") {
            loop {
                let k = self.expr(0)?;
                self.need("to")?;
                let v = self.expr(0)?;
                entries.push((k, v));
                if !self.take(",") {
                    break;
                }
            }
            self.need(")")?;
        }
        Ok(Expr::new(p, Kind::Map(k_ty, v_ty, entries)))
    }
    #[inline(never)]
    fn count_of(&mut self, p: Pos) -> Res<Expr> {
        let x = self.atom()?;
        Ok(Expr::new(p, Kind::Count(Box::new(x))))
    }
    #[inline(never)]
    fn has_entry(&mut self, p: Pos) -> Res<Expr> {
        let key = self.expr(0)?;
        self.need("of")?;
        let map = self.atom()?;
        Ok(Expr::new(p, Kind::MapHas(Box::new(key), Box::new(map))))
    }
    #[inline(never)]
    fn entry_of(&mut self, p: Pos) -> Res<Expr> {
        self.i += 1;
        let key = self.expr(0)?;
        self.need("of")?;
        let map = self.atom()?;
        Ok(Expr::new(p, Kind::MapGet(Box::new(key), Box::new(map))))
    }
    #[inline(never)]
    fn field_of(&mut self, p: Pos) -> Res<Expr> {
        self.i += 1;
        let fname = self.name()?;
        self.need("of")?;
        let target = self.atom()?;
        Ok(Expr::new(p, Kind::Field(fname, Box::new(target))))
    }
    #[inline(never)]
    fn record_new(&mut self, p: Pos) -> Res<Expr> {
        self.i += 1;
        let rname = self.name()?;
        self.need("(")?;
        let mut fields = vec![];
        if !self.take(")") {
            loop {
                let fname = self.name()?;
                self.need("is")?;
                let val = self.expr(0)?;
                fields.push((fname, val));
                if !self.take(",") {
                    break;
                }
            }
            self.need(")")?;
        }
        Ok(Expr::new(p, Kind::RecordNew(rname, fields)))
    }
    #[inline(never)]
    fn choice_of(&mut self, p: Pos) -> Res<Expr> {
        self.i += 1;
        let ename = self.name()?;
        self.need("of")?;
        let vname = self.name()?;
        Ok(Expr::new(p, Kind::EnumLit(ename, vname)))
    }
    #[inline(never)]
    fn result_of(&mut self, p: Pos) -> Res<Expr> {
        let (alias, name) = self.call_target()?;
        let args = if self.take("with") {
            self.need("(")?;
            let a = self.args()?;
            self.need(")")?;
            a
        } else {
            vec![]
        };
        Ok(Expr::new(
            p,
            match alias {
                Some(alias) => Kind::QualifiedCall(alias, name, args),
                None => Kind::Call(name, args),
            },
        ))
    }
    #[inline(never)]
    fn literal_or_name(&mut self) -> Res<Expr> {
        let t = self.t();
        let p = t.p;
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
        if phrase == "set" && self.key() == "field" && self.has_ahead_at_top("of") {
            self.i += 1;
            let fname = self.name()?;
            self.need("of")?;
            let var = self.name()?;
            self.need("to")?;
            let val = self.expr(0)?;
            return Ok(Stmt::SetField(var, fname, val));
        }
        if phrase == "set" && self.key() == "entry" && self.has_ahead_at_top("of") {
            self.i += 1;
            let key = self.expr(0)?;
            self.need("of")?;
            let var = self.name()?;
            self.need("to")?;
            let val = self.expr(0)?;
            return Ok(Stmt::SetEntry(var, key, val));
        }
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
    types: TypeIndex,
    collections: bool,
    modules: bool,
    lines: Vec<Vec<Token>>,
    i: usize,
    defs: HashMap<String, Def>,
    order: Vec<String>,
    imports: Vec<Import>,
    exports: Vec<Export>,
    records: HashMap<String, RecordDef>,
    record_order: Vec<String>,
    enums: HashMap<String, EnumDef>,
    enum_order: Vec<String>,
}

fn is_bare_assign(tokens: &[Token]) -> bool {
    tokens.len() > 2 && tokens[1].key == "is"
}

impl Parser<'_> {
    fn line_for<'a>(
        tokens: &'a [Token],
        collections: bool,
        modules: bool,
        bindings: Option<&'a specialize::Bindings>,
        types: &'a TypeIndex,
    ) -> Line<'a> {
        let mut l = Line::with_profile(tokens, collections, modules);
        l.bindings = bindings;
        l.types = Some(types);
        l
    }
    fn block(&mut self, depth: usize) -> Res<Block> {
        let mut body = vec![];
        while self.i < self.lines.len() {
            // Owned copy so the line does not borrow self while statement helpers run.
            let tokens = self.lines[self.i].clone();
            let types = self.types.clone();
            let mut l = Self::line_for(
                &tokens,
                self.collections,
                self.modules,
                self.bindings,
                &types,
            );
            let p = l.t().p;
            if depth > 64 || tokens.len() > 257 {
                return Err(p.err(
                    3008,
                    "Limit of 64 nested blocks or 256 tokens per line exceeded",
                ));
            }
            // Check contextual Phase 2B block markers first
            if l.matches("end record")
                || l.matches("end choice")
                || l.matches("end match")
                || l.matches("end try")
                || (l.key() == "when" && !is_bare_assign(&tokens))
                || l.matches("on error")
            {
                if depth == 0 {
                    return Err(p.err(1003, "Unexpected block marker"));
                }
                break;
            }
            let (mut phrase, mut op) = if self.collections && l.key() == "append" {
                ("append", "append")
            } else if self.modules && l.key() == "use" {
                ("use", "use")
            } else if self.modules && l.key() == "export" {
                ("export", "export")
            } else if l.matches("remove entry") {
                ("remove entry", "removeentry")
            } else if l.key() == "match" && !is_bare_assign(&tokens) {
                ("match", "match")
            } else if l.key() == "try" && !is_bare_assign(&tokens) {
                ("try", "try")
            } else if l.matches("fail with code") {
                ("fail with code", "fail")
            } else if l.key() == "send" && !is_bare_assign(&tokens) && l.has_ahead_at_top("to") {
                ("send", "sendchannel")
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
                    | "removeentry"
                    | "match"
                    | "try"
                    | "fail"
                    | "sendchannel"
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
            match op {
                "use" => {
                    self.parse_use_stmt(&mut l, depth, p)?;
                    continue;
                }
                "export" => {
                    self.parse_export_stmt(&mut l, depth, p)?;
                    continue;
                }
                "define" => {
                    self.parse_define_stmt(&mut l, depth, p)?;
                    continue;
                }
                "if" => {
                    let stmt = self.parse_if_stmt(&mut l, depth, p)?;
                    body.push((p, stmt));
                    continue;
                }
                "match" => {
                    let stmt = self.parse_match_stmt(&mut l, depth, p)?;
                    body.push((p, stmt));
                    continue;
                }
                "try" => {
                    let stmt = self.parse_try_stmt(&mut l, depth, p)?;
                    body.push((p, stmt));
                    continue;
                }
                "repeat" | "while" => {
                    let stmt = self.parse_loop_stmt(&mut l, depth, p, op == "repeat")?;
                    body.push((p, stmt));
                    continue;
                }
                _ => (),
            }
            let stmt = self.parse_simple_stmt(&mut l, phrase, op, p)?;
            l.finish()?;
            body.push((p, stmt))
        }
        Ok(body)
    }
    #[inline(never)]
    fn parse_use_stmt(&mut self, l: &mut Line, depth: usize, p: Pos) -> Res<()> {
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
        Ok(())
    }
    #[inline(never)]
    fn parse_export_stmt(&mut self, l: &mut Line, depth: usize, p: Pos) -> Res<()> {
        if depth != 0 {
            return Err(p.err(1003, "Exports must be at top level"));
        }
        let name = l.name()?;
        l.finish()?;
        if self.exports.iter().any(|x| x.name == name) {
            return Err(p.err(2003, format!("Duplicate export '{name}'")));
        }
        self.exports.push(Export { p, name });
        Ok(())
    }
    #[inline(never)]
    fn parse_define_stmt(&mut self, l: &mut Line, depth: usize, p: Pos) -> Res<()> {
        if depth != 0 {
            return Err(p.err(1003, "Definitions must be at top level"));
        }
        if l.take("record") {
            let name = l.name()?;
            l.finish()?;
            if self.records.contains_key(&name) || self.enums.contains_key(&name) {
                return Err(p.err(2003, "Duplicate type definition"));
            }
            let mut fields = vec![];
            while let Some(ftoks) = self.lines.get(self.i) {
                let mut fl = Self::line_for(
                    ftoks,
                    self.collections,
                    self.modules,
                    self.bindings,
                    &self.types,
                );
                if fl.matches("end record") {
                    break;
                }
                let fp = fl.t().p;
                let fname = fl.name()?;
                fl.need("is")?;
                let fty = fl.ty()?;
                fl.finish()?;
                if fields.iter().any(|(k, _)| k == &fname) {
                    return Err(fp.err(2003, "Duplicate record field"));
                }
                fields.push((fname, fty));
                self.i += 1;
            }
            self.close("end record", p)?;
            self.record_order.push(name.clone());
            self.records.insert(name, RecordDef { p, fields });
            return Ok(());
        }
        if l.take("choice") {
            let name = l.name()?;
            l.finish()?;
            if self.records.contains_key(&name) || self.enums.contains_key(&name) {
                return Err(p.err(2003, "Duplicate type definition"));
            }
            let mut variants = vec![];
            while let Some(vtoks) = self.lines.get(self.i) {
                let mut vl = Self::line_for(
                    vtoks,
                    self.collections,
                    self.modules,
                    self.bindings,
                    &self.types,
                );
                if vl.matches("end choice") {
                    break;
                }
                let vp = vl.t().p;
                let vname = vl.name()?;
                vl.finish()?;
                if variants.iter().any(|v| v == &vname) {
                    return Err(vp.err(2003, "Duplicate choice variant"));
                }
                variants.push(vname);
                self.i += 1;
            }
            if variants.is_empty() {
                return Err(p.err(1002, "Choice must declare at least one variant"));
            }
            self.close("end choice", p)?;
            self.enum_order.push(name.clone());
            self.enums.insert(name, EnumDef { p, variants });
            return Ok(());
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
        Ok(())
    }
    #[inline(never)]
    fn parse_if_stmt(&mut self, l: &mut Line, depth: usize, p: Pos) -> Res<Stmt> {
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
            let mut marker = Self::line_for(
                tokens,
                self.collections,
                self.modules,
                self.bindings,
                &self.types,
            );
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
        Ok(Stmt::If(arms))
    }
    #[inline(never)]
    fn parse_match_stmt(&mut self, l: &mut Line, depth: usize, p: Pos) -> Res<Stmt> {
        let target = l.expr(0)?;
        l.finish()?;
        let mut arms = vec![];
        let mut otherwise = None;
        while let Some(mtoks) = self.lines.get(self.i) {
            let mut ml = Self::line_for(
                mtoks,
                self.collections,
                self.modules,
                self.bindings,
                &self.types,
            );
            if ml.matches("end match") {
                break;
            }
            if ml.take("when") {
                if otherwise.is_some() {
                    return Err(ml.t().p.err(1003, "Otherwise must be the last match arm"));
                }
                let variant = ml.name()?;
                ml.finish()?;
                self.i += 1;
                let arm_body = self.block(depth + 1)?;
                arms.push((variant, arm_body));
            } else {
                let (s, kind) = ml.lookup();
                if kind == "else" {
                    if otherwise.is_some() {
                        return Err(ml.t().p.err(1003, "Duplicate otherwise arm"));
                    }
                    ml.take(s);
                    ml.finish()?;
                    self.i += 1;
                    otherwise = Some(self.block(depth + 1)?);
                } else {
                    return Err(ml
                        .t()
                        .p
                        .err(1002, "Expected 'When', 'Otherwise' or 'End match'"));
                }
            }
        }
        if arms.is_empty() && otherwise.is_none() {
            return Err(p.err(1002, "Match must have at least one When arm"));
        }
        self.close("end match", p)?;
        Ok(Stmt::Match(target, arms, otherwise))
    }
    #[inline(never)]
    fn parse_try_stmt(&mut self, l: &mut Line, depth: usize, p: Pos) -> Res<Stmt> {
        l.finish()?;
        let try_body = self.block(depth + 1)?;
        let err_tokens = self
            .lines
            .get(self.i)
            .ok_or_else(|| p.err(1003, "Expected 'On error as'"))?;
        let mut on_err = Self::line_for(
            err_tokens,
            self.collections,
            self.modules,
            self.bindings,
            &self.types,
        );
        on_err.need("on error as")?;
        let err_name = on_err.name()?;
        on_err.finish()?;
        self.i += 1;
        let catch_body = self.block(depth + 1)?;
        self.close("end try", p)?;
        Ok(Stmt::Try(try_body, err_name, catch_body))
    }
    #[inline(never)]
    fn parse_loop_stmt(&mut self, l: &mut Line, depth: usize, p: Pos, fixed: bool) -> Res<Stmt> {
        if fixed {
            if l.tokens[l.end - 1].key != "times" {
                return Err(p.err(1002, "Repeat must end in times"));
            }
            l.end -= 1;
        }
        let cond = l.expr(0)?;
        l.finish()?;
        let inner = self.block(depth + 1)?;
        self.close(if fixed { "end repeat" } else { "end while" }, p)?;
        Ok(Stmt::Loop(fixed, cond, inner))
    }
    #[inline(never)]
    fn parse_simple_stmt(&mut self, l: &mut Line, phrase: &str, op: &str, p: Pos) -> Res<Stmt> {
        let stmt = match op {
            "fail" => {
                let end = l.end;
                let mut split = None;
                for j in l.i..end.saturating_sub(1) {
                    if l.tokens[j].key == "and" && l.tokens[j + 1].key == "message" {
                        split = Some(j);
                        break;
                    }
                }
                let split = split.ok_or_else(|| p.err(1002, "Expected 'and message' in Fail"))?;
                l.end = split;
                let code = l.expr(0)?;
                l.finish()?;
                l.end = end;
                l.i = split + 2;
                let msg = l.expr(0)?;
                Stmt::Fail(code, msg)
            }
            "removeentry" => {
                let key = l.expr(0)?;
                l.need("from")?;
                Stmt::RemoveEntry(l.name()?, key)
            }
            "sendchannel" => {
                let msg = l.expr(0)?;
                l.need("to")?;
                l.need("channel")?;
                let ch = l.atom()?;
                Stmt::Run("channel send".into(), vec![ch, msg])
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
        Ok(stmt)
    }
    fn close(&mut self, phrase: &str, p: Pos) -> Res<()> {
        let error = |pos: Pos| pos.err(1003, format!("Expected '{phrase}'"));
        let tokens = self.lines.get(self.i).ok_or_else(|| error(p))?;
        let mut l = Self::line_for(
            tokens,
            self.collections,
            self.modules,
            self.bindings,
            &self.types,
        );
        if !l.take(phrase) {
            return Err(error(l.t().p));
        }
        l.finish()?;
        self.i += 1;
        Ok(())
    }
}

fn prescan_types(lines: &[Vec<Token>], collections: bool) -> TypeIndex {
    let mut records = HashSet::new();
    let mut enums = HashSet::new();
    for tokens in lines {
        let mut l = Line::new(tokens, collections);
        let (phrase, op) = l.lookup();
        if op == "define" {
            l.take(phrase);
            if l.take("record") {
                if let Ok(name) = l.name() {
                    if l.finish().is_ok() {
                        records.insert(name);
                    }
                }
            } else if l.take("choice") {
                if let Ok(name) = l.name() {
                    if l.finish().is_ok() {
                        enums.insert(name);
                    }
                }
            }
        }
    }
    TypeIndex { records, enums }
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
    let types = prescan_types(&lines, collections);
    let mut parser = Parser {
        bindings,
        types,
        collections,
        modules,
        lines,
        i: 0,
        defs: HashMap::new(),
        order: vec![],
        imports: vec![],
        exports: vec![],
        records: HashMap::new(),
        record_order: vec![],
        enums: HashMap::new(),
        enum_order: vec![],
    };
    let body = parser.block(0)?;
    Ok(Program {
        body,
        defs: parser.defs,
        order: parser.order,
        imports: parser.imports,
        exports: parser.exports,
        records: parser.records,
        record_order: parser.record_order,
        enums: parser.enums,
        enum_order: parser.enum_order,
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
