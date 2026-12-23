// Explicit, capability-gated C-ABI Foreign Function Interface.
// Foreign calls are rejected by default unless the host grants the target
// library explicitly via --allow-ffi NAME=PATH. All scalar and buffer
// signatures are validated before crossing the C-ABI boundary.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};
use std::io::Write;
use std::path::Path;

pub const MAX_BUFFER_BYTES: usize = 1024 * 1024; // 1 MiB
pub const MAX_FFI_PARAMS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbiType {
    Whole,
    Boolean,
    Buffer,
}

impl AbiType {
    fn parse(s: &str) -> Result<Self, String> {
        match s.trim() {
            "whole" => Ok(Self::Whole),
            "boolean" => Ok(Self::Boolean),
            "buffer" => Ok(Self::Buffer),
            other => Err(format!(
                "Flow error F6002 — FFI ABI mismatch: unsupported C-ABI type '{other}'"
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Boolean => "boolean",
            Self::Buffer => "buffer",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExternSig {
    pub symbol: String,
    pub library: String,
    pub params: Vec<AbiType>,
    pub ret: AbiType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FfiValue {
    Whole(i64),
    Boolean(bool),
    Buffer(Vec<u8>),
}

impl FfiValue {
    pub fn abi_type(&self) -> AbiType {
        match self {
            Self::Whole(_) => AbiType::Whole,
            Self::Boolean(_) => AbiType::Boolean,
            Self::Buffer(_) => AbiType::Buffer,
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Whole(n) => n.to_string(),
            Self::Boolean(b) => b.to_string(),
            Self::Buffer(bytes) => to_hex(bytes),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct FfiGrants {
    libraries: HashMap<String, String>,
}

impl FfiGrants {
    pub fn grant(
        &mut self,
        alias: impl Into<String>,
        path: impl Into<String>,
    ) -> Result<(), String> {
        let alias = alias.into();
        let path = path.into();
        if alias.is_empty() || path.is_empty() {
            return Err("Flow error F6001 — Invalid --allow-ffi grant: expected NAME=PATH".into());
        }
        if alias.contains('\0') || path.contains('\0') {
            return Err(
                "Flow error F6001 — Invalid --allow-ffi grant: NUL byte not allowed".into(),
            );
        }
        self.libraries.insert(alias, path);
        Ok(())
    }

    pub fn resolve(&self, alias: &str) -> Result<&str, String> {
        self.libraries.get(alias).map(String::as_str).ok_or_else(|| {
            format!(
                "Flow error F6001 — FFI capability denied: library '{alias}' is not granted (pass --allow-ffi {alias}=PATH)"
            )
        })
    }
}

pub fn validate_signature(sig: &ExternSig) -> Result<(), String> {
    if sig.ret == AbiType::Buffer {
        return Err(
            "Flow error F6002 — FFI ABI mismatch: buffer return types are not supported; pass a mutable buffer argument instead"
                .into(),
        );
    }
    if sig.params.len() > MAX_FFI_PARAMS {
        return Err(format!(
            "Flow error F6002 — FFI ABI mismatch: '{}' has {} parameters (max {MAX_FFI_PARAMS})",
            sig.symbol,
            sig.params.len()
        ));
    }
    let supported = matches!(
        sig.params.as_slice(),
        [] | [AbiType::Whole]
            | [AbiType::Boolean]
            | [AbiType::Buffer]
            | [AbiType::Whole, AbiType::Whole]
            | [AbiType::Whole, AbiType::Buffer]
            | [AbiType::Buffer, AbiType::Whole]
            | [AbiType::Buffer, AbiType::Buffer]
            | [AbiType::Whole, AbiType::Whole, AbiType::Whole]
            | [
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole
            ]
            | [
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole
            ]
            | [
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole,
                AbiType::Whole
            ]
    );
    if !supported {
        let names: Vec<_> = sig.params.iter().map(|t| t.name()).collect();
        return Err(format!(
            "Flow error F6002 — FFI ABI mismatch: unsupported parameter signature ({}) for '{}'",
            names.join(", "),
            sig.symbol
        ));
    }
    Ok(())
}

pub fn validate_args(sig: &ExternSig, args: &[FfiValue]) -> Result<(), String> {
    if args.len() != sig.params.len() {
        return Err(format!(
            "Flow error F6002 — FFI ABI mismatch: '{}' expects {} argument(s), got {}",
            sig.symbol,
            sig.params.len(),
            args.len()
        ));
    }
    for (idx, (expected, actual)) in sig.params.iter().zip(args.iter()).enumerate() {
        if *expected != actual.abi_type() {
            return Err(format!(
                "Flow error F6002 — FFI ABI mismatch: argument {} of '{}' expects {}, got {}",
                idx + 1,
                sig.symbol,
                expected.name(),
                actual.abi_type().name()
            ));
        }
        if let FfiValue::Buffer(bytes) = actual {
            if bytes.len() > MAX_BUFFER_BYTES {
                return Err(format!(
                    "Flow error F6002 — FFI ABI mismatch: buffer argument {} exceeds {} byte limit",
                    idx + 1,
                    MAX_BUFFER_BYTES
                ));
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
mod dl {
    use super::*;

    const RTLD_NOW: c_int = 2;
    const RTLD_LOCAL: c_int = 0;

    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    pub struct Library(*mut c_void);

    impl Library {
        pub fn open(path: &str) -> Result<Self, String> {
            if !Path::new(path).exists() {
                return Err(format!(
                    "Flow error F6003 — FFI library not found at '{path}'"
                ));
            }
            let cpath = CString::new(path).map_err(|_| {
                "Flow error F6003 — FFI library path contains interior NUL byte".to_owned()
            })?;
            // SAFETY: cpath is a valid NUL-terminated path; RTLD_NOW | RTLD_LOCAL is standard POSIX.
            let handle = unsafe { dlopen(cpath.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
            if handle.is_null() {
                return Err(format!(
                    "Flow error F6003 — FFI failed to load dynamic library '{path}'"
                ));
            }
            Ok(Self(handle))
        }

        pub fn symbol(&self, name: &str) -> Result<*mut c_void, String> {
            let cname = CString::new(name).map_err(|_| {
                "Flow error F6003 — FFI symbol name contains interior NUL byte".to_owned()
            })?;
            // SAFETY: self.0 is a valid handle from dlopen and cname is NUL-terminated.
            let ptr = unsafe { dlsym(self.0, cname.as_ptr()) };
            if ptr.is_null() {
                return Err(format!(
                    "Flow error F6003 — FFI symbol '{name}' not found in granted library"
                ));
            }
            Ok(ptr)
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: self.0 was obtained from dlopen and is closed once on Drop.
                unsafe {
                    dlclose(self.0);
                }
            }
        }
    }
}

#[cfg(unix)]
fn invoke_with_symbol(
    sym: *mut c_void,
    sig: &ExternSig,
    args: &mut [FfiValue],
) -> Result<FfiValue, String> {
    // SAFETY: sig and args have been strictly validated against the supported C-ABI
    // signatures above. All buffer pointers are valid for their exact length for
    // the duration of the call.
    let result = unsafe {
        match (sig.params.as_slice(), sig.ret) {
            ([], AbiType::Whole) => {
                let f: extern "C" fn() -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f())
            }
            ([], AbiType::Boolean) => {
                let f: extern "C" fn() -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f() != 0)
            }
            ([AbiType::Whole], AbiType::Whole) => {
                let FfiValue::Whole(a) = args[0] else {
                    unreachable!()
                };
                let f: extern "C" fn(i64) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(a))
            }
            ([AbiType::Whole], AbiType::Boolean) => {
                let FfiValue::Whole(a) = args[0] else {
                    unreachable!()
                };
                let f: extern "C" fn(i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(a) != 0)
            }
            ([AbiType::Boolean], AbiType::Whole) => {
                let FfiValue::Boolean(a) = args[0] else {
                    unreachable!()
                };
                let f: extern "C" fn(u8) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(u8::from(a)))
            }
            ([AbiType::Boolean], AbiType::Boolean) => {
                let FfiValue::Boolean(a) = args[0] else {
                    unreachable!()
                };
                let f: extern "C" fn(u8) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(u8::from(a)) != 0)
            }
            ([AbiType::Whole, AbiType::Whole], AbiType::Whole) => {
                let (FfiValue::Whole(a), FfiValue::Whole(b)) = (&args[0], &args[1]) else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(*a, *b))
            }
            ([AbiType::Whole, AbiType::Whole], AbiType::Boolean) => {
                let (FfiValue::Whole(a), FfiValue::Whole(b)) = (&args[0], &args[1]) else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(*a, *b) != 0)
            }
            ([AbiType::Whole, AbiType::Whole, AbiType::Whole], AbiType::Whole) => {
                let (FfiValue::Whole(a), FfiValue::Whole(b), FfiValue::Whole(c)) =
                    (&args[0], &args[1], &args[2])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(*a, *b, *c))
            }
            ([AbiType::Whole, AbiType::Whole, AbiType::Whole], AbiType::Boolean) => {
                let (FfiValue::Whole(a), FfiValue::Whole(b), FfiValue::Whole(c)) =
                    (&args[0], &args[1], &args[2])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(*a, *b, *c) != 0)
            }
            ([AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole], AbiType::Whole) => {
                let (
                    FfiValue::Whole(a),
                    FfiValue::Whole(b),
                    FfiValue::Whole(c),
                    FfiValue::Whole(d),
                ) = (&args[0], &args[1], &args[2], &args[3])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64, i64) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(*a, *b, *c, *d))
            }
            (
                [AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole],
                AbiType::Boolean,
            ) => {
                let (
                    FfiValue::Whole(a),
                    FfiValue::Whole(b),
                    FfiValue::Whole(c),
                    FfiValue::Whole(d),
                ) = (&args[0], &args[1], &args[2], &args[3])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64, i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(*a, *b, *c, *d) != 0)
            }
            (
                [AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole],
                AbiType::Whole,
            ) => {
                let (
                    FfiValue::Whole(a),
                    FfiValue::Whole(b),
                    FfiValue::Whole(c),
                    FfiValue::Whole(d),
                    FfiValue::Whole(e),
                ) = (&args[0], &args[1], &args[2], &args[3], &args[4])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64, i64, i64) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(*a, *b, *c, *d, *e))
            }
            (
                [AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole],
                AbiType::Boolean,
            ) => {
                let (
                    FfiValue::Whole(a),
                    FfiValue::Whole(b),
                    FfiValue::Whole(c),
                    FfiValue::Whole(d),
                    FfiValue::Whole(e),
                ) = (&args[0], &args[1], &args[2], &args[3], &args[4])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64, i64, i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(*a, *b, *c, *d, *e) != 0)
            }
            (
                [AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole],
                AbiType::Whole,
            ) => {
                let (
                    FfiValue::Whole(a),
                    FfiValue::Whole(b),
                    FfiValue::Whole(c),
                    FfiValue::Whole(d),
                    FfiValue::Whole(e),
                    FfiValue::Whole(g),
                ) = (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64, i64, i64, i64) -> i64 =
                    std::mem::transmute(sym);
                FfiValue::Whole(f(*a, *b, *c, *d, *e, *g))
            }
            (
                [AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole, AbiType::Whole],
                AbiType::Boolean,
            ) => {
                let (
                    FfiValue::Whole(a),
                    FfiValue::Whole(b),
                    FfiValue::Whole(c),
                    FfiValue::Whole(d),
                    FfiValue::Whole(e),
                    FfiValue::Whole(g),
                ) = (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5])
                else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, i64, i64, i64, i64, i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(*a, *b, *c, *d, *e, *g) != 0)
            }
            ([AbiType::Buffer], AbiType::Whole) => {
                let FfiValue::Buffer(buf) = &mut args[0] else {
                    unreachable!()
                };
                let f: extern "C" fn(*mut u8, usize) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(buf.as_mut_ptr(), buf.len()))
            }
            ([AbiType::Buffer], AbiType::Boolean) => {
                let FfiValue::Buffer(buf) = &mut args[0] else {
                    unreachable!()
                };
                let f: extern "C" fn(*mut u8, usize) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(buf.as_mut_ptr(), buf.len()) != 0)
            }
            ([AbiType::Whole, AbiType::Buffer], AbiType::Whole) => {
                let [first, second] = args else {
                    unreachable!()
                };
                let (FfiValue::Whole(n), FfiValue::Buffer(buf)) = (first, second) else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, *mut u8, usize) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(*n, buf.as_mut_ptr(), buf.len()))
            }
            ([AbiType::Whole, AbiType::Buffer], AbiType::Boolean) => {
                let [first, second] = args else {
                    unreachable!()
                };
                let (FfiValue::Whole(n), FfiValue::Buffer(buf)) = (first, second) else {
                    unreachable!()
                };
                let f: extern "C" fn(i64, *mut u8, usize) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(*n, buf.as_mut_ptr(), buf.len()) != 0)
            }
            ([AbiType::Buffer, AbiType::Whole], AbiType::Whole) => {
                let [first, second] = args else {
                    unreachable!()
                };
                let (FfiValue::Buffer(buf), FfiValue::Whole(n)) = (first, second) else {
                    unreachable!()
                };
                let f: extern "C" fn(*mut u8, usize, i64) -> i64 = std::mem::transmute(sym);
                FfiValue::Whole(f(buf.as_mut_ptr(), buf.len(), *n))
            }
            ([AbiType::Buffer, AbiType::Whole], AbiType::Boolean) => {
                let [first, second] = args else {
                    unreachable!()
                };
                let (FfiValue::Buffer(buf), FfiValue::Whole(n)) = (first, second) else {
                    unreachable!()
                };
                let f: extern "C" fn(*mut u8, usize, i64) -> u8 = std::mem::transmute(sym);
                FfiValue::Boolean(f(buf.as_mut_ptr(), buf.len(), *n) != 0)
            }
            ([AbiType::Buffer, AbiType::Buffer], AbiType::Whole) => {
                let [first, second] = args else {
                    unreachable!()
                };
                let (FfiValue::Buffer(a), FfiValue::Buffer(b)) = (first, second) else {
                    unreachable!()
                };
                let f: extern "C" fn(*mut u8, usize, *mut u8, usize) -> i64 =
                    std::mem::transmute(sym);
                FfiValue::Whole(f(a.as_mut_ptr(), a.len(), b.as_mut_ptr(), b.len()))
            }
            ([AbiType::Buffer, AbiType::Buffer], AbiType::Boolean) => {
                let [first, second] = args else {
                    unreachable!()
                };
                let (FfiValue::Buffer(a), FfiValue::Buffer(b)) = (first, second) else {
                    unreachable!()
                };
                let f: extern "C" fn(*mut u8, usize, *mut u8, usize) -> u8 =
                    std::mem::transmute(sym);
                FfiValue::Boolean(f(a.as_mut_ptr(), a.len(), b.as_mut_ptr(), b.len()) != 0)
            }
            _ => unreachable!("signature already validated"),
        }
    };
    Ok(result)
}

