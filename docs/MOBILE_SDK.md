# Flow Embeddable Mobile & Native SDK

Flow ships a zero-dependency, thread-safe C-ABI runtime (`libflow`) that embeds the full Flow compiler and deterministic FlowB bytecode VM directly inside iOS, Android, macOS, Windows, Linux, and C/C++ applications.

## Architecture

```text
+-------------------------------------------------------------------+
|  iOS SwiftUI App (FlowKit)      |  Android Compose App (Kotlin)   |
|  FlowEngine.swift (SwiftPM)     |  FlowEngine.kt + flow_jni.c     |
+---------------------------------+---------------------------------+
                   \                             /
                    v                           v
          +-----------------------------------------------+
          |        C-ABI Header: include/flow_runtime.h   |
          |   src/mobile_ffi.rs  (libflow.a / libflow.so) |
          +-----------------------------------------------+
                                  |
                                  v
          +-----------------------------------------------+
          |   100% Safe Rust Flow Compiler + FlowB VM     |
          |   (zero third-party crates, #![deny(unsafe)]) |
          +-----------------------------------------------+
```

## C-ABI Reference (`include/flow_runtime.h`)

| Function | Purpose |
| --- | --- |
| `FlowRuntime* flow_runtime_create(void)` | Allocate a new thread-safe runtime handle |
| `void flow_runtime_destroy(FlowRuntime* rt)` | Destroy a runtime handle (NULL-safe) |
| `const char* flow_runtime_version(void)` | Static version string (e.g. `"1.0.0"`) |
| `int32_t flow_runtime_eval_source(rt, source, &out_stdout)` | Compile + execute Flow source and capture stdout |
| `int32_t flow_runtime_compile_bytecode(rt, source, &out_bytes, &out_len)` | Compile Flow source to a standalone FlowB image |
| `int32_t flow_runtime_run_bytecode(rt, bytes, len, &out_stdout)` | Verify + execute a FlowB image and capture stdout |
| `const char* flow_runtime_last_error(rt)` | Borrowed NUL-terminated error message from the last call |
| `void flow_runtime_free_string(char* ptr)` | Release stdout strings allocated by Flow (NULL-safe) |
| `void flow_runtime_free_bytes(uint8_t* ptr, size_t len)` | Release bytecode buffers allocated by Flow (NULL-safe) |

### Safety & Ownership Contract

- **No crashes on bad inputs:** Null pointers, invalid UTF-8, syntax/type errors, and truncated or corrupted FlowB images all return a non-zero status code and populate `flow_runtime_last_error(rt)`.
- **Panic isolation:** Every `extern "C"` entrypoint wraps execution in `catch_unwind` so panics never unwind across FFI.
- **Strict `unsafe` isolation:** The crate enforces `#![deny(unsafe_code)]`; `#[allow(unsafe_code)]` is scoped strictly to the thin `extern "C"` pointer boundary in `src/mobile_ffi.rs`.
- **Memory ownership:** Free `*out_stdout` with `flow_runtime_free_string`, free `*out_bytes` with `flow_runtime_free_bytes(ptr, len)`, and never free pointers returned by `flow_runtime_version()` or `flow_runtime_last_error()`.

## iOS (SwiftPM & SwiftUI — `mobile/ios/FlowKit`)

1. Install Apple Rust targets on macOS:
   ```bash
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
   ```
2. Build `FlowRuntime.xcframework`:
   ```bash
   ./mobile/ios/build-xcframework.sh
   ```
3. Add `mobile/ios/FlowKit` as a local Swift Package in Xcode and link `FlowRuntime.xcframework`.
4. Use `FlowEngine` from Swift / SwiftUI (see `mobile/ios/FlowKit/Examples/FlowSwiftUIDemo.swift`):
   ```swift
   let engine = try FlowEngine()
   let output = try engine.eval(#"Say "Hello from iOS!""#)
   let bytecode = try engine.compile(#"Say 6 times 7"#)
   let vmOutput = try engine.runBytecode(bytecode)
   ```

## Android (Kotlin & JNI — `mobile/android/flow-android`)

1. Install Android Rust targets and set `ANDROID_NDK_HOME`:
   ```bash
   rustup target add aarch64-linux-android x86_64-linux-android
   export ANDROID_NDK_HOME=/path/to/android-ndk
   ```
2. Build `libflow.so` for `arm64-v8a` and `x86_64`:
   ```bash
   ./mobile/android/build-android-libs.sh
   ```
3. Include `:flow-android` in your Gradle project and call `FlowEngine` from Kotlin or Jetpack Compose (see `mobile/android/flow-android/src/main/kotlin/dev/flowlang/FlowComposeDemo.kt`):
   ```kotlin
   FlowEngine().use { engine ->
       val output = engine.eval("Say \"Hello from Android!\"")
       val image = engine.compile("Say 6 times 7")
       val vmOutput = engine.runBytecode(image)
   }
   ```

## Verification

Run the end-to-end C host integration test on Linux:

```bash
cargo test --locked --test v2_mobile_sdk
```

This builds `libflow.so`, validates `include/flow_runtime.h` with `cc -fsyntax-only`, compiles and links a real C host executable against `libflow`, and verifies version reporting, source evaluation, FlowB compile/run round-tripping, and null-pointer/syntax-error/corrupted-bytecode safety.
