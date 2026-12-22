use super::*;

// Only total, effect-free expressions can be replaced. Returning None on
// overflow keeps runtime errors at the point where execution would reach them.
pub(super) fn fold(e: &Expr) -> Option<(i64, u32)> {
    match &e.kind {
        Kind::Lit(Value::Whole(n)) => Some((*n, 1)),
        Kind::Apply(op @ (Op::Plus | Op::Minus | Op::Times), args) if e.ty == Some(Ty::Whole) => {
            let (left, a) = fold(&args[0])?;
            let (right, b) = fold(&args[1])?;
            let value = match op {
                Op::Plus => left.checked_add(right)?,
                Op::Minus => left.checked_sub(right)?,
                Op::Times => left.checked_mul(right)?,
                _ => unreachable!(),
            };
            Some((value, a + b + 1))
        }
        _ => None,
    }
}

// No calls are emitted inside supported scalar expressions. R9–R11 are
// available until a complete expression has produced its result in RAX.
impl Emitter {
    pub(super) fn save_left(&mut self) {
        if self.optimize && self.live < 3 {
            self.emit(&[0x49, 0x89, 0xc1 + self.live as u8]);
        } else {
            self.emit(&[0x50]);
        }
        self.live += 1;
    }
    pub(super) fn restore_left(&mut self) {
        self.emit(&[0x48, 0x89, 0xc1]); // right -> rcx
        self.live -= 1;
        if self.optimize && self.live < 3 {
            self.emit(&[0x4c, 0x89, 0xc8 + (self.live as u8) * 8]);
        } else {
            self.emit(&[0x58])
        }
    }
}