pub fn invoke(
    grants: &FfiGrants,
    sig: &ExternSig,
    args: &mut [FfiValue],
) -> Result<FfiValue, String> {
    let lib_path = grants.resolve(&sig.library)?;
    validate_signature(sig)?;
    validate_args(sig, args)?;

    #[cfg(not(unix))]
    {
        let _ = lib_path;
        return Err("Flow error F6003 — Dynamic C-ABI FFI loading requires a Unix host".into());
    }

    #[cfg(unix)]
    {
        let lib = dl::Library::open(lib_path)?;
        let sym = lib.symbol(&sig.symbol)?;
        invoke_with_symbol(sym, sig, args)
    }
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn parse_hex(hex: &str) -> Result<Vec<u8>, String> {
    if !hex.len().is_multiple_of(2) {
        return Err(
            "Flow error F6002 — Buffer hex literal must have an even number of digits".into(),
        );
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks(2) {
        let s = std::str::from_utf8(pair).map_err(|_| "Invalid UTF-8 in hex literal")?;
        let b = u8::from_str_radix(s, 16)
            .map_err(|_| format!("Flow error F6002 — Invalid hex byte '{s}'"))?;
        bytes.push(b);
    }
    Ok(bytes)
}

fn parse_quoted(s: &str) -> Result<(&str, &str), String> {
    let s = s.trim_start();
    let rest = s
        .strip_prefix('"')
        .ok_or_else(|| format!("Flow error F6002 — Expected quoted string near '{s}'"))?;
    let end = rest
        .find('"')
        .ok_or_else(|| "Flow error F6002 — Unterminated quoted string".to_owned())?;
    Ok((&rest[..end], rest[end + 1..].trim_start()))
}

fn parse_whole(tok: &str) -> Result<i64, String> {
    if let Some(hex) = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")) {
        let u = u64::from_str_radix(hex, 16)
            .map_err(|_| format!("Flow error F6002 — Invalid hex FFI integer '{tok}'"))?;
        return Ok(u as i64);
    }
    tok.parse::<i64>()
        .map_err(|_| format!("Flow error F6002 — Invalid FFI argument '{tok}'"))
}

fn parse_arg(
    raw: &str,
    buffers: &HashMap<String, Vec<u8>>,
    vars: &HashMap<String, FfiValue>,
) -> Result<(FfiValue, Option<String>), String> {
    let tok = raw.trim();
    if tok == "true" {
        return Ok((FfiValue::Boolean(true), None));
    }
    if tok == "false" {
        return Ok((FfiValue::Boolean(false), None));
    }
    if let Some(rest) = tok.strip_prefix("bytes ") {
        let (hex, tail) = parse_quoted(rest)?;
        if !tail.is_empty() {
            return Err(format!(
                "Flow error F6002 — Unexpected trailing tokens '{tail}'"
            ));
        }
        return Ok((FfiValue::Buffer(parse_hex(hex)?), None));
    }
    if let Some(rest) = tok.strip_prefix("text ") {
        let (text, tail) = parse_quoted(rest)?;
        if !tail.is_empty() {
            return Err(format!(
                "Flow error F6002 — Unexpected trailing tokens '{tail}'"
            ));
        }
        return Ok((FfiValue::Buffer(text.as_bytes().to_vec()), None));
    }
    if let Some(rest) = tok.strip_prefix("buffer ") {
        let (name, tail) = parse_quoted(rest)?;
        if !tail.is_empty() {
            return Err(format!(
                "Flow error F6002 — Unexpected trailing tokens '{tail}'"
            ));
        }
        let bytes = buffers
            .get(name)
            .ok_or_else(|| format!("Flow error F6002 — Unknown buffer '{name}'"))?;
        return Ok((FfiValue::Buffer(bytes.clone()), Some(name.to_owned())));
    }
    if let Some(rest) = tok.strip_prefix("var ") {
        let (name, tail) = parse_quoted(rest)?;
        if !tail.is_empty() {
            return Err(format!(
                "Flow error F6002 — Unexpected trailing tokens '{tail}'"
            ));
        }
        let val = vars
            .get(name)
            .ok_or_else(|| format!("Flow error F6002 — Unknown variable '{name}'"))?;
        return Ok((val.clone(), None));
    }
    Ok((FfiValue::Whole(parse_whole(tok)?), None))
}

#[cfg(unix)]
fn invoke_cached(
    grants: &FfiGrants,
    cache: &mut HashMap<String, dl::Library>,
    sig: &ExternSig,
    args: &mut [FfiValue],
) -> Result<FfiValue, String> {
    let lib_path = grants.resolve(&sig.library)?;
    validate_signature(sig)?;
    validate_args(sig, args)?;
    if !cache.contains_key(lib_path) {
        let opened = dl::Library::open(lib_path)?;
        cache.insert(lib_path.to_owned(), opened);
    }
    let sym = cache[lib_path].symbol(&sig.symbol)?;
    invoke_with_symbol(sym, sig, args)
}

fn eval_call(
    rest: &str,
    line_no: usize,
    externs: &HashMap<(String, String), ExternSig>,
    buffers: &mut HashMap<String, Vec<u8>>,
    vars: &HashMap<String, FfiValue>,
    grants: &FfiGrants,
    #[cfg(unix)] cache: &mut HashMap<String, dl::Library>,
) -> Result<FfiValue, String> {
    let (library, rest) = parse_quoted(rest)?;
    let (symbol, rest) = parse_quoted(rest)?;
    let rest = rest
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| format!("Line {}: Expected '(args)'", line_no + 1))?;
    let sig = externs
        .get(&(library.to_owned(), symbol.to_owned()))
        .ok_or_else(|| {
            format!(
                "Flow error F6002 — FFI ABI mismatch: undeclared extern '{symbol}' from '{library}'"
            )
        })?;
    let mut vals = Vec::new();
    let mut buf_names = Vec::new();
    if !rest.trim().is_empty() {
        for item in rest.split(',') {
            let (v, bname) = parse_arg(item, buffers, vars)?;
            vals.push(v);
            buf_names.push(bname);
        }
    }
    #[cfg(unix)]
    let ret = invoke_cached(grants, cache, sig, &mut vals)?;
    #[cfg(not(unix))]
    let ret = invoke(grants, sig, &mut vals)?;
    for (val, bname) in vals.into_iter().zip(buf_names) {
        if let (FfiValue::Buffer(updated), Some(name)) = (val, bname) {
            buffers.insert(name, updated);
        }
    }
    Ok(ret)
}

