// Embeddable C-ABI runtime for iOS, Android, macOS, Windows, Linux, and C/C++ hosts.
// All compiler/VM logic stays 100% safe Rust; `#[allow(unsafe_code)]` is strictly
// scoped to the thin `extern "C"` pointer boundary functions below.

use crate::bytecode;
use crate::compile_profile;
use crate::runtime;
use std::ffi::{c_char, CStr, CString};
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::Mutex;

/// Status code: operation succeeded.
pub const FLOW_OK: i32 = 0;
/// Status code: required pointer argument was null.
pub const FLOW_ERR_NULL_POINTER: i32 = 1;
/// Status code: input string was not valid UTF-8.
pub const FLOW_ERR_INVALID_UTF8: i32 = 2;
/// Status code: Flow lexing, parsing, or type-checking failed.
pub const FLOW_ERR_COMPILE: i32 = 3;
/// Status code: Flow execution failed (runtime error or budget exhaustion).
pub const FLOW_ERR_RUNTIME: i32 = 4;
/// Status code: FlowB bytecode image was invalid, truncated, or oversized.
pub const FLOW_ERR_BYTECODE: i32 = 5;
/// Status code: unexpected internal panic or lock error.
pub const FLOW_ERR_INTERNAL: i32 = 6;

const DEFAULT_STEP_BUDGET: u64 = 1_000_000;
const VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
const NULL_HANDLE_ERR_CSTR: &[u8] = b"Flow runtime handle is null\0";
const LOCK_ERR_CSTR: &[u8] = b"Flow runtime internal lock poisoned\0";

struct RuntimeState {
    step_budget: u64,
    collections: bool,
    last_error: CString,
}

impl RuntimeState {
    fn new() -> Self {
        Self {
            step_budget: DEFAULT_STEP_BUDGET,
            collections: true,
            last_error: CString::default(),
        }
    }

    fn clear_error(&mut self) {
        self.last_error = CString::default();
    }

    fn set_error(&mut self, message: impl AsRef<str>) {
        self.last_error = to_sanitized_cstring(message.as_ref());
    }
}

/// Opaque C-ABI handle for an embeddable Flow runtime.
pub struct FlowRuntime {
    state: Mutex<RuntimeState>,
}

impl FlowRuntime {
    fn new() -> Self {
        Self {
            state: Mutex::new(RuntimeState::new()),
        }
    }

    fn set_error(&self, message: impl AsRef<str>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.set_error(message);
        }
    }

    fn clear_error(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.clear_error();
        }
    }

    fn config(&self) -> Result<(u64, bool), ()> {
        self.state
            .lock()
            .map(|g| (g.step_budget, g.collections))
            .map_err(|_| ())
    }
}

fn to_sanitized_cstring(text: &str) -> CString {
    if !text.as_bytes().contains(&0) {
        if let Ok(cs) = CString::new(text) {
            return cs;
        }
    }
    let cleaned: String = text
        .chars()
        .map(|ch| if ch == '\0' { '\u{FFFD}' } else { ch })
        .collect();
    CString::new(cleaned).unwrap_or_default()
}

fn eval_source_safe(rt: &FlowRuntime, source: &str) -> Result<CString, i32> {
    let Ok((budget, collections)) = rt.config() else {
        return Err(FLOW_ERR_INTERNAL);
    };
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let typed = match compile_profile(source, collections) {
        Ok(typed) => typed,
        Err(err) => {
            rt.set_error(err.render("<mobile>", source));
            return Err(FLOW_ERR_COMPILE);
        }
    };
    let mut out = Vec::new();
    if let Err(err) = runtime::run(typed, Cursor::new(&[][..]), &mut out, budget) {
        rt.set_error(err.render("<mobile>", source));
        return Err(FLOW_ERR_RUNTIME);
    }
    let text = String::from_utf8_lossy(&out);
    rt.clear_error();
    Ok(to_sanitized_cstring(&text))
}

fn compile_bytecode_safe(rt: &FlowRuntime, source: &str) -> Result<Vec<u8>, i32> {
    let Ok((_, collections)) = rt.config() else {
        return Err(FLOW_ERR_INTERNAL);
    };
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let typed = match compile_profile(source, collections) {
        Ok(typed) => typed,
        Err(err) => {
            rt.set_error(err.render("<mobile>", source));
            return Err(FLOW_ERR_COMPILE);
        }
    };
    let image = bytecode::encode(typed);
    if let Err(err) = bytecode::decode(&image, false) {
        rt.set_error(format!("Flow error F4001 — {err}"));
        return Err(FLOW_ERR_BYTECODE);
    }
    rt.clear_error();
    Ok(image)
}

