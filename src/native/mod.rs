// Direct x86-64 backend for a closed, checked subset. No external assembler,
// linker, interpreter or source file is required by the emitted program.
mod calls;
mod embedded;
mod image;
mod optimize;
use super::*;
pub use embedded::EmbeddedLimits;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Windows,
    Linux,
    Embedded,
    Freestanding,
}

#[derive(Clone, Copy, Debug)]
pub struct CompileOptions {
    pub budget: u64,
    pub optimize: bool,
    pub embedded: EmbeddedLimits,
}

struct Loop {
    head: usize,
    breaks: Vec<usize>,
}
struct Emitter {
    optimize: bool,
    live: usize,
    target: Target,
    code: Vec<u8>,
    imports: Vec<(usize, usize)>,
    traps: Vec<(usize, usize)>,
    vars: HashMap<String, i32>,
    loops: Vec<Loop>,
    slots: i32,
    calls: Vec<(usize, String)>,
    depth: i32,
    in_definition: bool,
}
fn unsupported(p: Pos, what: &str) -> Error {
    p.err(
        5001,
        format!("Native x64 preview does not support {what}. Use flow run for this program."),
    )
}
impl Emitter {
    fn emit(&mut self, b: &[u8]) {
        self.code.extend(b)
    }
    fn word(&mut self, n: i32) {
        self.emit(&n.to_le_bytes())
    }
    fn branch(&mut self, b: &[u8]) -> usize {
        self.emit(b);
        let patch = self.code.len();
        self.word(0);
        patch
    }
    fn fix(&mut self, at: usize, dest: usize) {
        self.code[at..at + 4].copy_from_slice(&((dest as i32) - (at as i32 + 4)).to_le_bytes())
    }
    fn here(&mut self, patch: usize) {
        self.fix(patch, self.code.len())
    }
    fn trap(&mut self, cc: u8, id: usize) {
        let at = self.branch(&[0x0f, cc]);
        self.traps.push((at, id))
    }
    fn tick(&mut self) {
        self.emit(&[0x49, 0x83, 0xec, 1]); // sub r12,1
        self.trap(0x82, 0);
        if self.in_definition {
            self.emit(&[0x41, 0x81, 0xff]); // cmp r15d, 256 - local depth
            self.word(256 - self.depth);
            self.trap(0x8d, 6);
        }
    }
    fn import(&mut self, index: usize) {
        let at = self.branch(&[0xff, 0x15]);
        self.imports.push((at, index));
    }
    pub(super) fn frame_bytes(&self) -> i32 {
        if self.target == Target::Embedded {
            embedded::EMBEDDED_FRAME_BYTES as i32
        } else {
            2048
        }
    }
    fn exit(&mut self, status: u8) {
        match self.target {
            Target::Windows => {
                self.emit(&[0xb9]);
                self.word(status.into());
                self.import(2)
            }
            Target::Linux => self.emit(&[0xbf, status, 0, 0, 0, 0xb8, 60, 0, 0, 0, 0x0f, 5]),
            Target::Embedded | Target::Freestanding => {
                // Bare-metal exit: load status in EDI/EAX, mask interrupts, and halt loop.
                // Zero OS syscalls or libc runtime assumptions.
                self.emit(&[
                    0xbf, status, 0, 0, 0, 0xb8, status, 0, 0, 0, 0xfa, 0xf4, 0xeb, 0xfd,
                ]);
            }
        }
    }
    // Address an inline literal with RIP-relative LEA, jumping over the bytes.
    fn literal(&mut self, bytes: &[u8]) {
        self.emit(&[0x48, 0x8d, 0x35, 5, 0, 0, 0, 0xe9]);
        self.word(bytes.len() as i32);
        self.emit(bytes)
    }
    // RSI points at the output bytes, EDX holds their length. All calls are
    // made with an aligned stack and reserved Windows shadow/argument space.
    fn write(&mut self, error: bool) {
        if !error {
            self.emit(&[0x49, 0x29, 0xd5]); // sub r13,rdx
            self.trap(0x82, 1)
        }
        match self.target {
            Target::Linux => {
                self.emit(&[
                    0xbf,
                    if error { 2 } else { 1 },
                    0,
                    0,
                    0,
                    0xb8,
                    1,
                    0,
                    0,
                    0,
                    0x0f,
                    5,
                ]);
                if !error {
                    self.emit(&[0x48, 0x39, 0xd0]);
                    self.trap(0x85, 4)
                }
            }
            Target::Windows => {
                self.emit(&[0x89, 0xd7, 0xb9]);
                self.word(if error { -12 } else { -11 });
                self.import(0);
                self.emit(&[
                    0x48, 0x89, 0xc1, 0x48, 0x89, 0xf2, 0x41, 0x89, 0xf8, 0x4c, 0x8d, 0x4c, 0x24,
                    40, 0x48, 0xc7, 0x44, 0x24, 32, 0, 0, 0, 0,
                ]);
                self.import(1);
                if !error {
                    self.emit(&[0x85, 0xc0]);
                    self.trap(0x84, 4);
                    self.emit(&[0x39, 0x7c, 0x24, 40]);
                    self.trap(0x85, 4);
                }
            }
            Target::Embedded | Target::Freestanding => {
                // Bare-metal serial MMIO/port boundary (COM1 0x3f8 stdout / COM2 0x2f8 stderr).
                // Zero OS syscalls.
                self.emit(&[0x89, 0xd1, 0x85, 0xc9]); // mov ecx, edx; test ecx, ecx
                let done = self.branch(&[0x0f, 0x84]); // jz done
                let port_hi: u8 = if error { 0x02 } else { 0x03 };
                self.emit(&[0x66, 0xba, 0xf8, port_hi]); // mov dx, 0x3f8 / 0x2f8
                let loop_head = self.code.len();
                self.emit(&[0xac, 0xee, 0xff, 0xc9]); // lodsb; out dx, al; dec ecx
                let again = self.branch(&[0x0f, 0x85]); // jnz loop_head
                self.fix(again, loop_head);
                self.here(done);
            }
        }
    }
    fn line(&mut self, s: &str, error: bool) {
        self.literal(format!("{s}\n").as_bytes());
        self.emit(&[0xba]);
        self.word((s.len() + 1) as i32);
        self.write(error)
    }
    fn integer(&mut self, prefix: &str) {
        // Build digits backwards at the top of the frame. Unsigned division
        // handles the magnitude of i64::MIN without signed overflow.
        self.emit(&[
            0x48, 0x8d, 0x75, 0xff, 0xc6, 0x06, 10, 0x49, 0x89, 0xc0, 0x48, 0x85, 0xc0, 0x79, 3,
            0x48, 0xf7, 0xd8, 0xb9, 10, 0, 0, 0,
        ]);
        let digits = self.code.len();
        self.emit(&[
            0x31, 0xd2, 0x48, 0xf7, 0xf1, 0x80, 0xc2, 48, 0x48, 0xff, 0xce, 0x88, 0x16, 0x48, 0x85,
            0xc0,
        ]);
        let again = self.branch(&[0x0f, 0x85]);
        self.fix(again, digits);
        self.emit(&[0x4d, 0x85, 0xc0, 0x79, 6, 0x48, 0xff, 0xce, 0xc6, 0x06, 45]);
        if !prefix.is_empty() {
            let n = prefix.len() as i32;
            self.emit(&[0x48, 0x89, 0xf7, 0x48, 0x81, 0xef]);
            self.word(n);
            self.literal(prefix.as_bytes());
            self.emit(&[0xb9]);
            self.word(n);
            self.emit(&[0xfc, 0xf3, 0xa4, 0x48, 0x8d, 0xb7]);
            self.word(-n)
        }
        self.emit(&[0x48, 0x89, 0xea, 0x48, 0x29, 0xf2]);
        self.write(false)
    }
    fn slot(&mut self, p: Pos) -> Res<i32> {
        self.slots += 1;
        if self.target == Target::Embedded {
            if self.slots > 48 {
                return Err(unsupported(p, "more than 48 embedded frame slots"));
            }
            return Ok(-64 - 8 * self.slots);
        }
        if self.slots > 192 {
            return Err(unsupported(p, "more than 192 frame slots"));
        }
        Ok(-320 - 8 * self.slots)
    }
    fn expr(&mut self, e: &Expr) -> Res<()> {
        if self.optimize && !self.in_definition && matches!(e.kind, Kind::Apply(..)) {
            if let Some((value, cost)) = optimize::fold(e) {
                self.emit(&[0x49, 0x81, 0xec]);
                self.word(cost as i32);
                self.trap(0x82, 0);
                self.emit(&[0x48, 0xb8]);
                self.emit(&value.to_le_bytes());
                return Ok(());
            }
        }
        self.tick();
        self.depth += 1;
        let result = self.expr_body(e);
        self.depth -= 1;
        result
    }
    fn expr_body(&mut self, e: &Expr) -> Res<()> {
        if !matches!(e.ty, Some(Ty::Whole | Ty::Boolean)) {
            return Err(unsupported(e.p, "this expression type"));
        }
        match &e.kind {
            Kind::Lit(Value::Whole(n)) => {
                self.emit(&[0x48, 0xb8]);
                self.emit(&n.to_le_bytes())
            }
            Kind::Lit(Value::Boolean(b)) => self.emit(&[0xb8, *b as u8, 0, 0, 0]),
            Kind::Call(n, args) => self.call(n, args)?,
            Kind::Read(n) => {
                self.emit(&[0x48, 0x8b, 0x85]);
                self.word(self.vars[n])
            }
            Kind::Apply(op, args) => {
                use Op::*;
                self.expr(&args[0])?;
                match op {
                    Not => self.emit(&[0x83, 0xf0, 1]),
                    And | Or => {
                        self.emit(&[0x85, 0xc0]);
                        let skip = self.branch(&[0x0f, if *op == And { 0x84 } else { 0x85 }]);
                        self.expr(&args[1])?;
                        self.here(skip);
                    }
                    _ => {
                        self.save_left();
                        self.expr(&args[1])?;
                        self.restore_left();
                        match op {
                            Plus => self.emit(&[0x48, 0x01, 0xc8]),
                            Minus => self.emit(&[0x48, 0x29, 0xc8]),
                            Times => self.emit(&[0x48, 0x0f, 0xaf, 0xc1]),
                            _ => {
                                let cc = match op {
                                    Eq => 0x94,
                                    Ne => 0x95,
                                    Gt => 0x9f,
                                    Ge => 0x9d,
                                    Lt => 0x9c,
                                    Le => 0x9e,
                                    _ => return Err(unsupported(e.p, "this operator")),
                                };
                                self.emit(&[0x48, 0x39, 0xc8, 0x0f, cc, 0xc0, 0x0f, 0xb6, 0xc0]);
                                return Ok(());
                            }
                        }
                        self.trap(0x80, 2)
                    }
                }
            }
            _ => return Err(unsupported(e.p, "this expression")),
        }
        Ok(())
    }
    fn say(&mut self, e: &Expr) -> Res<()> {
        match &e.kind {
            Kind::Lit(v) => {
                self.tick();
                self.line(&v.display(), false)
            }
            Kind::Apply(Op::Concat, xs) => {
                let Kind::Lit(Value::Text(prefix)) = &xs[0].kind else {
                    return Err(unsupported(e.p, "dynamic text prefixes"));
                };
                if prefix.len() > 256 || xs[1].ty != Some(Ty::Whole) {
                    return Err(unsupported(e.p, "this concatenation"));
                }
                self.tick();
                self.depth += 1;
                self.tick();
                self.expr(&xs[1])?;
                self.depth -= 1;
                self.integer(prefix)
            }
            _ => {
                self.expr(e)?;
                if e.ty == Some(Ty::Boolean) {
                    self.emit(&[0x85, 0xc0]);
                    let no = self.branch(&[0x0f, 0x84]);
                    self.line("true", false);
                    let done = self.branch(&[0xe9]);
                    self.here(no);
                    self.line("false", false);
                    self.here(done)
                } else {
                    self.integer("")
                }
            }
        }
        Ok(())
    }
    fn block(&mut self, body: &Block) -> Res<()> {
        self.depth += 1;
        for (p, stmt) in body {
            self.tick();
            match stmt {
                Stmt::Say(e) => self.say(e)?,
                Stmt::Set(n, Some(Ty::Whole | Ty::Boolean), e) => {
                    self.expr(e)?;
                    let slot = if let Some(s) = self.vars.get(n) {
                        *s
                    } else {
                        let s = self.slot(*p)?;
                        self.vars.insert(n.clone(), s);
                        s
                    };
                    self.emit(&[0x48, 0x89, 0x85]);
                    self.word(slot)
                }
                Stmt::Run(n, args) => self.call(n, args)?,
                Stmt::Return(value) => {
                    if let Some(e) = value {
                        self.expr(e)?;
                    }
                    self.emit(&[0xc9, 0xc3]);
                }
                Stmt::Halt => self.exit(0),
                Stmt::If(arms) => {
                    let mut ends = vec![];
                    for (cond, b) in arms {
                        if let Some(e) = cond {
                            self.expr(e)?;
                            self.emit(&[0x85, 0xc0]);
                            let next = self.branch(&[0x0f, 0x84]);
                            self.block(b)?;
                            ends.push(self.branch(&[0xe9]));
                            self.here(next)
                        } else {
                            self.block(b)?
                        }
                    }
                    for end in ends {
                        self.here(end)
                    }
                }
                Stmt::Loop(fixed, e, b) => {
                    let head;
                    if *fixed {
                        self.expr(e)?;
                        self.emit(&[0x48, 0x85, 0xc0]);
                        self.trap(0x88, 3);
                        let counter = self.slot(*p)?;
                        self.emit(&[0x48, 0x89, 0x85]);
                        self.word(counter);
                        head = self.code.len();
                        self.emit(&[0x48, 0xff, 0x8d]);
                        self.word(counter); // dec [rbp + counter]
                    } else {
                        head = self.code.len();
                        self.expr(e)?;
                        self.emit(&[0x85, 0xc0])
                    }
                    let done = self.branch(&[0x0f, if *fixed { 0x88 } else { 0x84 }]);
                    self.loops.push(Loop {
                        head,
                        breaks: vec![done],
                    });
                    self.tick();
                    self.block(b)?;
                    let back = self.branch(&[0xe9]);
                    self.fix(back, head);
                    for end in self.loops.pop().unwrap().breaks {
                        self.here(end)
                    }
                }
                Stmt::Break => {
                    let end = self.branch(&[0xe9]);
                    self.loops.last_mut().unwrap().breaks.push(end)
                }
                Stmt::Continue => {
                    let back = self.branch(&[0xe9]);
                    self.fix(back, self.loops.last().unwrap().head)
                }
                _ => return Err(unsupported(*p, "this statement or destination type")),
            }
            if self.code.len() > 32 * 1024 * 1024 {
                return Err(unsupported(*p, "images larger than 32 MiB"));
            }
        }
        self.depth -= 1;
        Ok(())
    }
}

