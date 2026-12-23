// Direct binary emitter for the scalar Wasm preview. No imports or start function.
// Memory: output, 32 scratch bytes for signed digits, immutable literal pool.
use super::*;
const LIMIT: i64 = 4 << 20;
const POOL: i64 = LIMIT + 32;
fn unsigned(out: &mut Vec<u8>, mut x: usize) {
    while x >= 128 {
        out.push(x as u8 | 128);
        x >>= 7;
    }
    out.push(x as u8);
}
fn signed(out: &mut Vec<u8>, mut x: i64) {
    loop {
        let b = x as u8 & 127;
        x >>= 7;
        if (x == 0 && b < 64) || (x == -1 && b >= 64) {
            out.push(b);
            break;
        }
        out.push(b | 128);
    }
}
fn section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    unsigned(out, body.len());
    out.extend(body);
}
fn unsupported(p: Pos) -> Error {
    p.err(
        5002,
        "Unsupported WebAssembly preview operation. Use flow run for this program.",
    )
}

// All Flow scalar locals are i64. Locals 0..3 hold fuel, lhs, rhs, result.
// The output length is global 0, published only after a complete line fits.
#[derive(Default)]
struct Code {
    bytes: Vec<u8>,
    data: Vec<u8>,
    vars: HashMap<String, usize>,
    count: usize,
}
impl Code {
    fn op(&mut self, b: &[u8]) {
        self.bytes.extend(b)
    }
    fn int(&mut self, x: i64) {
        self.bytes.push(0x41);
        signed(&mut self.bytes, x)
    }
    fn whole(&mut self, x: i64) {
        self.bytes.push(0x42);
        signed(&mut self.bytes, x)
    }
    fn local(&mut self, op: u8, i: usize) {
        self.bytes.push(op);
        unsigned(&mut self.bytes, i)
    }
    fn alloc(&mut self) -> usize {
        self.count += 1;
        self.count + 6
    }
    fn fail_if(&mut self, code: i64) {
        self.op(&[4, 0x40]);
        self.int(code);
        self.op(&[0x0f, 0x0b]);
    }
    fn tick(&mut self) {
        self.op(&[0x20, 0, 0x50]);
        self.fail_if(3008);
        self.op(&[0x20, 0, 0x42, 1, 0x7d, 0x21, 0]);
    }
    fn expr(&mut self, e: &Expr) -> Res<()> {
        if !matches!(e.ty, Some(Ty::Whole | Ty::Boolean)) {
            return Err(unsupported(e.p));
        }
        self.tick();
        match &e.kind {
            Kind::Lit(Value::Whole(n)) => self.whole(*n),
            Kind::Lit(Value::Boolean(b)) => self.whole(i64::from(*b)),
            Kind::Read(n) => self.local(0x20, self.vars[n]),
            Kind::Apply(op, args) => {
                use Op::*;
                self.expr(&args[0])?;
                match op {
                    Not => self.op(&[0x50, 0xad]),
                    And | Or => {
                        self.op(&[0xa7, 4, 0x7e]); // if (result i64)
                        if *op == And {
                            self.expr(&args[1])?
                        } else {
                            self.whole(1)
                        }
                        self.op(&[5]);
                        if *op == Or {
                            self.expr(&args[1])?
                        } else {
                            self.whole(0)
                        }
                        self.op(&[0x0b]);
                    }
                    Times => {
                        self.expr(&args[1])?;
                        // Check the wrapped product by dividing it back. Handle
                        // zero and -1 separately to avoid Wasm division traps.
                        self.op(&[
                            0x21, 2, 0x22, 1, 0x20, 2, 0x7e, 0x21, 3, 0x20, 2, 0x50, 0x45, 4, 0x40,
                            0x20, 2, 0x42, 0x7f, 0x51, 4, 0x40, 0x20, 1,
                        ]);
                        self.whole(i64::MIN);
                        self.op(&[0x51]);
                        self.fail_if(3001);
                        self.op(&[5, 0x20, 3, 0x20, 2, 0x7f, 0x20, 1, 0x52]);
                        self.fail_if(3001);
                        self.op(&[11, 11, 0x20, 3]);
                    }
                    Plus | Minus => {
                        self.expr(&args[1])?;
                        // Overflow iff (lhs xor result) and (rhs xor result)
                        // have the sign bit set. For subtraction use lhs xor rhs.
                        self.op(&[
                            0x21,
                            2,
                            0x22,
                            1,
                            0x20,
                            2,
                            if *op == Plus { 0x7c } else { 0x7d },
                            0x21,
                            3,
                            0x20,
                            1,
                            0x20,
                            3,
                            0x85,
                            0x20,
                            2,
                            0x20,
                            if *op == Plus { 3 } else { 1 },
                            0x85,
                            0x83,
                            0x42,
                            0,
                            0x53,
                        ]);
                        self.fail_if(3001);
                        self.op(&[0x20, 3]);
                    }
                    _ => {
                        let cmp = match op {
                            Eq => 0x51,
                            Ne => 0x52,
                            Lt => 0x53,
                            Gt => 0x55,
                            Le => 0x57,
                            Ge => 0x59,
                            _ => return Err(unsupported(e.p)),
                        };
                        self.expr(&args[1])?;
                        self.op(&[cmp, 0xad]);
                    }
                }
            }
            _ => return Err(unsupported(e.p)),
        }
        Ok(())
    }
    fn literal(&mut self, s: &str) {
        let offset = POOL + self.data.len() as i64;
        self.data.extend(s.as_bytes());
        self.int(offset);
        self.int(s.len() as i64);
    }
    // Stack supplies source address and length. Locals 4,5,6 are i32.
    fn copy(&mut self) {
        self.op(&[0x21, 5, 0x21, 4, 0x20, 6, 0x20, 5, 0x6a]);
        self.int(LIMIT);
        self.op(&[0x4b]);
        self.fail_if(3008);
        self.op(&[
            0x20, 6, 0x20, 4, 0x20, 5, 0xfc, 10, 0, 0, 0x20, 6, 0x20, 5, 0x6a, 0x21, 6,
        ]);
    }
    fn digits(&mut self) {
        // Convert unsigned magnitude backwards so MIN needs no signed division.
        self.op(&[
            0x22, 1, 0x21, 2, 0x20, 1, 0x42, 0, 0x53, 4, 0x40, 0x42, 0, 0x20, 1, 0x7d, 0x21, 2, 11,
        ]);
        self.int(POOL);
        self.op(&[
            0x21, 4, 3, 0x40, 0x20, 4, 0x41, 1, 0x6b, 0x22, 4, 0x20, 2, 0x42, 10, 0x82, 0xa7, 0x41,
            48, 0x6a, 0x3a, 0, 0, 0x20, 2, 0x42, 10, 0x80, 0x22, 2, 0x50, 0x45, 0x0d, 0, 11, 0x20,
            1, 0x42, 0, 0x53, 4, 0x40, 0x20, 4, 0x41, 1, 0x6b, 0x22, 4, 0x41, 45, 0x3a, 0, 0, 11,
            0x20, 4,
        ]);
        self.int(POOL);
        self.op(&[0x20, 4, 0x6b]);
    }
    fn say(&mut self, e: &Expr) -> Res<()> {
        self.op(&[0x23, 0, 0x21, 6]);
        match &e.kind {
            Kind::Lit(v) => {
                self.tick();
                self.literal(&v.display());
            }
            Kind::Apply(Op::Concat, args) => {
                let Kind::Lit(Value::Text(prefix)) = &args[0].kind else {
                    return Err(unsupported(e.p));
                };
                if args[1].ty != Some(Ty::Whole) {
                    return Err(unsupported(e.p));
                }
                self.tick();
                self.tick();
                self.expr(&args[1])?;
                self.literal(prefix);
                self.copy();
                self.digits();
            }
            _ => {
                self.expr(e)?;
                if e.ty == Some(Ty::Boolean) {
                    self.op(&[0xa7, 4, 0x40]);
                    self.literal("true");
                    self.copy();
                    self.op(&[5]);
                    self.literal("false");
                    self.copy();
                    self.op(&[11]);
                    self.literal("");
                } else {
                    self.digits();
                }
            }
        }
        self.copy();
        self.literal("\n");
        self.copy();
        self.op(&[0x20, 6, 0x24, 0]);
        Ok(())
    }
    fn block(&mut self, body: &Block, loop_depth: usize) -> Res<()> {
        for (p, s) in body {
            self.tick();
            match s {
                Stmt::Set(n, Some(Ty::Whole | Ty::Boolean), e) => {
                    self.expr(e)?;
                    let index = if let Some(i) = self.vars.get(n) {
                        *i
                    } else {
                        let i = self.alloc();
                        self.vars.insert(n.clone(), i);
                        i
                    };
                    self.local(0x21, index);
                }
                Stmt::Say(e) => self.say(e)?,
                Stmt::If(arms) => {
                    // One outer block is the join point for every taken arm.
                    self.op(&[2, 0x40]);
                    for (cond, b) in arms {
                        if let Some(e) = cond {
                            self.expr(e)?;
                            self.op(&[0xa7, 4, 0x40]);
                            self.block(b, loop_depth + 2)?;
                            self.op(&[0x0c, 1, 11]);
                        } else {
                            self.block(b, loop_depth + 1)?;
                        }
                    }
                    self.op(&[11]);
                }
                Stmt::Loop(fixed, e, b) => {
                    let counter = self.alloc();
                    if *fixed {
                        self.expr(e)?;
                        self.local(0x22, counter);
                        self.op(&[0x42, 0, 0x53]);
                        self.fail_if(3005);
                    }
                    self.op(&[2, 0x40, 3, 0x40]);
                    if *fixed {
                        self.local(0x20, counter);
                        self.op(&[0x50, 0x0d, 1]);
                        self.local(0x20, counter);
                        self.op(&[0x42, 1, 0x7d]);
                        self.local(0x21, counter);
                    } else {
                        self.expr(e)?;
                        self.op(&[0x50, 0x0d, 1]);
                    }
                    self.tick();
                    self.block(b, 0)?;
                    self.op(&[0x0c, 0, 11, 11]);
                }
                Stmt::Break | Stmt::Continue => {
                    self.local(0x0c, loop_depth + usize::from(matches!(s, Stmt::Break)))
                }
                Stmt::Halt => self.op(&[0x41, 0, 0x0f]),
                _ => return Err(unsupported(*p)),
            }
            if self.count > 40000 || self.bytes.len() + self.data.len() > 32 << 20 {
                return Err(p.err(5002, "WebAssembly preview size limit exceeded"));
            }
        }
        Ok(())
    }
}