fn run_bytecode_safe(rt: &FlowRuntime, bytes: &[u8]) -> Result<CString, i32> {
    let Ok((budget, _)) = rt.config() else {
        return Err(FLOW_ERR_INTERNAL);
    };
    if bytes.len() > bytecode::MAX {
        rt.set_error(format!(
            "Flow error F4001 — Bytecode image exceeds maximum size ({} bytes)",
            bytecode::MAX
        ));
        return Err(FLOW_ERR_BYTECODE);
    }
    let (typed, _) = match bytecode::decode(bytes, false) {
        Ok(decoded) => decoded,
        Err(err) => {
            rt.set_error(format!("Flow error F4001 — {err}"));
            return Err(FLOW_ERR_BYTECODE);
        }
    };
    let mut out = Vec::new();
    if let Err(err) = runtime::run(typed, Cursor::new(&[][..]), &mut out, budget) {
        rt.set_error(err.render("<bytecode>", ""));
        return Err(FLOW_ERR_RUNTIME);
    }
    let text = String::from_utf8_lossy(&out);
    rt.clear_error();
    Ok(to_sanitized_cstring(&text))
}

/// Create a new embeddable Flow runtime instance.
#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn flow_runtime_create() -> *mut FlowRuntime {
    match catch_unwind(AssertUnwindSafe(|| {
        Box::into_raw(Box::new(FlowRuntime::new()))
    })) {
        Ok(ptr) => ptr,
        Err(_) => ptr::null_mut(),
    }
}

/// Destroy a Flow runtime instance. Passing null is a safe no-op.
///
/// # Safety
/// `rt` must either be null or a live pointer returned by `flow_runtime_create` that has not been destroyed.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_destroy(rt: *mut FlowRuntime) {
    if rt.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller transfers ownership of a pointer returned by `flow_runtime_create`.
        unsafe {
            drop(Box::from_raw(rt));
        }
    }));
}

/// Return the static NUL-terminated Flow runtime version string (e.g. "1.0.0").
#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn flow_runtime_version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast::<c_char>()
}

/// Compile and execute Flow source code, capturing stdout into `*out_stdout`.
///
/// # Safety
/// Non-null pointers must be valid: `rt` must be a live `FlowRuntime`, `source` must be a NUL-terminated C string, and `out_stdout` must be writable.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_eval_source(
    rt: *mut FlowRuntime,
    source: *const c_char,
    out_stdout: *mut *mut c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if !out_stdout.is_null() {
            // SAFETY: `out_stdout` was checked non-null; initialize to null before any fallible step.
            unsafe {
                *out_stdout = ptr::null_mut();
            }
        }
        if rt.is_null() {
            return FLOW_ERR_NULL_POINTER;
        }
        // SAFETY: `rt` is non-null and points to a live `FlowRuntime`.
        let runtime_ref = unsafe { &*rt };
        if source.is_null() {
            runtime_ref.set_error("Flow error F1001 — Source pointer is null");
            return FLOW_ERR_NULL_POINTER;
        }
        if out_stdout.is_null() {
            runtime_ref.set_error("Flow error F1001 — Output stdout pointer is null");
            return FLOW_ERR_NULL_POINTER;
        }
        // SAFETY: `source` is a non-null NUL-terminated C string provided by the caller.
        let Ok(source_str) = (unsafe { CStr::from_ptr(source) }).to_str() else {
            runtime_ref.set_error("Flow error F1001 — Invalid UTF-8 in source");
            return FLOW_ERR_INVALID_UTF8;
        };
        match eval_source_safe(runtime_ref, source_str) {
            Ok(c_stdout) => {
                // SAFETY: `out_stdout` is non-null and valid for writing a `*mut c_char`.
                unsafe {
                    *out_stdout = c_stdout.into_raw();
                }
                FLOW_OK
            }
            Err(code) => code,
        }
    }))
    .unwrap_or(FLOW_ERR_INTERNAL)
}

