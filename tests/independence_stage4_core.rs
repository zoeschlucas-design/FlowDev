//! Flow Independence Stage 4A: native self-bootstrap of the core toolchain.
//!
//! Runs scripts/bootstrap-native.sh into a temp directory and verifies the
//! byte-identical fixed point (s1 == s2) plus parity of the standalone native
//! flowc, flowvm, flowpkg, flowsdk and flowtest binaries, all executed under
//! "env -i PATH=" so no Rust, Cargo or other toolchain is visible.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "flow-stage4-core-{}-{}-{}",
        name,
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

fn flowvm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowvm")
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 2, 0, "odd hex length");
    clean
        .chunks(2)
        .map(|pair| {
            let hi = (pair[0] as char).to_digit(16).expect("hex digit") as u8;
            let lo = (pair[1] as char).to_digit(16).expect("hex digit") as u8;
            (hi << 4) | lo
        })
        .collect()
}

fn extract_hex_block(stdout: &str, begin: &str, end: &str) -> Vec<u8> {
    let mut hex = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == begin {
            inside = true;
            continue;
        }
        if line == end {
            inside = false;
            continue;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    assert!(
        !hex.is_empty(),
        "missing {} block in output:\n{}",
        begin,
        stdout
    );
    decode_hex_bytes(&hex)
}

/// Stdin protocol shared by the native compilers: mode, collections flag,
/// source line count, then the source lines.
fn compiler_input(mode: &str, source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut payload = format!("{}\n1\n{}\n", mode, lines.len());
    for line in lines {
        payload.push_str(line);
        payload.push('\n');
    }
    payload
}

/// Run a native binary with an empty environment and PATH.
fn run_zero_rust(bin: &Path, stdin: &str) -> String {
    let mut child = Command::new("env")
        .args(["-i", "PATH="])
        .arg(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("failed to spawn {}: {}", bin.display(), e));
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{} failed (status {:?}): stderr={}",
        bin.display(),
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stderr.is_empty(),
        "{} wrote to stderr: {}",
        bin.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn run_rust_flowvm_image(image: &Path, stdin: &str) -> String {
    let mut child = Command::new(flowvm_bin())
        .arg(image)
        .args(["--collections", "--budget", "1000000000"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "Rust flowvm failed on {}: {}",
        image.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn rust_build(source: &str, dir: &Path, name: &str) -> Vec<u8> {
    let img = dir.join(format!("rust_{}.flowb", name));
    let out = Command::new(flow_bin())
        .current_dir(repo_root())
        .args(["build", source, "--collections", "-o"])
        .arg(&img)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "Rust flow build {} failed: {}",
        source,
        String::from_utf8_lossy(&out.stderr)
    );
    fs::read(&img).unwrap()
}

fn native_compile_flowb(native_flowc: &Path, source_rel: &str) -> Vec<u8> {
    let source = fs::read_to_string(repo_root().join(source_rel)).unwrap();
    let stdout = run_zero_rust(native_flowc, &compiler_input("compile", &source));
    extract_hex_block(&stdout, "FLOWB_HEX_BEGIN", "FLOWB_HEX_END")
}

/// Stdin protocol for runtime/flowvm.flow: run, byte count, one hex byte per
/// line, program stdin line count, program stdin lines.
fn vm_input(image: &[u8], program_stdin: &[&str]) -> String {
    let mut payload = format!("run\n{}\n", image.len());
    for b in image {
        payload.push_str(&format!("{:02x}\n", b));
    }
    payload.push_str(&format!("{}\n", program_stdin.len()));
    for line in program_stdin {
        payload.push_str(line);
        payload.push('\n');
    }
    payload
}

fn vm_program_output(stdout: &str) -> String {
    let mut lines = Vec::new();
    let mut inside = false;
    let mut saw_begin = false;
    for line in stdout.lines() {
        if line == "FLOWVM_OUT_BEGIN" {
            inside = true;
            saw_begin = true;
            continue;
        }
        if line == "FLOWVM_OUT_END" {
            inside = false;
            continue;
        }
        if inside {
            lines.push(line);
        }
    }
    assert!(saw_begin, "missing FLOWVM_OUT_BEGIN in:\n{}", stdout);
    let mut out = lines.join("\n");
    if !lines.is_empty() {
        out.push('\n');
    }
    out
}

fn bootstrap(dir: &Path) -> String {
    let script = repo_root().join("scripts/bootstrap-native.sh");
    let out = Command::new("sh")
        .arg(&script)
        .arg(dir)
        .current_dir(repo_root())
        .env("FLOW_STAGE0", flow_bin())
        .env("FLOWVM_STAGE0", flowvm_bin())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "scripts/bootstrap-native.sh failed (status {:?})\nstdout:\n{}\nstderr:\n{}",
        out.status,
        stdout,
        String::from_utf8_lossy(&out.stderr)
    );
    stdout
}

#[test]
fn stage4a_native_self_bootstrap_fixed_point_and_parity() {
    let dir = temp_dir("bootstrap");
    let log = bootstrap(&dir);
    assert!(
        log.contains("fixed point: s1 == s2"),
        "bootstrap log missing fixed point confirmation:\n{}",
        log
    );

    // 1. s1 == s2 byte-identical fixed point of the native compiler.
    let s1 = fs::read(dir.join("s1")).unwrap();
    let s2 = fs::read(dir.join("s2")).unwrap();
    assert!(!s1.is_empty(), "s1 is empty");
    assert_eq!(s1, s2, "native compiler fixed point s1 == s2 violated");
    assert_eq!(&s1[..4], b"\x7fELF", "s1 is not an ELF binary");

    for tool in ["flowc", "flowvm", "flowpkg", "flowsdk", "flowtest"] {
        let bytes =
            fs::read(dir.join(tool)).unwrap_or_else(|e| panic!("missing native {}: {}", tool, e));
        assert_eq!(
            &bytes[..4],
            b"\x7fELF",
            "native {} is not an ELF binary",
            tool
        );
    }

    // 2. Native flowc reproduces Rust flow build byte-for-byte.
    let native_flowc = dir.join("flowc");
    for (name, source, expected_len) in [
        ("flowc", "compiler/flowc.flow", 173_729usize),
        ("flowvm", "runtime/flowvm.flow", 122_031usize),
    ] {
        let native = native_compile_flowb(&native_flowc, source);
        let rust = rust_build(source, &dir, name);
        assert_eq!(
            rust.len(),
            expected_len,
            "Rust flow build {} size changed",
            source
        );
        assert_eq!(
            native.len(),
            expected_len,
            "native flowc output for {} has unexpected size",
            source
        );
        assert_eq!(
            native, rust,
            "native flowc output for {} differs from Rust flow build",
            source
        );
    }

    // 3. Native flowvm parity: run every fixture example compiled by Rust flow
    //    build and by native flowc, and match the fixture.
    let native_flowvm = dir.join("flowvm");
    let mut fixtures = 0;
    let mut fixture_paths: Vec<PathBuf> = fs::read_dir(repo_root().join("tests/fixtures"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map(|x| x == "stdout").unwrap_or(false))
        .collect();
    fixture_paths.sort();
    for fixture in fixture_paths {
        let name = fixture.file_stem().unwrap().to_str().unwrap().to_string();
        let example = format!("examples/{}.flow", name);
        if !repo_root().join(&example).exists() {
            continue;
        }
        let expected = fs::read_to_string(&fixture).unwrap();
        let rust_img = rust_build(&example, &dir, &name);
        let native_img = native_compile_flowb(&native_flowc, &example);
        assert_eq!(
            native_img, rust_img,
            "native flowc image differs for {}",
            example
        );

        let rust_vm_out = {
            let img_path = dir.join(format!("rust_{}.flowb", name));
            let out = Command::new(flowvm_bin()).arg(&img_path).output().unwrap();
            assert!(out.status.success(), "Rust flowvm failed on {}", example);
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(
            rust_vm_out, expected,
            "Rust flowvm output differs from fixture {}",
            name
        );

        let native_out = run_zero_rust(&native_flowvm, &vm_input(&rust_img, &[]));
        assert_eq!(
            vm_program_output(&native_out),
            expected,
            "native flowvm output differs from fixture {}",
            name
        );
        fixtures += 1;
    }
    assert!(
        fixtures >= 7,
        "expected at least 7 fixture examples, ran {}",
        fixtures
    );

    // 4. Native flowpkg parity against tools/flowpkg.flow on the Rust VM.
    let pkg_image = rust_build("tools/flowpkg.flow", &dir, "flowpkg");
    let pkg_input = concat!(
        "lock\n",
        "3\n",
        "app ^1.0.0\n",
        "zero-minor ^0.2.1\n",
        "zero-patch ^0.0.3\n",
        "5\n",
        "app\n1.0.0\n1\ncore ^1.0.0\n",
        "1\nSay \"app 1.0\"\n",
        "app\n1.2.0\n1\ncore ^1.1.0\n",
        "1\nSay \"app 1.2\"\n",
        "core\n1.1.0\n0\n",
        "1\nSay \"core 1.1\"\n",
        "zero-minor\n0.2.5\n0\n",
        "1\nSay \"zm\"\n",
        "zero-patch\n0.0.3\n0\n",
        "1\nSay \"zp\"\n",
    );
    let pkg_ref = run_rust_flowvm_image(&dir.join("rust_flowpkg.flowb"), pkg_input);
    let _ = pkg_image;
    let pkg_native = run_zero_rust(&dir.join("flowpkg"), pkg_input);
    assert_eq!(
        pkg_native, pkg_ref,
        "native flowpkg lock output differs from tools/flowpkg.flow"
    );
    assert!(pkg_native.contains("FLOWPKG_LOCK_BEGIN\nFlowLock 1\napp 1.2.0\ncore 1.1.0\n"));

    // 5. Native flowsdk parity: SHA-256("abc") and CRC-32("abc").
    let _ = rust_build("tools/flowsdk.flow", &dir, "flowsdk");
    for (input, marker) in [
        (
            "sha256\n3\n97\n98\n99\n",
            "FLOWSDK_SHA256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        ("crc32\n3\n97\n98\n99\n", "FLOWSDK_CRC32:891568578"),
    ] {
        let sdk_ref = run_rust_flowvm_image(&dir.join("rust_flowsdk.flowb"), input);
        let sdk_native = run_zero_rust(&dir.join("flowsdk"), input);
        assert_eq!(
            sdk_native, sdk_ref,
            "native flowsdk output differs from tools/flowsdk.flow"
        );
        assert!(
            sdk_native.lines().any(|l| l == marker),
            "native flowsdk did not emit {}: {:?}",
            marker,
            sdk_native
        );
    }

    // 6. Native flowtest comparator: pass and fail verdicts.
    let pass = run_zero_rust(
        &dir.join("flowtest"),
        "compare\n2\nhello\nworld\n2\nhello\nworld\n",
    );
    assert!(
        pass.lines().any(|l| l == "FLOWTEST_PASS:2"),
        "flowtest pass verdict missing: {:?}",
        pass
    );
    let fail = run_zero_rust(
        &dir.join("flowtest"),
        "compare\n2\nhello\nworld\n2\nhello\nworlb\n",
    );
    assert!(
        fail.lines()
            .any(|l| l == "FLOWTEST_FAIL:line=2:expected=[world]:actual=[worlb]"),
        "flowtest fail verdict missing: {:?}",
        fail
    );

    let _ = fs::remove_dir_all(&dir);
}
