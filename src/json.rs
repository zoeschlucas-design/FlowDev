//! Zero-dependency RFC 8259 JSON parser, canonical serializer, and Flow Value bridge.

use crate::value::{MapKey, Ty, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    pub message: String,
    pub position: usize,
}

impl JsonError {
    fn new(position: usize, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            position,
        }
    }
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON error at byte {}: {}", self.position, self.message)
    }
}

impl std::error::Error for JsonError {}

/// Parses an RFC 8259 JSON document into a deterministic JsonValue.
pub fn parse_json(input: &str) -> Result<JsonValue, JsonError> {
    let mut parser = Parser::new(input);
    parser.skip_ws();
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos < parser.bytes.len() {
        return Err(JsonError::new(
            parser.pos,
            "Unexpected trailing characters after JSON value",
        ));
    }
    Ok(value)
}

/// Serializes a JsonValue to compact, canonical RFC 8259 JSON (sorted object keys).
pub fn format_json(value: &JsonValue) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

/// Looks up a value inside a JsonValue using a dot/bracket path such as
/// "user.name", "items.0.title", or "items[0].title".
/// An empty path returns the root value.
pub fn json_get<'a>(root: &'a JsonValue, path: &str) -> Option<&'a JsonValue> {
    if path.is_empty() {
        return Some(root);
    }
    let mut current = root;
    for segment in split_path(path) {
        match current {
            JsonValue::Object(map) => {
                current = map.get(segment)?;
            }
            JsonValue::Array(items) => {
                let idx: usize = segment.parse().ok()?;
                current = items.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(current)
}

/// Parses json_text and extracts the value at path as a string.
/// String values are returned unquoted; other values are returned as canonical JSON.
pub fn json_get_str(json_text: &str, path: &str) -> Result<String, JsonError> {
    let doc = parse_json(json_text)?;
    let target = json_get(&doc, path)
        .ok_or_else(|| JsonError::new(0, format!("JSON path '{path}' not found")))?;
    Ok(match target {
        JsonValue::String(s) => s.clone(),
        other => format_json(other),
    })
}

/// Converts a Flow runtime Value into a JsonValue.
pub fn value_to_json(value: &Value) -> Result<JsonValue, String> {
    Ok(match value {
        Value::Nothing => JsonValue::Null,
        Value::Boolean(b) => JsonValue::Bool(*b),
        Value::Whole(n) => JsonValue::Number(*n as f64),
        Value::Decimal(d) => JsonValue::Number(*d as f64 / 1_000_000.0),
        Value::Text(s) => JsonValue::String(s.to_string()),
        Value::List(_, items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                out.push(value_to_json(item)?);
            }
            JsonValue::Array(out)
        }
        Value::Map(_, entries) => {
            let mut map = BTreeMap::new();
            for (k, v) in entries.iter() {
                map.insert(k.display(), value_to_json(v)?);
            }
            JsonValue::Object(map)
        }
        Value::Record(_, fields) => {
            let mut map = BTreeMap::new();
            for (k, v) in fields.iter() {
                map.insert(k.clone(), value_to_json(v)?);
            }
            JsonValue::Object(map)
        }
        Value::Enum(_, variant) => JsonValue::String(variant.clone()),
        Value::Error { code, message } => {
            let mut map = BTreeMap::new();
            map.insert("code".to_string(), JsonValue::String(code.to_string()));
            map.insert(
                "message".to_string(),
                JsonValue::String(message.to_string()),
            );
            JsonValue::Object(map)
        }
    })
}

/// Converts a JsonValue into a Flow runtime Value.
/// Homogeneous arrays/objects preserve their element/value Flow type; heterogeneous
/// collections serialize elements to canonical JSON text to uphold Flow's typed container invariants.
pub fn json_to_value(json: &JsonValue) -> Value {
    match json {
        JsonValue::Null => Value::Nothing,
        JsonValue::Bool(b) => Value::Boolean(*b),
        JsonValue::Number(n) => {
            if n.is_finite()
                && n.fract() == 0.0
                && *n >= (i64::MIN as f64)
                && *n <= (i64::MAX as f64)
            {
                Value::Whole(*n as i64)
            } else {
                let scaled = (n * 1_000_000.0).round();
                let clamped = scaled.clamp(i64::MIN as f64, i64::MAX as f64) as i64;
                Value::Decimal(clamped)
            }
        }
        JsonValue::String(s) => Value::Text(Arc::from(s.as_str())),
        JsonValue::Array(items) => {
            if items.is_empty() {
                return Value::List(Ty::Text.list(), Arc::new(Vec::new()));
            }
            let converted: Vec<Value> = items.iter().map(json_to_value).collect();
            let first_ty = converted[0].ty();
            if converted.iter().all(|v| v.ty() == first_ty) {
                Value::List(first_ty.list(), Arc::new(converted))
            } else {
                let fallback: Vec<Value> = items
                    .iter()
                    .map(|item| Value::Text(Arc::from(format_json(item))))
                    .collect();
                Value::List(Ty::Text.list(), Arc::new(fallback))
            }
        }
        JsonValue::Object(map) => {
            if map.is_empty() {
                return Value::Map(Ty::map(Ty::Text, Ty::Text), Arc::new(BTreeMap::new()));
            }
            let converted: Vec<(String, Value)> = map
                .iter()
                .map(|(k, v)| (k.clone(), json_to_value(v)))
                .collect();
            let first_ty = converted[0].1.ty();
            if converted.iter().all(|(_, v)| v.ty() == first_ty) {
                let mut out = BTreeMap::new();
                for (k, v) in converted {
                    out.insert(MapKey::Text(Arc::from(k.as_str())), v);
                }
                Value::Map(Ty::map(Ty::Text, first_ty), Arc::new(out))
            } else {
                let mut out = BTreeMap::new();
                for (k, v) in map {
                    out.insert(
                        MapKey::Text(Arc::from(k.as_str())),
                        Value::Text(Arc::from(format_json(v))),
                    );
                }
                Value::Map(Ty::map(Ty::Text, Ty::Text), Arc::new(out))
            }
        }
    }
}

fn split_path(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for dot_part in path.split('.') {
        if dot_part.is_empty() {
            continue;
        }
        let mut rest = dot_part;
        while let Some(open) = rest.find('[') {
            let prefix = &rest[..open];
            if !prefix.is_empty() {
                parts.push(prefix);
            }
            let after_open = &rest[open + 1..];
            if let Some(close) = after_open.find(']') {
                parts.push(&after_open[..close]);
                rest = &after_open[close + 1..];
            } else {
                parts.push(rest);
                rest = "";
                break;
            }
        }
        if !rest.is_empty() {
            parts.push(rest);
        }
    }
    parts
}

fn write_json(value: &JsonValue, out: &mut String) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(n) => {
            if !n.is_finite() {
                out.push_str("null");
            } else if *n == 0.0 {
                out.push('0');
            } else if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                out.push_str(&(*n as i64).to_string());
            } else {
                out.push_str(&n.to_string());
            }
        }
        JsonValue::String(s) => write_json_string(s, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_string(k, out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        if depth > MAX_DEPTH {
            return Err(JsonError::new(
                self.pos,
                "JSON nesting depth exceeds limit of 128",
            ));
        }
        self.skip_ws();
        let b = self
            .peek()
            .ok_or_else(|| JsonError::new(self.pos, "Unexpected end of JSON input"))?;
        match b {
            b'n' => self.parse_null(),
            b't' => self.parse_true(),
            b'f' => self.parse_false(),
            b'"' => self.parse_string().map(JsonValue::String),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(JsonError::new(
                self.pos,
                format!("Unexpected byte 0x{b:02x} while parsing JSON value"),
            )),
        }
    }

    fn expect_bytes(&mut self, expected: &[u8]) -> Result<(), JsonError> {
        if self.bytes.get(self.pos..self.pos + expected.len()) == Some(expected) {
            self.pos += expected.len();
            Ok(())
        } else {
            Err(JsonError::new(
                self.pos,
                format!("Expected '{}'", String::from_utf8_lossy(expected)),
            ))
        }
    }

    fn parse_null(&mut self) -> Result<JsonValue, JsonError> {
        self.expect_bytes(b"null")?;
        Ok(JsonValue::Null)
    }

    fn parse_true(&mut self) -> Result<JsonValue, JsonError> {
        self.expect_bytes(b"true")?;
        Ok(JsonValue::Bool(true))
    }

    fn parse_false(&mut self) -> Result<JsonValue, JsonError> {
        self.expect_bytes(b"false")?;
        Ok(JsonValue::Bool(false))
    }

    fn parse_number(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(JsonError::new(
                        self.pos,
                        "Leading zeros are not allowed in JSON numbers",
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                return Err(JsonError::new(self.pos, "Invalid JSON number"));
            }
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::new(
                    self.pos,
                    "Expected digit after decimal point in JSON number",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::new(
                    self.pos,
                    "Expected digit in JSON number exponent",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = &self.src[start..self.pos];
        let val: f64 = slice
            .parse()
            .map_err(|_| JsonError::new(start, format!("Invalid number '{slice}'")))?;
        if !val.is_finite() {
            return Err(JsonError::new(
                start,
                format!("Number '{slice}' out of range"),
            ));
        }
        Ok(JsonValue::Number(val))
    }

    fn parse_hex4(&mut self) -> Result<u16, JsonError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(JsonError::new(
                self.pos,
                "Truncated \\uXXXX escape in JSON string",
            ));
        }
        let hex = &self.src[self.pos..self.pos + 4];
        let code = u16::from_str_radix(hex, 16)
            .map_err(|_| JsonError::new(self.pos, format!("Invalid hex escape '\\u{hex}'")))?;
        self.pos += 4;
        Ok(code)
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        if self.peek() != Some(b'"') {
            return Err(JsonError::new(
                self.pos,
                "Expected '\"' to start JSON string",
            ));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b < 0x20 {
                return Err(JsonError::new(
                    self.pos,
                    "Unescaped control character in JSON string",
                ));
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self.peek().ok_or_else(|| {
                    JsonError::new(self.pos, "Unterminated escape sequence in JSON string")
                })?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let unit = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&unit) {
                            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                return Err(JsonError::new(
                                    self.pos,
                                    "Unpaired UTF-16 high surrogate in JSON string",
                                ));
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(JsonError::new(
                                    self.pos,
                                    "Invalid UTF-16 low surrogate in JSON string",
                                ));
                            }
                            let combined =
                                0x10000 + (((unit as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                            let ch = char::from_u32(combined).ok_or_else(|| {
                                JsonError::new(self.pos, "Invalid Unicode scalar value")
                            })?;
                            out.push(ch);
                        } else if (0xDC00..=0xDFFF).contains(&unit) {
                            return Err(JsonError::new(
                                self.pos,
                                "Unpaired UTF-16 low surrogate in JSON string",
                            ));
                        } else {
                            let ch = char::from_u32(unit as u32).ok_or_else(|| {
                                JsonError::new(self.pos, "Invalid Unicode escape")
                            })?;
                            out.push(ch);
                        }
                    }
                    _ => {
                        return Err(JsonError::new(
                            self.pos - 1,
                            format!("Invalid escape character '\\{}'", esc as char),
                        ));
                    }
                }
            } else {
                let ch = self.src[self.pos..]
                    .chars()
                    .next()
                    .ok_or_else(|| JsonError::new(self.pos, "Invalid UTF-8 in JSON string"))?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(JsonError::new(self.pos, "Unterminated JSON string"))
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let val = self.parse_value(depth)?;
            items.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => {
                    return Err(JsonError::new(
                        self.pos,
                        "Expected ',' or ']' in JSON array",
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(JsonError::new(
                    self.pos,
                    "Expected string key in JSON object",
                ));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(JsonError::new(
                    self.pos,
                    "Expected ':' after key in JSON object",
                ));
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => {
                    return Err(JsonError::new(
                        self.pos,
                        "Expected ',' or '}' in JSON object",
                    ));
                }
            }
        }
    }
}
