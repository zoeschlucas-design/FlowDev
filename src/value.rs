use super::*;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Ty {
    Whole,
    Decimal,
    Text,
    Boolean,
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Record(String),
    Enum(String),
    Error,
    Nothing,
}

impl Ty {
    pub fn list(self) -> Self {
        Self::List(Box::new(self))
    }
    pub fn map(key: Self, val: Self) -> Self {
        Self::Map(Box::new(key), Box::new(val))
    }
    pub fn element(&self, p: Pos) -> Res<Self> {
        if let Self::List(t) = self {
            Ok((**t).clone())
        } else {
            Err(p.err(2001, "Expected a list"))
        }
    }
    pub fn map_parts(&self, p: Pos) -> Res<(Self, Self)> {
        if let Self::Map(k, v) = self {
            Ok(((**k).clone(), (**v).clone()))
        } else {
            Err(p.err(2001, "Expected a map"))
        }
    }
    pub fn check_map_key(&self, p: Pos) -> Res<()> {
        match self {
            Self::Whole | Self::Decimal | Self::Text | Self::Boolean | Self::Enum(_) => Ok(()),
            _ => Err(p.err(
                2001,
                "Map keys must be whole number, decimal, text, boolean or choice",
            )),
        }
    }
    pub fn scalar(&self, p: Pos) -> Res<Self> {
        if matches!(self, Self::List(_)) {
            Err(p.err(2001, "Select an item or length first"))
        } else {
            Ok(self.clone())
        }
    }
    pub fn askable(&self, p: Pos) -> Res<()> {
        match self {
            Self::Whole | Self::Decimal | Self::Text | Self::Boolean => Ok(()),
            Self::Nothing => Err(p.err(2001, "Cannot read Nothing")),
            Self::List(_) => Err(p.err(2001, "Select an item or length first")),
            _ => Err(p.err(2001, format!("Cannot read {self:?} from input"))),
        }
    }
    pub fn numeric(&self) -> bool {
        matches!(self, Self::Whole | Self::Decimal)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum MapKey {
    Whole(i64),
    Decimal(i64),
    Text(Arc<str>),
    Boolean(bool),
    Enum(String, String),
}

impl MapKey {
    pub fn display(&self) -> String {
        match self {
            Self::Whole(x) => x.to_string(),
            Self::Decimal(x) => format_decimal(*x),
            Self::Text(x) => x.to_string(),
            Self::Boolean(x) => x.to_string(),
            Self::Enum(_, variant) => variant.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Whole(i64),
    Decimal(i64),
    Text(Arc<str>),
    List(Ty, Arc<Vec<Value>>),
    Map(Ty, Arc<BTreeMap<MapKey, Value>>),
    Record(String, Arc<Vec<(String, Value)>>),
    Enum(String, String),
    Error { code: Arc<str>, message: Arc<str> },
    Boolean(bool),
    Nothing,
}

use Value::*;
const SCALE: i128 = 1_000_000;

fn format_decimal(x: i64) -> String {
    let n = x.unsigned_abs();
    format!(
        "{}{}.{:06}",
        if x < 0 { "-" } else { "" },
        n / 1000000,
        n % 1000000
    )
    .trim_end_matches('0')
    .trim_end_matches('.')
    .into()
}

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
            List(t, _) => t.clone(),
            Map(t, _) => t.clone(),
            Record(name, _) => Ty::Record(name.clone()),
            Enum(name, _) => Ty::Enum(name.clone()),
            Value::Error { .. } => Ty::Error,
            Whole(_) => Ty::Whole,
            Decimal(_) => Ty::Decimal,
            Text(_) => Ty::Text,
            Boolean(_) => Ty::Boolean,
            Nothing => Ty::Nothing,
        }
    }
    pub fn into_map_key(self, p: Pos) -> Res<MapKey> {
        match self {
            Whole(x) => Ok(MapKey::Whole(x)),
            Decimal(x) => Ok(MapKey::Decimal(x)),
            Text(s) => Ok(MapKey::Text(s)),
            Boolean(b) => Ok(MapKey::Boolean(b)),
            Enum(e, v) => Ok(MapKey::Enum(e, v)),
            _ => Err(p.err(2001, "Unsupported map key value")),
        }
    }
    pub fn display(&self) -> String {
        match self {
            List(_, items) => {
                let inner: Vec<_> = items.iter().map(Value::display).collect();
                format!("[{}]", inner.join(", "))
            }
            Map(_, entries) => {
                let inner: Vec<_> = entries
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.display(), v.display()))
                    .collect();
                format!("{{{}}}", inner.join(", "))
            }
            Record(name, fields) => {
                let inner: Vec<_> = fields
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.display()))
                    .collect();
                format!("{name}({})", inner.join(", "))
            }
            Enum(_, variant) => variant.clone(),
            Value::Error { code, message } => format!("{code}: {message}"),
            Whole(x) => x.to_string(),
            Boolean(x) => x.to_string(),
            Nothing => "nothing".into(),
            Text(x) => x.to_string(),
            Decimal(x) => format_decimal(*x),
        }
    }
    pub fn widen(self, t: &Ty, p: Pos) -> Res<Self> {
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