pub fn run_script(source: &str, grants: &FfiGrants, mut out: impl Write) -> Result<(), String> {
    let mut externs: HashMap<(String, String), ExternSig> = HashMap::new();
    let mut buffers: HashMap<String, Vec<u8>> = HashMap::new();
    let mut vars: HashMap<String, FfiValue> = HashMap::new();
    #[cfg(unix)]
    let mut lib_cache: HashMap<String, dl::Library> = HashMap::new();

    for (line_no, raw_line) in source.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("Note:") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Extern ") {
            let (symbol, rest) = parse_quoted(rest)?;
            let rest = rest
                .strip_prefix("from ")
                .ok_or_else(|| format!("Line {}: Expected 'from \"lib\"'", line_no + 1))?;
            let (library, rest) = parse_quoted(rest)?;
            let rest = rest
                .strip_prefix('(')
                .ok_or_else(|| format!("Line {}: Expected parameter list '('", line_no + 1))?;
            let close = rest
                .find(')')
                .ok_or_else(|| format!("Line {}: Expected ')'", line_no + 1))?;
            let param_str = rest[..close].trim();
            let params = if param_str.is_empty() {
                Vec::new()
            } else {
                param_str
                    .split(',')
                    .map(AbiType::parse)
                    .collect::<Result<Vec<_>, _>>()?
            };
            let ret_str = rest[close + 1..]
                .trim()
                .strip_prefix("->")
                .ok_or_else(|| format!("Line {}: Expected '-> return_type'", line_no + 1))?;
            let sig = ExternSig {
                symbol: symbol.to_owned(),
                library: library.to_owned(),
                params,
                ret: AbiType::parse(ret_str)?,
            };
            validate_signature(&sig)?;
            externs.insert((sig.library.clone(), sig.symbol.clone()), sig);
        } else if let Some(rest) = line.strip_prefix("Buffer ") {
            let (name, rest) = parse_quoted(rest)?;
            let bytes = if let Some(hex_rest) = rest.strip_prefix("bytes ") {
                let (hex, tail) = parse_quoted(hex_rest)?;
                if !tail.is_empty() {
                    return Err(format!("Line {}: Unexpected trailing tokens", line_no + 1));
                }
                parse_hex(hex)?
            } else if let Some(text_rest) = rest.strip_prefix("text ") {
                let (text, tail) = parse_quoted(text_rest)?;
                if !tail.is_empty() {
                    return Err(format!("Line {}: Unexpected trailing tokens", line_no + 1));
                }
                text.as_bytes().to_vec()
            } else if let Some(len_rest) = rest.strip_prefix("zero ") {
                let len = len_rest
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Line {}: Invalid buffer size", line_no + 1))?;
                if len > MAX_BUFFER_BYTES {
                    return Err("Flow error F6002 — Buffer exceeds 1 MiB limit".into());
                }
                vec![0u8; len]
            } else {
                return Err(format!(
                    "Line {}: Expected 'bytes \"...\"', 'text \"...\"', or 'zero N'",
                    line_no + 1
                ));
            };
            buffers.insert(name.to_owned(), bytes);
        } else if let Some(rest) = line.strip_prefix("Show ") {
            let (name, tail) = parse_quoted(rest)?;
            if !tail.is_empty() {
                return Err(format!("Line {}: Unexpected trailing tokens", line_no + 1));
            }
            if let Some(bytes) = buffers.get(name) {
                writeln!(out, "{}", to_hex(bytes)).map_err(|e| e.to_string())?;
            } else if let Some(val) = vars.get(name) {
                writeln!(out, "{}", val.display()).map_err(|e| e.to_string())?;
            } else {
                return Err(format!("Flow error F6002 — Unknown buffer '{name}'"));
            }
        } else if let Some(rest) = line.strip_prefix("Let ") {
            let (var_name, rest) = parse_quoted(rest)?;
            let rest = rest
                .strip_prefix('=')
                .ok_or_else(|| format!("Line {}: Expected '=' after Let \"name\"", line_no + 1))?
                .trim_start();
            let call_rest = rest
                .strip_prefix("Call ")
                .ok_or_else(|| format!("Line {}: Expected 'Call ...' after '='", line_no + 1))?;
            let ret = eval_call(
                call_rest,
                line_no,
                &externs,
                &mut buffers,
                &vars,
                grants,
                #[cfg(unix)]
                &mut lib_cache,
            )?;
            writeln!(out, "{}", ret.display()).map_err(|e| e.to_string())?;
            vars.insert(var_name.to_owned(), ret);
        } else if let Some(rest) = line.strip_prefix("Call ") {
            let ret = eval_call(
                rest,
                line_no,
                &externs,
                &mut buffers,
                &vars,
                grants,
                #[cfg(unix)]
                &mut lib_cache,
            )?;
            writeln!(out, "{}", ret.display()).map_err(|e| e.to_string())?;
        } else {
            return Err(format!(
                "Flow error F6002 — Unrecognized FFI directive at line {}: {line}",
                line_no + 1
            ));
        }
    }
    Ok(())
}

pub fn run_cli(args: &[String]) -> Result<(), String> {
    let mut grants = FfiGrants::default();
    let mut file: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--allow-ffi" {
            let spec = args
                .get(i + 1)
                .ok_or("Usage: flow ffi FILE [--allow-ffi NAME=PATH]")?;
            let (name, path) = spec
                .split_once('=')
                .ok_or("Flow error F6001 — Invalid --allow-ffi grant: expected NAME=PATH")?;
            grants.grant(name, path)?;
            i += 2;
        } else if file.is_none() {
            file = Some(&args[i]);
            i += 1;
        } else {
            return Err("Usage: flow ffi FILE [--allow-ffi NAME=PATH]".into());
        }
    }
    let path = file.ok_or("Usage: flow ffi FILE [--allow-ffi NAME=PATH]")?;
    let source = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    run_script(&source, &grants, std::io::stdout().lock())
}
