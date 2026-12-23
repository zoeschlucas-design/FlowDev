// Portable structured instructions. The decoder checks the entire image
// before returning a program to the VM. See docs/FLOWB.md.
use super::*;
use std::fmt::Write as _;

const MAGIC: &[u8] = b"FLOWB\x01\x00\x01";
const LIST_MAGIC: &[u8] = b"FLOWB\x02\x00\x01";
const EXT_MAGIC: &[u8] = b"FLOWB\x03\x00\x01";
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

fn primitive_tag(t: &Ty) -> Option<u8> {
    match t {
        Ty::Whole => Some(0),
        Ty::Decimal => Some(1),
        Ty::Text => Some(2),
        Ty::Boolean => Some(3),
        Ty::Nothing => Some(4),
        _ => None,
    }
}

fn tag_primitive(tag: u8) -> Option<Ty> {
    match tag {
        0 => Some(Ty::Whole),
        1 => Some(Ty::Decimal),
        2 => Some(Ty::Text),
        3 => Some(Ty::Boolean),
        4 => Some(Ty::Nothing),
        _ => None,
    }
}

fn ty_needs_v3(t: &Ty) -> bool {
    match t {
        Ty::Whole | Ty::Decimal | Ty::Text | Ty::Boolean | Ty::Nothing => false,
        Ty::List(inner) => primitive_tag(inner).is_none(),
        Ty::Map(_, _) | Ty::Record(_) | Ty::Enum(_) | Ty::Error => true,
    }
}

fn expr_needs_v3(e: &Expr) -> bool {
    if e.ty.as_ref().is_some_and(ty_needs_v3) {
        return true;
    }
    match &e.kind {
        Kind::List(t, items) => {
            ty_needs_v3(t) || primitive_tag(t).is_none() || items.iter().any(expr_needs_v3)
        }
        Kind::Item(a, b) | Kind::Byte(a, b) => expr_needs_v3(a) || expr_needs_v3(b),
        Kind::Length(a) => expr_needs_v3(a),
        Kind::Map(..)
        | Kind::MapGet(..)
        | Kind::MapHas(..)
        | Kind::Count(..)
        | Kind::RecordNew(..)
        | Kind::Field(..)
        | Kind::EnumLit(..) => true,
        Kind::Lit(_) | Kind::Read(_) => false,
        Kind::Call(_, args) | Kind::QualifiedCall(_, _, args) | Kind::Apply(_, args) => {
            args.iter().any(expr_needs_v3)
        }
    }
}

fn block_needs_v3(body: &Block) -> bool {
    body.iter().any(|(_, s)| match s {
        Stmt::Append(_, e) | Stmt::Say(e) => expr_needs_v3(e),
        Stmt::Set(_, t, e) => t.as_ref().is_some_and(ty_needs_v3) || expr_needs_v3(e),
        Stmt::Ask(_, _, t) => ty_needs_v3(t),
        Stmt::If(arms) => arms
            .iter()
            .any(|(c, b)| c.as_ref().is_some_and(expr_needs_v3) || block_needs_v3(b)),
        Stmt::Loop(_, e, b) => expr_needs_v3(e) || block_needs_v3(b),
        Stmt::Run(_, args) | Stmt::QualifiedRun(_, _, args) => args.iter().any(expr_needs_v3),
        Stmt::Return(e) => e.as_ref().is_some_and(expr_needs_v3),
        Stmt::Break | Stmt::Continue | Stmt::Halt => false,
        Stmt::SetField(..)
        | Stmt::SetEntry(..)
        | Stmt::RemoveEntry(..)
        | Stmt::Match(..)
        | Stmt::Fail(..)
        | Stmt::Try(..) => true,
    })
}

