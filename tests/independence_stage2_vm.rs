use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

fn flowvm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowvm")
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "flow-stage2-vm-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(hex: &str) -> Vec<u8> {
    let bytes = hex.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "odd hex length {}",
        bytes.len()
    );
    let val = |b: u8| -> u8 {
        match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => panic!("invalid hex byte {b}"),
        }
    };
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| (val(c[0]) << 4) | val(c[1]))
        .collect()
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn compile_with_rust(source: &str, collections: bool, dir: &Path, name: &str) -> Vec<u8> {
    let src_path = dir.join(format!("{name}.flow"));
    let out_path = dir.join(format!("{name}.rust.flowb"));
    fs::write(&src_path, source).unwrap();
    let mut cmd = Command::new(flow_bin());
    cmd.arg("build").arg(&src_path).arg("-o").arg(&out_path);
    if collections {
        cmd.arg("--collections");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "rust flow build failed for {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::read(&out_path).unwrap()
}

fn compile_with_flowc(flowc_img: &Path, collections: bool, source: &str, budget: u64) -> Vec<u8> {
    let lines: Vec<&str> = source.lines().collect();
    let mut payload = format!(
        "compile\n{}\n{}\n",
        if collections { 1 } else { 0 },
        lines.len()
    );
    for line in &lines {
        payload.push_str(line);
        payload.push('\n');
    }
    let mut child = Command::new(flowvm_bin())
        .arg(flowc_img)
        .arg("--budget")
        .arg(budget.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowc.flow failed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        !stdout.contains("FLOW_ERR:"),
        "flowc.flow reported error:\n{stdout}"
    );
    let mut hex = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOWB_HEX_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOWB_HEX_END" {
            break;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    assert!(!hex.is_empty(), "missing FLOWB_HEX output:\n{stdout}");
    decode_hex(&hex)
}

fn compile_with_flowc_native(compiler_img: &Path, source: &str) -> Vec<u8> {
    let lines: Vec<&str> = source.lines().collect();
    let mut payload = format!("native-x64\n0\n{}\n", lines.len());
    for line in &lines {
        payload.push_str(line);
        payload.push('\n');
    }
    let mut child = Command::new(flowvm_bin())
        .arg(compiler_img)
        .arg("--budget")
        .arg("50000000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowc_native.flow failed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        !stdout.contains("FLOW_ERR:"),
        "flowc_native.flow reported error:\n{stdout}"
    );
    let mut hex = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOW_ELF_HEX_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOW_ELF_HEX_END" {
            break;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    assert!(!hex.is_empty(), "missing FLOW_ELF_HEX output:\n{stdout}");
    decode_hex(&hex)
}

fn run_rust_flowvm(image_bytes: &[u8], dir: &Path, name: &str) -> String {
    let img_path = dir.join(format!("{name}.run.flowb"));
    fs::write(&img_path, image_bytes).unwrap();
    let out = Command::new(flowvm_bin()).arg(&img_path).output().unwrap();
    assert!(
        out.status.success(),
        "rust flowvm failed for {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn run_flow_written_vm(vm_img: &Path, mode: &str, target_flowb: &[u8]) -> Result<String, String> {
    let hex = encode_hex(target_flowb);
    let payload = format!("{mode}\n1\n{hex}\n0\n");
    let mut child = Command::new(flowvm_bin())
        .arg(vm_img)
        .arg("--budget")
        .arg("50000000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "runtime/flowvm.flow crashed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    if let Some(err) = stdout.lines().find(|l| l.starts_with("FLOWVM_ERR:")) {
        return Err(err.to_string());
    }
    if mode == "verify" {
        assert!(
            stdout.lines().any(|l| l == "FLOWVM_OK"),
            "expected FLOWVM_OK:\n{stdout}"
        );
        return Ok("FLOWVM_OK".to_string());
    }
    let mut lines = Vec::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOWVM_OUT_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOWVM_OUT_END" {
            break;
        }
        if inside {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!("{}\n", lines.join("\n")))
    }
}

const RICH_COLLECTIONS_PROG: &str = r#"Define sum nums with nums as list of whole number returning whole number
    Set acc to 0
    Set i to 1
    While i is at most length of nums
        If item i of nums is 0
            Increase i by 1
            Continue
        End if
        Increase acc by item i of nums
        Increase i by 1
    End while
    Return acc
End definition

Define fib with n as whole number returning whole number
    If n is at most 1
        Return n
    End if
    Return (result of fib with (n minus 1)) plus (result of fib with (n minus 2))
End definition

Set vals to list of whole number (3, 0, 7, 11)
Append 19 to vals
Say "sum=" followed by result of sum nums with (vals)
Say "len=" followed by length of vals
Say "fib7=" followed by result of fib with (7)
Set word to "Flow"
Say "b1=" followed by byte 1 of word
Say "b4=" followed by byte 4 of word
If true or (10 divided by 0 is 0)
    Say "short-circuit-ok"
End if
"#;

#[test]
fn flow_written_vm_parity_across_corpus() {
    let dir = temp_dir("parity");
    let vm_img = dir.join("flowvm_stage0.flowb");
    let flowc_img = dir.join("flowc_stage1.flowb");

    let b1 = Command::new(flow_bin())
        .args(["build", "runtime/flowvm.flow", "--collections", "-o"])
        .arg(&vm_img)
        .output()
        .unwrap();
    assert!(
        b1.status.success(),
        "failed to build runtime/flowvm.flow: {}",
        String::from_utf8_lossy(&b1.stderr)
    );
    let b2 = Command::new(flow_bin())
        .args(["build", "compiler/flowc.flow", "--collections", "-o"])
        .arg(&flowc_img)
        .output()
        .unwrap();
    assert!(
        b2.status.success(),
        "failed to build compiler/flowc.flow: {}",
        String::from_utf8_lossy(&b2.stderr)
    );

    let corpus: Vec<(&str, String, bool)> = vec![
        (
            "hello",
            fs::read_to_string("examples/hello.flow").unwrap(),
            false,
        ),
        (
            "repetition",
            fs::read_to_string("examples/repetition.flow").unwrap(),
            false,
        ),
        (
            "balance",
            fs::read_to_string("examples/balance.flow").unwrap(),
            false,
        ),
        (
            "factorial",
            fs::read_to_string("examples/factorial.flow").unwrap(),
            false,
        ),
        (
            "functions",
            fs::read_to_string("examples/functions.flow").unwrap(),
            false,
        ),
        ("rich_collections", RICH_COLLECTIONS_PROG.to_string(), true),
    ];

    for (name, source, collections) in &corpus {
        let rust_img = compile_with_rust(source, *collections, &dir, name);
        let flowc_built = compile_with_flowc(&flowc_img, *collections, source, 50_000_000);
        let expected_stdout = run_rust_flowvm(&rust_img, &dir, name);

        let vm_from_rust = run_flow_written_vm(&vm_img, "run", &rust_img)
            .unwrap_or_else(|e| panic!("flowvm.flow failed on rust-built {name}: {e}"));
        assert_eq!(
            vm_from_rust, expected_stdout,
            "stdout mismatch for rust-built {name}"
        );

        let vm_from_flowc = run_flow_written_vm(&vm_img, "run", &flowc_built)
            .unwrap_or_else(|e| panic!("flowvm.flow failed on flowc-built {name}: {e}"));
        assert_eq!(
            vm_from_flowc, expected_stdout,
            "stdout mismatch for flowc-built {name}"
        );
    }

    let valid_hello = compile_with_rust(
        &fs::read_to_string("examples/hello.flow").unwrap(),
        false,
        &dir,
        "hello_corrupt_base",
    );
    let mut bad_opcode = valid_hello.clone();
    bad_opcode[24] = 250;

    let mut trailing = valid_hello.clone();
    trailing.push(0x00);

    let bad_cases: Vec<(&str, Vec<u8>)> = vec![
        ("bad_magic", b"XXXXX\x01\x00\x01\x00\x00\x00\x00".to_vec()),
        ("bad_version", b"FLOWB\x09\x00\x01\x00\x00\x00\x00".to_vec()),
        ("truncated", valid_hello[..valid_hello.len() - 4].to_vec()),
        ("trailing_bytes", trailing),
        ("unknown_opcode", bad_opcode),
    ];

    for (label, data) in &bad_cases {
        let err = run_flow_written_vm(&vm_img, "verify", data).unwrap_err();
        assert!(
            err.starts_with("FLOWVM_ERR:F4001:"),
            "unexpected error for {label}: {err}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn flow_written_vm_self_hosted_execution() {
    let dir = temp_dir("selfhost-vm");
    let flowc_img = dir.join("flowc_stage1.flowb");
    let rust_vm_img = dir.join("flowvm_rust.flowb");

    let b1 = Command::new(flow_bin())
        .args(["build", "compiler/flowc.flow", "--collections", "-o"])
        .arg(&flowc_img)
        .output()
        .unwrap();
    assert!(
        b1.status.success(),
        "failed to build compiler/flowc.flow: {}",
        String::from_utf8_lossy(&b1.stderr)
    );
    let b2 = Command::new(flow_bin())
        .args(["build", "runtime/flowvm.flow", "--collections", "-o"])
        .arg(&rust_vm_img)
        .output()
        .unwrap();
    assert!(
        b2.status.success(),
        "failed to build runtime/flowvm.flow: {}",
        String::from_utf8_lossy(&b2.stderr)
    );

    let vm_source = fs::read_to_string("runtime/flowvm.flow").unwrap();
    let selfhost_vm_bytes = compile_with_flowc(&flowc_img, true, &vm_source, 500_000_000);
    let rust_vm_bytes = fs::read(&rust_vm_img).unwrap();
    assert_eq!(
        selfhost_vm_bytes, rust_vm_bytes,
        "self-hosted flowvm.flowb must be byte-for-byte identical to Rust flow build"
    );

    let selfhost_vm_path = dir.join("flowvm_selfhost.flowb");
    fs::write(&selfhost_vm_path, &selfhost_vm_bytes).unwrap();

    let targets: Vec<(&str, String, bool)> = vec![
        (
            "factorial",
            fs::read_to_string("examples/factorial.flow").unwrap(),
            false,
        ),
        (
            "functions",
            fs::read_to_string("examples/functions.flow").unwrap(),
            false,
        ),
        ("rich_collections", RICH_COLLECTIONS_PROG.to_string(), true),
    ];

    for (name, src, coll) in &targets {
        let prog_img = compile_with_flowc(&flowc_img, *coll, src, 50_000_000);
        let expected = run_rust_flowvm(&prog_img, &dir, name);
        let got = run_flow_written_vm(&selfhost_vm_path, "run", &prog_img)
            .unwrap_or_else(|e| panic!("self-hosted flowvm.flowb failed on {name}: {e}"));
        assert_eq!(
            got, expected,
            "self-hosted flowvm.flowb stdout mismatch on {name}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn flow_native_syscall_cli_zero_rust_execution() {
    let dir = temp_dir("native-syscall-cli");
    let compiler_img = dir.join("flowc_native.flowb");
    let b1 = Command::new(flow_bin())
        .args(["build", "compiler/flowc_native.flow", "--collections", "-o"])
        .arg(&compiler_img)
        .output()
        .unwrap();
    assert!(
        b1.status.success(),
        "failed to build compiler/flowc_native.flow: {}",
        String::from_utf8_lossy(&b1.stderr)
    );

    let cli_source = fs::read_to_string("tools/flow_check_native.flow").unwrap();
    let elf_1 = compile_with_flowc_native(&compiler_img, &cli_source);
    let elf_2 = compile_with_flowc_native(&compiler_img, &cli_source);
    assert_eq!(
        elf_1, elf_2,
        "native syscall CLI ELF64 binary must be byte-for-byte reproducible"
    );
    assert!(
        elf_1.len() > 0x100 && &elf_1[..7] == b"\x7fELF\x02\x01\x01",
        "invalid ELF64 header"
    );
    for ph_idx in 0..3 {
        let off = 64 + ph_idx * 56;
        let p_type = u32::from_le_bytes(elf_1[off..off + 4].try_into().unwrap());
        assert_ne!(
            p_type, 3,
            "standalone native ELF must not depend on PT_INTERP/libc"
        );
    }

    let native_bin = dir.join("flow_check_native");
    fs::write(&native_bin, &elf_1).unwrap();
    fs::set_permissions(&native_bin, fs::Permissions::from_mode(0o755)).unwrap();

    let fac_flowb = compile_with_rust(
        &fs::read_to_string("examples/factorial.flow").unwrap(),
        false,
        &dir,
        "factorial",
    );
    let fac_path = dir.join("factorial.flowb");
    fs::write(&fac_path, &fac_flowb).unwrap();

    let coll_flowb = compile_with_rust(RICH_COLLECTIONS_PROG, true, &dir, "collections");
    let coll_path = dir.join("collections.flowb");
    fs::write(&coll_path, &coll_flowb).unwrap();

    let bad_path = dir.join("bad.flowb");
    fs::write(&bad_path, b"NOT_FLOWB_12345").unwrap();

    let empty_bin = dir.join("empty-path");
    fs::create_dir_all(&empty_bin).unwrap();

    let out_fac = Command::new(&native_bin)
        .arg(&fac_path)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_fac.status.code(), Some(0));
    let stdout_fac = String::from_utf8(out_fac.stdout).unwrap();
    assert_eq!(
        stdout_fac,
        format!(
            "FLOWB_FILE_BYTES={}\nFLOWB_VERSION=1\nFLOWB_DEFS=1\nFLOWB_ADLER32={}\nFLOWB_VALID\n",
            fac_flowb.len(),
            adler32(&fac_flowb)
        )
    );
    assert!(out_fac.stderr.is_empty());

    let out_coll = Command::new(&native_bin)
        .arg(&coll_path)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_coll.status.code(), Some(0));
    let stdout_coll = String::from_utf8(out_coll.stdout).unwrap();
    assert_eq!(
        stdout_coll,
        format!(
            "FLOWB_FILE_BYTES={}\nFLOWB_VERSION=2\nFLOWB_DEFS=2\nFLOWB_ADLER32={}\nFLOWB_VALID\n",
            coll_flowb.len(),
            adler32(&coll_flowb)
        )
    );

    let out_bad = Command::new(&native_bin)
        .arg(&bad_path)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_bad.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out_bad.stdout).unwrap(),
        "FLOWB_INVALID:bad_magic\n"
    );

    let out_missing = Command::new(&native_bin)
        .arg(dir.join("does_not_exist.flowb"))
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_missing.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out_missing.stdout).unwrap(),
        "FLOWB_ERR:cannot_open\n"
    );

    let out_usage = Command::new(&native_bin)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_usage.status.code(), Some(2));
    assert!(String::from_utf8(out_usage.stdout)
        .unwrap()
        .starts_with("USAGE:"));

    let _ = fs::remove_dir_all(&dir);
}
