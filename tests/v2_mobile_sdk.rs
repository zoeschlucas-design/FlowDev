use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "flow-mobile-sdk-{prefix}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn locate_or_build_libflow(temp_dir: &Path) -> PathBuf {
    // Fast path: Cargo builds libflow.so in target/{debug,release} right beside deps/.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(profile_dir) = exe.parent().and_then(Path::parent) {
            let so_path = profile_dir.join("libflow.so");
            if so_path.is_file() {
                return profile_dir.to_path_buf();
            }
        }
    }
    // Fallback: build libflow into an isolated target dir so we never contend on Cargo's lock.
    let isolated_target = temp_dir.join("cargo-target");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(&cargo)
        .current_dir(repo_root())
        .args(["build", "--lib", "--locked", "--target-dir"])
        .arg(&isolated_target)
        .output()
        .expect("invoke cargo build --lib");
    assert!(
        output.status.success(),
        "cargo build --lib failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let lib_dir = isolated_target.join("debug");
    assert!(
        lib_dir.join("libflow.so").is_file(),
        "expected libflow.so in {}",
        lib_dir.display()
    );
    lib_dir
}

#[test]
fn c_header_and_mobile_bridges_are_valid() {
    let root = repo_root();

    // 1. Validate canonical C header and iOS header copy with strict C99 compiler flags.
    let main_header = root.join("include/flow_runtime.h");
    let ios_header = root.join("mobile/ios/FlowKit/Sources/CFlowRuntime/flow_runtime.h");
    assert!(main_header.is_file(), "missing include/flow_runtime.h");
    assert!(ios_header.is_file(), "missing iOS flow_runtime.h copy");
    assert_eq!(
        fs::read_to_string(&main_header).unwrap(),
        fs::read_to_string(&ios_header).unwrap(),
        "iOS CFlowRuntime/flow_runtime.h must stay in sync with include/flow_runtime.h"
    );

    for header in [&main_header, &ios_header] {
        let out = Command::new("cc")
            .args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-fsyntax-only"])
            .arg(header)
            .output()
            .expect("invoke cc -fsyntax-only");
        assert!(
            out.status.success(),
            "C header syntax check failed for {}:\n{}",
            header.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 2. Verify iOS SwiftPM / SwiftUI FlowKit deliverables.
    let ios_checks: &[(&str, &[&str])] = &[
        (
            "mobile/ios/FlowKit/Package.swift",
            &["CFlowRuntime", "FlowKit", "swift-tools-version"],
        ),
        (
            "mobile/ios/FlowKit/Sources/CFlowRuntime/module.modulemap",
            &["module CFlowRuntime", "flow_runtime.h"],
        ),
        (
            "mobile/ios/FlowKit/Sources/FlowKit/FlowEngine.swift",
            &[
                "final class FlowEngine",
                "flow_runtime_create",
                "flow_runtime_destroy",
                "func eval(",
                "func compile(",
                "func runBytecode(",
            ],
        ),
        (
            "mobile/ios/FlowKit/Examples/FlowSwiftUIDemo.swift",
            &["import SwiftUI", "import FlowKit", "FlowPlaygroundView"],
        ),
        (
            "mobile/ios/build-xcframework.sh",
            &[
                "aarch64-apple-ios",
                "aarch64-apple-ios-sim",
                "FlowRuntime.xcframework",
            ],
        ),
    ];
    for (rel, needles) in ios_checks {
        let path = root.join(rel);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("missing or unreadable {rel}: {e}"));
        for needle in *needles {
            assert!(
                text.contains(needle),
                "{rel} missing expected token '{needle}'"
            );
        }
    }

    // 3. Verify Android Kotlin / JNI / Gradle deliverables.
    let android_checks: &[(&str, &[&str])] = &[
        (
            "mobile/android/flow-android/build.gradle.kts",
            &["com.android.library", "dev.flowlang", "CMakeLists.txt"],
        ),
        (
            "mobile/android/flow-android/src/main/cpp/CMakeLists.txt",
            &["flow_jni.c", "libflow.so"],
        ),
        (
            "mobile/android/flow-android/src/main/cpp/flow_jni.c",
            &[
                "Java_dev_flowlang_FlowEngine_nativeVersion",
                "Java_dev_flowlang_FlowEngine_nativeCreate",
                "Java_dev_flowlang_FlowEngine_nativeDestroy",
                "Java_dev_flowlang_FlowEngine_nativeEvalSource",
                "Java_dev_flowlang_FlowEngine_nativeCompileBytecode",
                "Java_dev_flowlang_FlowEngine_nativeRunBytecode",
            ],
        ),
        (
            "mobile/android/flow-android/src/main/kotlin/dev/flowlang/FlowEngine.kt",
            &[
                "class FlowEngine : AutoCloseable",
                "fun eval(",
                "fun compile(",
                "fun runBytecode(",
                "fun version()",
            ],
        ),
        (
            "mobile/android/flow-android/src/main/kotlin/dev/flowlang/FlowComposeDemo.kt",
            &["@Composable", "FlowPlaygroundScreen", "FlowEngine"],
        ),
        (
            "mobile/android/build-android-libs.sh",
            &["aarch64-linux-android", "x86_64-linux-android", "jniLibs"],
        ),
        (
            "docs/MOBILE_SDK.md",
            &["flow_runtime_eval_source", "FlowKit", "flow-android"],
        ),
    ];
    for (rel, needles) in android_checks {
        let path = root.join(rel);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("missing or unreadable {rel}: {e}"));
        for needle in *needles {
            assert!(
                text.contains(needle),
                "{rel} missing expected token '{needle}'"
            );
        }
    }

    // 4. Syntax-check both mobile build scripts with bash -n.
    for script in [
        "mobile/ios/build-xcframework.sh",
        "mobile/android/build-android-libs.sh",
    ] {
        let out = Command::new("bash")
            .arg("-n")
            .arg(root.join(script))
            .output()
            .expect("invoke bash -n");
        assert!(
            out.status.success(),
            "bash -n failed for {script}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn c_host_end_to_end_runtime_and_safety() {
    let root = repo_root();
    let temp = TempDir::new("c-host");
    let lib_dir = locate_or_build_libflow(&temp.0);

    let c_host_src = r#"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "flow_runtime.h"

#define CHECK(cond, msg)                                                 \
    do {                                                                 \
        if (!(cond)) {                                                   \
            fprintf(stderr, "FAIL (%s:%d): %s\n", __FILE__, __LINE__, msg); \
            return 1;                                                    \
        }                                                                \
    } while (0)

int main(void) {
    /* 1. Version check */
    const char* ver = flow_runtime_version();
    CHECK(ver != NULL, "version is null");
    CHECK(strcmp(ver, "1.0.0") == 0, "version must be 1.0.0");

    /* 2. Create runtime */
    FlowRuntime* rt = flow_runtime_create();
    CHECK(rt != NULL, "flow_runtime_create returned NULL");
    CHECK(strcmp(flow_runtime_last_error(rt), "") == 0, "initial last_error must be empty");

    /* 3. Eval source (arithmetic + string output) */
    const char* src1 =
        "Say \"Hello from C host!\"\n"
        "Set total to 6 times 7\n"
        "Say \"Answer: \" followed by total\n";
    char* out1 = NULL;
    int32_t rc = flow_runtime_eval_source(rt, src1, &out1);
    CHECK(rc == FLOW_OK, "eval_source src1 failed");
    CHECK(out1 != NULL, "eval_source out1 is NULL");
    CHECK(strcmp(out1, "Hello from C host!\nAnswer: 42\n") == 0, "eval_source src1 stdout mismatch");
    flow_runtime_free_string(out1);

    /* 4. Compile Flow source -> FlowB bytecode -> execute bytecode */
    const char* src2 =
        "Say result of factorial with (5)\n"
        "\n"
        "Define factorial with x as whole number returning whole number\n"
        "    If x is zero\n"
        "        Return 1\n"
        "    End if\n"
        "    Give back x times result of factorial with (x minus 1)\n"
        "End definition\n";
    uint8_t* bytes = NULL;
    size_t len = 0;
    rc = flow_runtime_compile_bytecode(rt, src2, &bytes, &len);
    CHECK(rc == FLOW_OK, "compile_bytecode failed");
    CHECK(bytes != NULL && len > 8, "compiled bytecode must be non-empty");

    char* vm_out = NULL;
    rc = flow_runtime_run_bytecode(rt, bytes, len, &vm_out);
    CHECK(rc == FLOW_OK, "run_bytecode failed");
    CHECK(vm_out != NULL, "run_bytecode stdout is NULL");
    CHECK(strcmp(vm_out, "120\n") == 0, "run_bytecode factorial(5) stdout mismatch");
    flow_runtime_free_string(vm_out);
    flow_runtime_free_bytes(bytes, len);

    /* 5. Null-pointer safety */
    char* err_out = (char*)0x1;
    rc = flow_runtime_eval_source(NULL, src1, &err_out);
    CHECK(rc == FLOW_ERR_NULL_POINTER, "NULL rt must return FLOW_ERR_NULL_POINTER");
    CHECK(err_out == NULL, "out_stdout must be cleared on NULL rt");
    CHECK(strlen(flow_runtime_last_error(NULL)) > 0, "last_error(NULL) must return non-empty message");

    rc = flow_runtime_eval_source(rt, NULL, &err_out);
    CHECK(rc == FLOW_ERR_NULL_POINTER, "NULL source must return FLOW_ERR_NULL_POINTER");
    CHECK(strlen(flow_runtime_last_error(rt)) > 0, "last_error must be populated for NULL source");

    rc = flow_runtime_eval_source(rt, src1, NULL);
    CHECK(rc == FLOW_ERR_NULL_POINTER, "NULL out_stdout must return FLOW_ERR_NULL_POINTER");
    CHECK(strlen(flow_runtime_last_error(rt)) > 0, "last_error must be populated for NULL out_stdout");

    uint8_t* bad_bytes_out = NULL;
    size_t bad_len_out = 99;
    rc = flow_runtime_compile_bytecode(rt, NULL, &bad_bytes_out, &bad_len_out);
    CHECK(rc == FLOW_ERR_NULL_POINTER, "compile_bytecode NULL source must return FLOW_ERR_NULL_POINTER");
    CHECK(bad_bytes_out == NULL && bad_len_out == 0, "compile_bytecode outputs must be reset");

    rc = flow_runtime_run_bytecode(rt, NULL, 12, &err_out);
    CHECK(rc == FLOW_ERR_NULL_POINTER, "run_bytecode NULL bytes must return FLOW_ERR_NULL_POINTER");
    CHECK(strlen(flow_runtime_last_error(rt)) > 0, "last_error must be populated for NULL bytes");

    /* 6. Invalid UTF-8 safety */
    const char invalid_utf8[] = { (char)0xff, (char)0xfe, 0 };
    rc = flow_runtime_eval_source(rt, invalid_utf8, &err_out);
    CHECK(rc == FLOW_ERR_INVALID_UTF8, "invalid UTF-8 must return FLOW_ERR_INVALID_UTF8");
    CHECK(err_out == NULL, "out_stdout must be NULL on invalid UTF-8");
    CHECK(strlen(flow_runtime_last_error(rt)) > 0, "last_error must be populated on invalid UTF-8");

    /* 7. Syntax error safety */
    rc = flow_runtime_eval_source(rt, "This is not valid Flow syntax !!!\n", &err_out);
    CHECK(rc == FLOW_ERR_COMPILE, "syntax error must return FLOW_ERR_COMPILE");
    CHECK(err_out == NULL, "out_stdout must be NULL on syntax error");
    CHECK(strlen(flow_runtime_last_error(rt)) > 0, "last_error must be populated on syntax error");

    /* 8. Corrupted bytecode safety */
    const uint8_t corrupt_bc[] = { 0x46, 0x4c, 0x4f, 0x57, 0xde, 0xad, 0xbe, 0xef };
    rc = flow_runtime_run_bytecode(rt, corrupt_bc, sizeof(corrupt_bc), &err_out);
    CHECK(rc == FLOW_ERR_BYTECODE, "corrupt bytecode must return FLOW_ERR_BYTECODE");
    CHECK(err_out == NULL, "out_stdout must be NULL on corrupt bytecode");
    CHECK(strlen(flow_runtime_last_error(rt)) > 0, "last_error must be populated on corrupt bytecode");

    /* 9. NULL free / destroy safety */
    flow_runtime_free_string(NULL);
    flow_runtime_free_bytes(NULL, 0);
    flow_runtime_destroy(NULL);
    flow_runtime_destroy(rt);

    printf("ALL_C_HOST_CHECKS_PASSED\n");
    return 0;
}
"#;

    let c_path = temp.0.join("host_test.c");
    let bin_path = temp.0.join("host_test");
    fs::write(&c_path, c_host_src).expect("write host_test.c");

    let rpath_arg = format!("-Wl,-rpath,{}", lib_dir.display());
    let compile = Command::new("cc")
        .args(["-std=c99", "-Wall", "-Wextra", "-Werror"])
        .arg(format!("-I{}", root.join("include").display()))
        .arg(&c_path)
        .arg(format!("-L{}", lib_dir.display()))
        .arg("-lflow")
        .arg(&rpath_arg)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("compile C host program");
    assert!(
        compile.status.success(),
        "C host compile failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );

    let run = Command::new(&bin_path)
        .output()
        .expect("execute C host program");
    assert!(
        run.status.success(),
        "C host execution failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "ALL_C_HOST_CHECKS_PASSED"
    );
}