pub(super) fn compile(typed: check::Typed, budget: u64) -> Res<Vec<u8>> {
    let program = typed.into_program();
    if let Some(n) = program.order.first() {
        return Err(unsupported(program.defs[n].p));
    }
    let mut c = Code::default();
    c.whole(budget as i64);
    c.op(&[0x21, 0, 0x41, 0, 0x24, 0]);
    c.block(&program.body, 0)?;
    c.op(&[0x41, 0, 11]);
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    section(&mut out, 1, &[1, 0x60, 0, 1, 0x7f]);
    section(&mut out, 3, &[1, 0]);
    let pages = (POOL as usize + c.data.len()).div_ceil(65536);
    let mut mem = vec![1, 1];
    unsigned(&mut mem, pages);
    unsigned(&mut mem, pages);
    section(&mut out, 5, &mem);
    section(&mut out, 6, &[1, 0x7f, 1, 0x41, 0, 11]);
    section(
        &mut out,
        7,
        b"\x03\x03run\0\0\x06memory\x02\0\x06length\x03\0",
    );
    let mut body = vec![3, 4, 0x7e, 3, 0x7f];
    unsigned(&mut body, c.count);
    body.push(0x7e);
    body.extend(c.bytes);
    let mut code = vec![1];
    unsigned(&mut code, body.len());
    code.extend(body);
    section(&mut out, 10, &code);
    let mut data = vec![1, 0, 0x41];
    signed(&mut data, POOL);
    data.push(11);
    unsigned(&mut data, c.data.len());
    data.extend(c.data);
    section(&mut out, 11, &data);
    Ok(out)
}
