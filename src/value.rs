use super::*;
use std::sync::Arc;
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Ty {
    Whole,
    Decimal,
    Text,
    Boolean,
    List(&'static Ty),
    Nothing,
}
impl Ty {
    pub fn list(self, p: Pos) -> Res<Self> {
        Ok(Ty::List(match self {
            Self::Whole => &Self::Whole,
            Self::Decimal => &Self::Decimal,
            Self::Text => &Self::Text,
            Self::Boolean => &Self::Boolean,
            Self::Nothing => &Self::Nothing,
            Self::List(_) => return Err(p.err(2001, "Nested lists are not supported")),
        }))
    }
    pub fn element(self, p: Pos) -> Res<Self> {
        if let Self::List(t) = self {
            Ok(*t)
        } else {
            Err(p.err(2001, "Expected a list"))
        }
    }
    pub fn scalar(self, p: Pos) -> Res<Self> {
        if matches!(self, Self::List(_)) {
            Err(p.err(2001, "Select an item or length first"))
        } else {
            Ok(self)
        }
    }

    pub fn numeric(self) -> bool {
        matches!(self, Self::Whole | Self::Decimal)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Whole(i64),
    Decimal(i64),
    Text(Arc<str>),
    List(Ty, Arc<Vec<Value>>),
    Boolean(bool),
    Nothing,
}
use Value::*;
const SCALE: i128 = 1_000_000;
fn narrow(v: i128, p: Pos) -> Res<i64> {
    v.try_into()
        .map_err(|_| p.err(3001, "Number outside the supported range"))
}
pub fn number(s: &str, p: Pos) -> Res<Value> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (a, b) = digits.split_once('.').unwrap_or((digits, ""));
    if a.is_empty()
        || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())
        || s.ends_with('.')
        || b.len() > 6
    {
        return Err(p.err(1001, "Expected digits with at most six decimal places"));
    }
    let parse = |s: &str| {
        s.parse::<i64>()
            .map_err(|_| p.err(3001, "Numeric literal out of range"))
    };
    if b.is_empty() {
        Ok(Whole(parse(s)?))
    } else {
        Ok(Decimal(parse(&format!(
            "{}{b:0<6}",
            s.split('.').next().unwrap()
        ))?))
    }
}
impl Value {
    pub fn ty(&self) -> Ty {
        match self {
            List(t, _) => *t,
            Whole(_) => Ty::Whole,
            Decimal(_) => Ty::Decimal,
            Text(_) => Ty::Text,
            Boolean(_) => Ty::Boolean,
            Nothing => Ty::Nothing,
        }
    }
    pub fn display(&self) -> String {
        match self {
            List(..) => unreachable!("checked scalar display"),
            Whole(x) => x.to_string(),
            Boolean(x) => x.to_string(),
            Nothing => "nothing".into(),
            Text(x) => x.to_string(),
            Decimal(x) => {
                let n = x.unsigned_abs();
                format!(
                    "{}{}.{:06}",
                    if *x < 0 { "-" } else { "" },
                    n / 1000000,
                    n % 1000000
                )
                .trim_end_matches('0')
                .trim_end_matches('.')
                .into()
            }
        }
    }
    pub fn widen(self, t: Ty, p: Pos) -> Res<Self> {
        match (self, t) {
            (Whole(x), Ty::Decimal) => Ok(Decimal(narrow(i128::from(x) * SCALE, p)?)),
            (v, _) => Ok(v),
        }
    }
    fn parts(&self) -> (i128, i128) {
        match self {
            Whole(n) => (*n as i128, 1),
            Decimal(n) => (*n as i128, SCALE),
            _ => unreachable!(),
        }
    }
    pub fn apply(self, op: Op, r: Value, p: Pos) -> Res<Self> {
        use Op::*;
        if op == Concat {
            let s = self.display() + &r.display();
            if s.len() > 1048576 {
                return Err(p.err(3008, "Text exceeds 1 MiB"));
            }
            return Ok(Text(s.into()));
        }
        if !self.ty().numeric() {
            return Ok(Boolean((self == r) == (op == Eq)));
        }
        let (a, x) = self.parts();
        let (b, y) = r.parts();
        let scale = x.max(y);
        let l = a * (scale / x);
        let h = b * (scale / y);
        let v = match op {
            Eq => return Ok(Boolean(l == h)),
            Ne => return Ok(Boolean(l != h)),
            Lt => return Ok(Boolean(l < h)),
            Le => return Ok(Boolean(l <= h)),
            Gt => return Ok(Boolean(l > h)),
            Ge => return Ok(Boolean(l >= h)),
            Plus => l + h,
            Minus => l - h,
            // Raw coefficients fit in i64. Their product fits in i128 before rescaling.
            Times => exact(a * b, x.min(y), p)?,
            Divide => return Ok(Decimal(narrow(exact(l * SCALE, h, p)?, p)?)),
            _ => unreachable!(),
        };
        Ok(if scale == 1 {
            Whole(narrow(v, p)?)
        } else {
            Decimal(narrow(v, p)?)
        })
    }
}
fn exact(n: i128, d: i128, p: Pos) -> Res<i128> {
    if d == 0 {
        return Err(p.err(3002, "Division by zero"));
    }
    if n % d != 0 {
        return Err(p.err(3004, "Result needs more than six decimal places"));
    }
    Ok(n / d)
}