/// Compile Flow source code to a standalone FlowB bytecode buffer.
///
/// # Safety
/// Non-null pointers must be valid: `rt` must be a live `FlowRuntime`, `source` must be a NUL-terminated C string, and `out_bytes` / `out_len` must be writable.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_compile_bytecode(
    rt: *mut FlowRuntime,
    source: *const c_char,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if !out_bytes.is_null() {
            // SAFETY: `out_bytes` is non-null; initialize to null before any fallible step.
            unsafe {
                *out_bytes = ptr::null_mut();
            }
        }
        if !out_len.is_null() {
            // SAFETY: `out_len` is non-null; initialize to 0 before any fallible step.
            unsafe {
                *out_len = 0;
            }
        }
        if rt.is_null() {
            return FLOW_ERR_NULL_POINTER;
        }
        // SAFETY: `rt` is non-null and points to a live `FlowRuntime`.
        let runtime_ref = unsafe { &*rt };
        if source.is_null() {
            runtime_ref.set_error("Flow error F1001 — Source pointer is null");
            return FLOW_ERR_NULL_POINTER;
        }
        if out_bytes.is_null() || out_len.is_null() {
            runtime_ref.set_error("Flow error F1001 — Output bytecode pointer is null");
            return FLOW_ERR_NULL_POINTER;
        }
        // SAFETY: `source` is a non-null NUL-terminated C string provided by the caller.
        let Ok(source_str) = (unsafe { CStr::from_ptr(source) }).to_str() else {
            runtime_ref.set_error("Flow error F1001 — Invalid UTF-8 in source");
            return FLOW_ERR_INVALID_UTF8;
        };
        match compile_bytecode_safe(runtime_ref, source_str) {
            Ok(bytes) => {
                let len = bytes.len();
                if len == 0 {
                    return FLOW_OK;
                }
                let boxed = bytes.into_boxed_slice();
                let raw = Box::into_raw(boxed) as *mut u8;
                // SAFETY: `out_bytes` and `out_len` were checked non-null.
                unsafe {
                    *out_bytes = raw;
                    *out_len = len;
                }
                FLOW_OK
            }
            Err(code) => code,
        }
    }))
    .unwrap_or(FLOW_ERR_INTERNAL)
}

/// Verify and execute a FlowB bytecode image, capturing stdout into `*out_stdout`.
///
/// # Safety
/// Non-null pointers must be valid: `rt` must be a live `FlowRuntime`, `bytes` must be readable for `len` bytes, and `out_stdout` must be writable.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_run_bytecode(
    rt: *mut FlowRuntime,
    bytes: *const u8,
    len: usize,
    out_stdout: *mut *mut c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if !out_stdout.is_null() {
            // SAFETY: `out_stdout` is non-null; initialize to null before any fallible step.
            unsafe {
                *out_stdout = ptr::null_mut();
            }
        }
        if rt.is_null() {
            return FLOW_ERR_NULL_POINTER;
        }
        // SAFETY: `rt` is non-null and points to a live `FlowRuntime`.
        let runtime_ref = unsafe { &*rt };
        if out_stdout.is_null() {
            runtime_ref.set_error("Flow error F1001 — Output stdout pointer is null");
            return FLOW_ERR_NULL_POINTER;
        }
        if bytes.is_null() {
            runtime_ref.set_error("Flow error F4001 — Bytecode buffer pointer is null");
            return FLOW_ERR_NULL_POINTER;
        }
        // SAFETY: `bytes` is non-null and caller guarantees `len` readable bytes.
        let slice = unsafe { std::slice::from_raw_parts(bytes, len) };
        match run_bytecode_safe(runtime_ref, slice) {
            Ok(c_stdout) => {
                // SAFETY: `out_stdout` is non-null and valid for writing a `*mut c_char`.
                unsafe {
                    *out_stdout = c_stdout.into_raw();
                }
                FLOW_OK
            }
            Err(code) => code,
        }
    }))
    .unwrap_or(FLOW_ERR_INTERNAL)
}

/// Return the last error recorded on `rt` as a borrowed NUL-terminated C string.
///
/// # Safety
/// `rt` must either be null or a live pointer returned by `flow_runtime_create`.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_last_error(rt: *const FlowRuntime) -> *const c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if rt.is_null() {
            return NULL_HANDLE_ERR_CSTR.as_ptr().cast::<c_char>();
        }
        // SAFETY: `rt` is non-null and points to a live `FlowRuntime`.
        let runtime_ref = unsafe { &*rt };
        match runtime_ref.state.lock() {
            Ok(guard) => guard.last_error.as_ptr(),
            Err(_) => LOCK_ERR_CSTR.as_ptr().cast::<c_char>(),
        }
    }))
    .unwrap_or_else(|_| LOCK_ERR_CSTR.as_ptr().cast::<c_char>())
}

/// Free a string previously returned by `flow_runtime_eval_source` or `flow_runtime_run_bytecode`.
///
/// # Safety
/// `ptr` must either be null or a pointer returned via `*out_stdout` by this library and not yet freed.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_free_string(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `ptr` was produced by `CString::into_raw` in this library.
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }));
}

/// Free a byte buffer previously returned by `flow_runtime_compile_bytecode`.
///
/// # Safety
/// `ptr` and `len` must either be null/0 or the exact pair returned via `*out_bytes` / `*out_len` by this library and not yet freed.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn flow_runtime_free_bytes(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `ptr` and `len` came from `Box<[u8]>::into_raw` in this library.
        let slice_ptr = ptr::slice_from_raw_parts_mut(ptr, len);
        unsafe {
            drop(Box::from_raw(slice_ptr));
        }
    }));
}
