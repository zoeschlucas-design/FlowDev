// Portable structured instructions. The decoder checks the entire image
// before returning a program to the VM. See docs/FLOWB.md.
use super::*;
use std::fmt::Write as _;
const MAGIC: &[u8] = b"FLOWB\x01\x00\x01";
const LIST_MAGIC: &[u8] = b"FLOWB\x02\x00\x01";
const TYPES: [Ty; 5] = [Ty::Whole, Ty::Decimal, Ty::Text, Ty::Boolean, Ty::Nothing];
const OPS: [Op; 14] = [
    Op::Or,
    Op::And,
    Op::Not,
    Op::Eq,
    Op::Ne,
    Op::Gt,
    Op::Lt,
    Op::Ge,
    Op::Le,
    Op::Concat,
    Op::Plus,
    Op::Minus,
    Op::Times,
    Op::Divide,
];
pub const MAX: usize = 32 * 1024 * 1024;
struct Writer(Vec<u8>, bool);
impl Writer {
    fn byte(&mut self, n: u8) {
        self.0.push(n)
    }
    fn count(&mut self, n: usize) {
        self.0.extend((n as u32).to_le_bytes())
    }
    fn text(&mut self, s: &str) {
        self.count(s.len());
        self.0.extend(s.as_bytes())
    }
    fn pos(&mut self, p: Pos) {
        if !self.1 {
            return;
        }
        self.count(p.line);
        self.count(p.col)
    }
    fn collections(&mut self) {
        self.0[5] = 2
    }
    fn ty(&mut self, t: Option<Ty>) {
        if let Some(Ty::List(t)) = t {
            self.collections();
            self.byte(6 + TYPES.iter().position(|v| v == t).unwrap() as u8);
            return;
        }
        self.byte(t.map_or(0, |x| 1 + TYPES.iter().position(|v| *v == x).unwrap() as u8))
    }
    fn args(&mut self, args: &[Expr]) {
        self.count(args.len());
        for arg in args {
            self.expr(arg)
        }
    }
    fn expr(&mut self, e: &Expr) {
        self.pos(e.p);
        match &e.kind {
            Kind::List(t, items) => {
                self.collections();
                self.byte(9);
                self.ty(Some(*t));
                self.args(items)
            }
            Kind::Item(i, list) => {
                self.collections();
                self.byte(10);
                self.expr(i);
                self.expr(list)
            }
            Kind::Length(list) => {
                self.collections();
                self.byte(11);
                self.expr(list)
            }
            Kind::Byte(i, text) => {
                self.collections();
                self.byte(12);
                self.expr(i);
                self.expr(text)
            }
            Kind::Lit(v) => match v {
                Value::List(..) => unreachable!("lists are built by instructions"),
                Value::Whole(x) | Value::Decimal(x) => {
                    self.byte(if matches!(v, Value::Whole(_)) { 1 } else { 2 });
                    self.0.extend(x.to_le_bytes())
                }
                Value::Text(s) => {
                    self.byte(3);
                    self.text(s)
                }
                Value::Boolean(b) => self.byte(if *b { 4 } else { 5 }),
                Value::Nothing => self.byte(6),
            },
            Kind::Read(n) => {
                self.byte(7);
                self.text(n)
            }
            Kind::Call(n, args) => {
                self.byte(8);
                self.text(n);
                self.args(args)
            }
            Kind::Apply(op, args) => {
                self.byte(16 + OPS.iter().position(|x| x == op).unwrap() as u8);
                for arg in args {
                    self.expr(arg)
                }
            }
        }
    }
    fn block(&mut self, body: &Block) {
        self.count(body.len());
        for (p, s) in body {
            self.pos(*p);
            match s {
                Stmt::Append(n, e) => {
                    self.collections();
                    self.byte(44);
                    self.text(n);
                    self.expr(e)
                }
                Stmt::Say(e) => {
                    self.byte(32);
                    self.expr(e)
                }
                Stmt::Set(n, t, e) => {
                    self.byte(33);
                    self.text(n);
                    self.ty(*t);
                    self.expr(e)
                }
                Stmt::Ask(q, n, t) => {
                    self.byte(34);
                    self.text(q);
                    self.text(n);
                    self.ty(Some(*t))
                }
                Stmt::If(arms) => {
                    self.byte(35);
                    self.count(arms.len());
                    for (c, b) in arms {
                        self.byte(c.is_some() as u8);
                        if let Some(e) = c {
                            self.expr(e)
                        }
                        self.block(b)
                    }
                }
                Stmt::Loop(fixed, e, b) => {
                    self.byte(if *fixed { 36 } else { 37 });
                    self.expr(e);
                    self.block(b)
                }
                Stmt::Run(n, args) => {
                    self.byte(38);
                    self.text(n);
                    self.args(args)
                }
                Stmt::Return(e) => {
                    self.byte(if e.is_some() { 39 } else { 40 });
                    if let Some(e) = e {
                        self.expr(e)
                    }
                }
                Stmt::Break => self.byte(41),
                Stmt::Continue => self.byte(42),
                Stmt::Halt => self.byte(43),
            }
        }
    }
}
pub fn encode(typed: check::Typed) -> Vec<u8> {
    serialize(typed, true)
}
pub fn normalized(typed: check::Typed) -> Vec<u8> {
    serialize(typed, false)
}
fn serialize(typed: check::Typed, positions: bool) -> Vec<u8> {
    let prog = typed.into_program();
    let mut w = Writer(MAGIC.to_vec(), positions);
    w.count(prog.order.len());
    for n in &prog.order {
        let d = &prog.defs[n];
        w.pos(d.p);
        w.text(n);
        w.ty(d.result);
        w.count(d.params.len());
        for (k, t) in &d.params {
            w.text(k);
            w.ty(Some(*t))
        }
        w.block(&d.body)
    }
    w.block(&prog.body);
    w.0
}
// A newer source vocabulary must never invalidate previously valid images.
fn reserved_v01(word: &str) -> bool {
    use std::sync::OnceLock;
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS
        .get_or_init(|| {
            include_str!("../vocabulary/flowb-0.1.txt")
                .split_whitespace()
                .collect()
        })
        .binary_search(&word)
        .is_ok()
}
type Valid<T> = Result<T, &'static str>;
struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    nodes: usize,
    collections: bool,
    listing: Option<String>,
}
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Valid<&[u8]> {
        let s = self.data.get(..n).ok_or("Truncated bytecode")?;
        self.data = &self.data[n..];
        self.offset += n;
        Ok(s)
    }
    fn byte(&mut self) -> Valid<u8> {
        Ok(self.take(1)?[0])
    }
    fn count(&mut self) -> Valid<usize> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    fn text(&mut self, max: usize) -> Valid<String> {
        let n = self.count()?;
        if n > max {
            return Err("String length exceeds limit");
        }
        Ok(std::str::from_utf8(self.take(n)?)
            .map_err(|_| "Invalid UTF-8")?
            .to_owned())
    }
    fn name(&mut self) -> Valid<String> {
        let s = self.text(8388608)?;
        if s.split(' ').any(|w| {
            !w.starts_with(|x: char| x.is_ascii_lowercase())
                || !w
                    .bytes()
                    .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit())
                || reserved_v01(w)
        }) {
            return Err("Invalid symbol");
        }
        Ok(s)
    }
    fn ty(&mut self) -> Valid<Option<Ty>> {
        match self.byte()? {
            0 => Ok(None),
            v @ 6..=10 if self.collections => Ok(Some(Ty::List(&TYPES[(v - 6) as usize]))),
            v => Ok(Some(*TYPES.get(v as usize - 1).ok_or("Invalid type")?)),
        }
    }
    fn required(&mut self) -> Valid<Ty> {
        self.ty()?.ok_or("Missing type")
    }
    fn pos(&mut self) -> Valid<Pos> {
        self.nodes += 1;
        let line = self.count()?;
        let col = self.count()?;
        if line == 0 || col == 0 || line > 8388609 || col > 8388609 || self.nodes > 500000 {
            return Err("Invalid position or instruction limit exceeded");
        }
        Ok(Pos { line, col })
    }
    fn log(&mut self, offset: usize, p: Pos, op: impl std::fmt::Display) {
        if let Some(list) = &mut self.listing {
            let _ = writeln!(list, "{offset:08x}  {}:{}  {op}", p.line, p.col);
        }
    }
    fn args(&mut self, depth: usize) -> Valid<Vec<Expr>> {
        let count = self.count()?;
        if count > 256 {
            return Err("Too many arguments");
        }
        let mut args = Vec::new();
        for _ in 0..count {
            args.push(self.expr(depth)?)
        }
        Ok(args)
    }
    fn expr(&mut self, depth: usize) -> Valid<Expr> {
        if depth > 256 {
            return Err("Expression nesting limit exceeded");
        }
        let at = self.offset;
        let p = self.pos()?;
        let op = self.byte()?;
        let kind = match op {
            1..=6 => {
                let v = match op {
                    1 | 2 => {
                        let x = i64::from_le_bytes(self.take(8)?.try_into().unwrap());
                        if op == 1 {
                            Value::Whole(x)
                        } else {
                            Value::Decimal(x)
                        }
                    }
                    3 => Value::Text(self.text(1048576)?.into()),
                    4 | 5 => Value::Boolean(op == 4),
                    _ => Value::Nothing,
                };
                self.log(at, p, format_args!("CONST {v:?}"));
                Kind::Lit(v)
            }
            7 | 8 => {
                let name = self.name()?;
                if op == 7 {
                    self.log(at, p, format_args!("LOAD {name}"));
                    Kind::Read(name)
                } else {
                    self.log(at, p, format_args!("CALL {name}"));
                    Kind::Call(name, self.args(depth + 1)?)
                }
            }
            9 if self.collections => {
                let t = self
                    .required()?
                    .scalar(p)
                    .map_err(|_| "Invalid element type")?;
                self.log(at, p, format_args!("LIST {t:?}"));
                Kind::List(t, self.args(depth + 1)?)
            }
            10 if self.collections => {
                self.log(at, p, "ITEM");
                Kind::Item(
                    Box::new(self.expr(depth + 1)?),
                    Box::new(self.expr(depth + 1)?),
                )
            }
            11 if self.collections => {
                self.log(at, p, "LENGTH");
                Kind::Length(Box::new(self.expr(depth + 1)?))
            }
            12 if self.collections => {
                self.log(at, p, "BYTE");
                Kind::Byte(
                    Box::new(self.expr(depth + 1)?),
                    Box::new(self.expr(depth + 1)?),
                )
            }
            16..=29 => {
                let op = OPS[(op - 16) as usize];
                self.log(at, p, format_args!("{op:?}"));
                let mut args = vec![self.expr(depth + 1)?];
                if op != Op::Not {
                    args.push(self.expr(depth + 1)?)
                }
                Kind::Apply(op, args)
            }
            _ => return Err("Unknown expression opcode"),
        };
        Ok(Expr::new(p, kind))
    }
    fn block(&mut self, depth: usize) -> Valid<Block> {
        if depth > 64 {
            return Err("Block nesting limit exceeded");
        }
        let mut body = vec![];
        for _ in 0..self.count()? {
            let at = self.offset;
            let p = self.pos()?;
            let op = self.byte()?;
            let s = match op {
                32 => {
                    self.log(at, p, "SAY");
                    Stmt::Say(self.expr(0)?)
                }
                33 => {
                    let name = self.name()?;
                    let t = self.required()?;
                    self.log(at, p, format_args!("STORE {name} {t:?}"));
                    Stmt::Set(name, Some(t), self.expr(0)?)
                }
                34 => {
                    let prompt = self.text(1048576)?;
                    let name = self.name()?;
                    let t = self.required()?;
                    self.log(at, p, format_args!("ASK {prompt:?} {name} {t:?}"));
                    Stmt::Ask(prompt, name, t)
                }
                35 => {
                    let n = self.count()?;
                    if n == 0 || n > 250000 {
                        return Err("Invalid branch count");
                    }
                    self.log(at, p, format_args!("IF {n}"));
                    let mut arms = vec![];
                    for i in 0..n {
                        let c = match self.byte()? {
                            1 => Some(self.expr(0)?),
                            0 if i > 0 && i + 1 == n => None,
                            _ => return Err("Invalid alternative"),
                        };
                        arms.push((c, self.block(depth + 1)?))
                    }
                    Stmt::If(arms)
                }
                36 | 37 => {
                    self.log(at, p, if op == 36 { "REPEAT" } else { "WHILE" });
                    Stmt::Loop(op == 36, self.expr(0)?, self.block(depth + 1)?)
                }
                38 => {
                    let n = self.name()?;
                    self.log(at, p, format_args!("RUN {n}"));
                    Stmt::Run(n, self.args(0)?)
                }
                39 => {
                    self.log(at, p, "RETURN_VALUE");
                    Stmt::Return(Some(self.expr(0)?))
                }
                40 => {
                    self.log(at, p, "RETURN");
                    Stmt::Return(None)
                }
                41 => {
                    self.log(at, p, "BREAK");
                    Stmt::Break
                }
                42 => {
                    self.log(at, p, "CONTINUE");
                    Stmt::Continue
                }
                44 if self.collections => {
                    let n = self.name()?;
                    self.log(at, p, format_args!("APPEND {n}"));
                    Stmt::Append(n, self.expr(0)?)
                }
                43 => {
                    self.log(at, p, "HALT");
                    Stmt::Halt
                }
                _ => return Err("Unknown instruction"),
            };
            body.push((p, s))
        }
        Ok(body)
    }
}
pub fn decode(data: &[u8], list: bool) -> Valid<(check::Typed, Option<String>)> {
    let collections = data.starts_with(LIST_MAGIC);
    if data.len() > MAX || (!collections && !data.starts_with(MAGIC)) {
        return Err("Unsupported Flow bytecode header, version or size");
    }
    let mut r = Reader {
        data: &data[MAGIC.len()..],
        offset: MAGIC.len(),
        nodes: 0,
        collections,
        listing: list.then(String::new),
    };
    let mut defs = HashMap::new();
    let mut order = vec![];
    for _ in 0..r.count()? {
        let at = r.offset;
        let p = r.pos()?;
        let n = r.name()?;
        let result = r.ty()?;
        if defs.contains_key(&n) {
            return Err("Duplicate definition");
        }
        let mut params = Vec::new();
        let count = r.count()?;
        if count > 256 {
            return Err("Too many parameters");
        }
        for _ in 0..count {
            let k = r.name()?;
            if params.iter().any(|(x, _)| x == &k) {
                return Err("Duplicate parameter");
            }
            params.push((k, r.required()?))
        }
        r.log(at, p, format_args!("DEFINE {n} {params:?} -> {result:?}"));
        let body = r.block(1)?;
        order.push(n.clone());
        defs.insert(
            n,
            Def {
                p,
                params,
                result,
                body,
            },
        );
    }
    let body = r.block(0)?;
    if !r.data.is_empty() {
        return Err("Trailing bytecode");
    }
    let typed = check::analyze(Program { body, defs, order })
        .map_err(|_| "Invalid bytecode types, names or control flow")?;
    Ok((typed, r.listing))
}