fn program_needs_v3(prog: &Program) -> bool {
    !prog.record_order.is_empty()
        || !prog.enum_order.is_empty()
        || prog.defs.values().any(|d| {
            d.params.iter().any(|(_, t)| ty_needs_v3(t))
                || d.result.as_ref().is_some_and(ty_needs_v3)
                || block_needs_v3(&d.body)
        })
        || block_needs_v3(&prog.body)
}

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
        if self.0[5] < 2 {
            self.0[5] = 2;
        }
    }
    fn ty(&mut self, t: Option<&Ty>) {
        let Some(t) = t else {
            self.byte(0);
            return;
        };
        if let Some(tag) = primitive_tag(t) {
            self.byte(1 + tag);
            return;
        }
        match t {
            Ty::List(inner) => {
                if let Some(tag) = primitive_tag(inner) {
                    self.collections();
                    self.byte(6 + tag);
                } else {
                    self.byte(12);
                    self.ty(Some(inner));
                }
            }
            Ty::Error => self.byte(11),
            Ty::Map(k, v) => {
                self.byte(13);
                self.ty(Some(k));
                self.ty(Some(v));
            }
            Ty::Record(name) => {
                self.byte(14);
                self.text(name);
            }
            Ty::Enum(name) => {
                self.byte(15);
                self.text(name);
            }
            _ => unreachable!(),
        }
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
                self.ty(Some(t));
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
            Kind::Map(k_ty, v_ty, entries) => {
                self.byte(33);
                self.ty(Some(k_ty));
                self.ty(Some(v_ty));
                self.count(entries.len());
                for (k, v) in entries {
                    self.expr(k);
                    self.expr(v);
                }
            }
            Kind::MapGet(k, m) => {
                self.byte(13);
                self.expr(k);
                self.expr(m);
            }
            Kind::MapHas(k, m) => {
                self.byte(14);
                self.expr(k);
                self.expr(m);
            }
            Kind::Count(target) => {
                self.byte(15);
                self.expr(target);
            }
            Kind::RecordNew(rname, fields) => {
                self.byte(30);
                self.text(rname);
                self.count(fields.len());
                for (fname, fexpr) in fields {
                    self.text(fname);
                    self.expr(fexpr);
                }
            }
            Kind::Field(fname, target) => {
                self.byte(31);
                self.text(fname);
                self.expr(target);
            }
            Kind::EnumLit(ename, vname) => {
                self.byte(32);
                self.text(ename);
                self.text(vname);
            }
            Kind::Lit(v) => match v {
                Value::List(..)
                | Value::Map(..)
                | Value::Record(..)
                | Value::Enum(..)
                | Value::Error { .. } => unreachable!("compound values are built by instructions"),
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
            Kind::QualifiedCall(..) => unreachable!("qualified calls are lowered before encoding"),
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
                Stmt::SetField(var, fname, val) => {
                    self.byte(45);
                    self.text(var);
                    self.text(fname);
                    self.expr(val);
                }
                Stmt::SetEntry(var, k, v) => {
                    self.byte(46);
                    self.text(var);
                    self.expr(k);
                    self.expr(v);
                }
                Stmt::RemoveEntry(var, k) => {
                    self.byte(47);
                    self.text(var);
                    self.expr(k);
                }
                Stmt::Match(target, arms, otherwise) => {
                    self.byte(48);
                    self.expr(target);
                    self.count(arms.len());
                    for (vname, b) in arms {
                        self.text(vname);
                        self.block(b);
                    }
                    self.byte(otherwise.is_some() as u8);
                    if let Some(b) = otherwise {
                        self.block(b);
                    }
                }
                Stmt::Fail(code, msg) => {
                    self.byte(49);
                    self.expr(code);
                    self.expr(msg);
                }
                Stmt::Try(try_body, err_name, catch_body) => {
                    self.byte(50);
                    self.block(try_body);
                    self.text(err_name);
                    self.block(catch_body);
                }
                Stmt::Say(e) => {
                    self.byte(32);
                    self.expr(e)
                }
                Stmt::Set(n, t, e) => {
                    self.byte(33);
                    self.text(n);
                    self.ty(t.as_ref());
                    self.expr(e)
                }
                Stmt::Ask(q, n, t) => {
                    self.byte(34);
                    self.text(q);
                    self.text(n);
                    self.ty(Some(t))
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
                Stmt::QualifiedRun(..) => {
                    unreachable!("qualified calls are lowered before encoding")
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
    let v3 = program_needs_v3(&prog);
    let mut w = Writer(if v3 { EXT_MAGIC } else { MAGIC }.to_vec(), positions);
    if v3 {
        w.count(prog.record_order.len());
        for rname in &prog.record_order {
            let def = &prog.records[rname];
            w.pos(def.p);
            w.text(rname);
            w.count(def.fields.len());
            for (fname, fty) in &def.fields {
                w.text(fname);
                w.ty(Some(fty));
            }
        }
        w.count(prog.enum_order.len());
        for ename in &prog.enum_order {
            let def = &prog.enums[ename];
            w.pos(def.p);
            w.text(ename);
            w.count(def.variants.len());
            for vname in &def.variants {
                w.text(vname);
            }
        }
    }
    w.count(prog.order.len());
    for n in &prog.order {
        let d = &prog.defs[n];
        w.pos(d.p);
        w.text(n);
        w.ty(d.result.as_ref());
        w.count(d.params.len());
        for (k, t) in &d.params {
            w.text(k);
            w.ty(Some(t))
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
    version: u8,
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
        self.ty_depth(0)
    }
    fn ty_depth(&mut self, depth: usize) -> Valid<Option<Ty>> {
        if depth > 16 {
            return Err("Type nesting limit exceeded");
        }
        match self.byte()? {
            0 => Ok(None),
            v @ 1..=5 => Ok(Some(tag_primitive(v - 1).ok_or("Invalid type")?)),
            v @ 6..=10 if self.version >= 2 => {
                Ok(Some(tag_primitive(v - 6).ok_or("Invalid type")?.list()))
            }
            11 if self.version >= 3 => Ok(Some(Ty::Error)),
            12 if self.version >= 3 => {
                let inner = self
                    .ty_depth(depth + 1)?
                    .ok_or("Missing list element type")?;
                Ok(Some(inner.list()))
            }
            13 if self.version >= 3 => {
                let k = self.ty_depth(depth + 1)?.ok_or("Missing map key type")?;
                let v = self.ty_depth(depth + 1)?.ok_or("Missing map value type")?;
                Ok(Some(Ty::map(k, v)))
            }
            14 if self.version >= 3 => Ok(Some(Ty::Record(self.name()?))),
            15 if self.version >= 3 => Ok(Some(Ty::Enum(self.name()?))),
            _ => Err("Invalid type"),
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
        Ok(Pos { file: 0, line, col })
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
            9 if self.version >= 2 => {
                let t = self.required()?;
                if self.version == 2 {
                    t.scalar(p).map_err(|_| "Invalid element type")?;
                }
                self.log(at, p, format_args!("LIST {t:?}"));
                Kind::List(t, self.args(depth + 1)?)
            }
            10 if self.version >= 2 => {
                self.log(at, p, "ITEM");
                Kind::Item(
                    Box::new(self.expr(depth + 1)?),
                    Box::new(self.expr(depth + 1)?),
                )
            }
            11 if self.version >= 2 => {
                self.log(at, p, "LENGTH");
                Kind::Length(Box::new(self.expr(depth + 1)?))
            }
            12 if self.version >= 2 => {
                self.log(at, p, "BYTE");
                Kind::Byte(
                    Box::new(self.expr(depth + 1)?),
                    Box::new(self.expr(depth + 1)?),
                )
            }
            13 if self.version >= 3 => {
                self.log(at, p, "MAP_GET");
                Kind::MapGet(
                    Box::new(self.expr(depth + 1)?),
                    Box::new(self.expr(depth + 1)?),
                )
            }
            14 if self.version >= 3 => {
                self.log(at, p, "MAP_HAS");
                Kind::MapHas(
                    Box::new(self.expr(depth + 1)?),
                    Box::new(self.expr(depth + 1)?),
                )
            }
            15 if self.version >= 3 => {
                self.log(at, p, "COUNT");
                Kind::Count(Box::new(self.expr(depth + 1)?))
            }
            30 if self.version >= 3 => {
                let rname = self.name()?;
                let n = self.count()?;
                if n > 256 {
                    return Err("Too many record fields");
                }
                self.log(at, p, format_args!("NEW_RECORD {rname} ({n})"));
                let mut fields = Vec::with_capacity(n);
                for _ in 0..n {
                    let fname = self.name()?;
                    let val = self.expr(depth + 1)?;
                    fields.push((fname, val));
                }
                Kind::RecordNew(rname, fields)
            }
            31 if self.version >= 3 => {
                let fname = self.name()?;
                self.log(at, p, format_args!("FIELD {fname}"));
                Kind::Field(fname, Box::new(self.expr(depth + 1)?))
            }
            32 if self.version >= 3 => {
                let ename = self.name()?;
                let vname = self.name()?;
                self.log(at, p, format_args!("CHOICE {ename}::{vname}"));
                Kind::EnumLit(ename, vname)
            }
            33 if self.version >= 3 => {
                let k_ty = self.required()?;
                let v_ty = self.required()?;
                let n = self.count()?;
                if n > 256 {
                    return Err("Too many map entries");
                }
                self.log(at, p, format_args!("MAP {k_ty:?} -> {v_ty:?} ({n})"));
                let mut entries = Vec::with_capacity(n);
                for _ in 0..n {
                    entries.push((self.expr(depth + 1)?, self.expr(depth + 1)?));
                }
                Kind::Map(k_ty, v_ty, entries)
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
                44 if self.version >= 2 => {
                    let n = self.name()?;
                    self.log(at, p, format_args!("APPEND {n}"));
                    Stmt::Append(n, self.expr(0)?)
                }
                45 if self.version >= 3 => {
                    let var = self.name()?;
                    let fname = self.name()?;
                    self.log(at, p, format_args!("SET_FIELD {var}.{fname}"));
                    Stmt::SetField(var, fname, self.expr(0)?)
                }
                46 if self.version >= 3 => {
                    let var = self.name()?;
                    self.log(at, p, format_args!("SET_ENTRY {var}"));
                    let k = self.expr(0)?;
                    let v = self.expr(0)?;
                    Stmt::SetEntry(var, k, v)
                }
                47 if self.version >= 3 => {
                    let var = self.name()?;
                    self.log(at, p, format_args!("REMOVE_ENTRY {var}"));
                    Stmt::RemoveEntry(var, self.expr(0)?)
                }
                48 if self.version >= 3 => {
                    let target = self.expr(0)?;
                    let n = self.count()?;
                    if n > 256 {
                        return Err("Too many match arms");
                    }
                    self.log(at, p, format_args!("MATCH ({n})"));
                    let mut arms = Vec::with_capacity(n);
                    for _ in 0..n {
                        let vname = self.name()?;
                        let b = self.block(depth + 1)?;
                        arms.push((vname, b));
                    }
                    let otherwise = match self.byte()? {
                        0 => None,
                        1 => Some(self.block(depth + 1)?),
                        _ => return Err("Invalid match otherwise flag"),
                    };
                    Stmt::Match(target, arms, otherwise)
                }
                49 if self.version >= 3 => {
                    self.log(at, p, "FAIL");
                    let code = self.expr(0)?;
                    let msg = self.expr(0)?;
                    Stmt::Fail(code, msg)
                }
                50 if self.version >= 3 => {
                    self.log(at, p, "TRY");
                    let try_body = self.block(depth + 1)?;
                    let err_name = self.name()?;
                    let catch_body = self.block(depth + 1)?;
                    Stmt::Try(try_body, err_name, catch_body)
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
    let version = if data.starts_with(MAGIC) {
        1
    } else if data.starts_with(LIST_MAGIC) {
        2
    } else if data.starts_with(EXT_MAGIC) {
        3
    } else {
        return Err("Unsupported Flow bytecode header, version or size");
    };
    if data.len() > MAX {
        return Err("Unsupported Flow bytecode header, version or size");
    }
    let mut r = Reader {
        data: &data[MAGIC.len()..],
        offset: MAGIC.len(),
        nodes: 0,
        version,
        listing: list.then(String::new),
    };
    let mut records = HashMap::new();
    let mut record_order = vec![];
    let mut enums = HashMap::new();
    let mut enum_order = vec![];
    if version >= 3 {
        let rcount = r.count()?;
        if rcount > 1024 {
            return Err("Too many record definitions");
        }
        for _ in 0..rcount {
            let at = r.offset;
            let p = r.pos()?;
            let rname = r.name()?;
            if records.contains_key(&rname) {
                return Err("Duplicate record definition");
            }
            let fcount = r.count()?;
            if fcount > 256 {
                return Err("Too many record fields");
            }
            let mut fields = Vec::with_capacity(fcount);
            for _ in 0..fcount {
                let fname = r.name()?;
                if fields.iter().any(|(k, _)| k == &fname) {
                    return Err("Duplicate record field");
                }
                let fty = r.required()?;
                fields.push((fname, fty));
            }
            r.log(at, p, format_args!("RECORD {rname} {fields:?}"));
            record_order.push(rname.clone());
            records.insert(rname, RecordDef { p, fields });
        }
        let ecount = r.count()?;
        if ecount > 1024 {
            return Err("Too many choice definitions");
        }
        for _ in 0..ecount {
            let at = r.offset;
            let p = r.pos()?;
            let ename = r.name()?;
            if records.contains_key(&ename) || enums.contains_key(&ename) {
                return Err("Duplicate choice definition");
            }
            let vcount = r.count()?;
            if vcount == 0 || vcount > 256 {
                return Err("Invalid choice variant count");
            }
            let mut variants = Vec::with_capacity(vcount);
            for _ in 0..vcount {
                let vname = r.name()?;
                if variants.iter().any(|v| v == &vname) {
                    return Err("Duplicate choice variant");
                }
                variants.push(vname);
            }
            r.log(at, p, format_args!("CHOICE {ename} {variants:?}"));
            enum_order.push(ename.clone());
            enums.insert(ename, EnumDef { p, variants });
        }
    }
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
    let typed = check::analyze(Program {
        body,
        defs,
        order,
        imports: vec![],
        exports: vec![],
        records,
        record_order,
        enums,
        enum_order,
    })
    .map_err(|_| "Invalid bytecode types, names or control flow")?;
    Ok((typed, r.listing))
}