pub fn compile_with_options(
    program: check::Typed,
    target: Target,
    options: CompileOptions,
) -> Res<Vec<u8>> {
    let program = program.into_program();
    let embedded_report = if target == Target::Embedded {
        Some(embedded::validate(&program, options.embedded)?)
    } else {
        None
    };
    let mut m = Emitter {
        optimize: options.optimize,
        live: 0,
        target,
        code: vec![],
        imports: vec![],
        traps: vec![],
        vars: HashMap::new(),
        loops: vec![],
        slots: 0,
        calls: vec![],
        depth: 0,
        in_definition: false,
    };
    let frame = m.frame_bytes();
    // Align and reserve frame bytes for slots, digits and call area.
    m.emit(&[0x48, 0x83, 0xe4, 0xf0, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec]);
    m.word(frame);
    m.emit(&[0x49, 0xbc]);
    m.emit(&options.budget.to_le_bytes());
    m.emit(&[0x41, 0xbd]);
    m.word(4 * 1024 * 1024);
    if !program.order.is_empty() {
        m.emit(&[0x45, 0x31, 0xf6, 0x45, 0x31, 0xff]); // clear r14d and r15d
    }
    m.block(&program.body)?;
    m.exit(0);
    m.definitions(&program)?;
    let mut handlers = vec![];
    for msg in [
        "F3008 — Step budget exhausted",
        "F3008 — Output exceeds 4 MiB",
        "F3001 — Numeric overflow",
        "F3005 — Negative repeat count",
        "F3008 — Output unavailable",
        "F3008 — Call limit of 64 reached",
        "F3008 — Evaluation stack limit reached",
    ] {
        handlers.push(m.code.len());
        // Discard expression spills before calling the output/exit routines.
        m.emit(&[0x48, 0x8d, 0xa5]);
        m.word(-frame);
        m.emit(&[0x48, 0x83, 0xe4, 0xf0]);
        m.line(&format!("Flow error {msg}"), true);
        m.exit(1);
    }
    for (at, id) in std::mem::take(&mut m.traps) {
        m.fix(at, handlers[id])
    }
    match target {
        Target::Windows => Ok(image::windows(m.code, &m.imports)),
        Target::Linux => Ok(image::linux(m.code)),
        Target::Freestanding => Ok(image::freestanding(m.code)),
        Target::Embedded => {
            let report = embedded_report.unwrap();
            let image = image::embedded(
                m.code,
                report.worst_case_stack,
                report.max_call_depth,
                options.embedded.static_limit,
                options.budget,
            );
            let total_static = image.len() + report.worst_case_stack;
            if total_static > options.embedded.static_limit {
                return Err(embedded::static_limit_err(
                    total_static,
                    options.embedded.static_limit,
                ));
            }
            Ok(image)
        }
    }
}
