use std::fs;
use std::io::Write;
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
        "flow-selfhost-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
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

fn run_compiler_vm(
    stage_image: &Path,
    mode: &str,
    collections: bool,
    source: &str,
    budget: u64,
) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut stdin_payload = format!(
        "{mode}\n{}\n{}\n",
        if collections { 1 } else { 0 },
        lines.len()
    );
    for line in &lines {
        stdin_payload.push_str(line);
        stdin_payload.push('\n');
    }
    let mut child = Command::new(flowvm_bin())
        .arg(stage_image)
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
        .write_all(stdin_payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowvm compiler failed ({mode}):\nstderr:\n{}\nstdout:\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn compile_with_selfhost(
    stage_image: &Path,
    collections: bool,
    source: &str,
    budget: u64,
) -> Result<Vec<u8>, String> {
    let stdout = run_compiler_vm(stage_image, "compile", collections, source, budget);
    if let Some(err) = stdout.lines().find(|l| l.starts_with("FLOW_ERR:")) {
        return Err(err.to_string());
    }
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
    Ok(decode_hex(&hex))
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
        "rust build failed for {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::read(&out_path).unwrap()
}

fn check_with_rust_err(source: &str, collections: bool, dir: &Path, name: &str) -> String {
    let src_path = dir.join(format!("{name}.flow"));
    fs::write(&src_path, source).unwrap();
    let mut cmd = Command::new(flow_bin());
    cmd.arg("check").arg(&src_path);
    if collections {
        cmd.arg("--collections");
    }
    let out = cmd.output().unwrap();
    assert!(
        !out.status.success(),
        "expected rust check error for {name}, but it succeeded"
    );
    String::from_utf8(out.stderr).unwrap()
}

fn run_flowb(image: &Path, stdin_text: &str) -> (bool, String) {
    let mut child = Command::new(flowvm_bin())
        .arg(image)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_text.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn build_stage1(dir: &Path) -> PathBuf {
    let stage1 = dir.join("stage1.flowb");
    let out = Command::new(flow_bin())
        .args(["build", "compiler/flowc.flow", "--collections", "-o"])
        .arg(&stage1)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stage 0 build failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    stage1
}

#[test]
fn text_length_and_byte_indexing_roundtrip() {
    let dir = temp_dir("text-bytes");
    let src = "Set greeting to \"Flow!\"\nSay length of greeting\nSay byte 1 of greeting\nSay byte 5 of greeting\n";
    let img = compile_with_rust(src, true, &dir, "text_bytes");
    let img_path = dir.join("text_bytes.flowb");
    fs::write(&img_path, &img).unwrap();
    let (ok, stdout) = run_flowb(&img_path, "");
    assert!(ok);
    assert_eq!(stdout, "5\n70\n33\n");

    let oob = "Set s to \"ab\"\nSay byte 3 of s\n";
    let oob_img = compile_with_rust(oob, true, &dir, "oob");
    let oob_path = dir.join("oob.flowb");
    fs::write(&oob_path, &oob_img).unwrap();
    let out = Command::new(flowvm_bin()).arg(&oob_path).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("F3009"));

    let bad = "Set n to 42\nSay byte 1 of n\n";
    let err = check_with_rust_err(bad, true, &dir, "bad_byte");
    assert!(err.contains("F2001"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selfhost_frontend_ir_and_syntax_diagnostics() {
    let dir = temp_dir("frontend");
    let stage1 = build_stage1(&dir);

    let hello = fs::read_to_string("examples/hello.flow").unwrap();
    let ir_out = run_compiler_vm(&stage1, "frontend", false, &hello, 5_000_000);
    assert!(ir_out.contains("FLOW_IR_BEGIN"));
    assert!(ir_out.contains("S_SAY"));
    assert!(ir_out.contains("E_TXT"));
    assert!(ir_out.contains("FLOW_IR_END"));

    let cases = [
        ("f1001_unclosed", "Say \"hello\n", "1001", "1:5"),
        ("f1001_bad_char", "Say @\n", "1001", "1:5"),
        ("f1001_adjacent", "Say \"a\"\"b\"\n", "1001", "1:8"),
        (
            "f1002_chain",
            "If 1 is below 2 is below 3\nSay 1\nEnd if\n",
            "1002",
            "1:17",
        ),
        (
            "f1002_repeat",
            "Repeat 3\nSay 1\nEnd repeat\n",
            "1002",
            "1:1",
        ),
        ("f1003_unexpected_end", "End if\n", "1003", "1:1"),
        ("f1003_unclosed_if", "If true\nSay 1\n", "1003", "1:1"),
        ("f1004_reserved_name", "Set while to 1\n", "1004", "1:5"),
    ];
    for (name, src, code, loc) in cases {
        let rust_err = check_with_rust_err(src, false, &dir, name);
        assert!(
            rust_err.contains(&format!("F{code}")) && rust_err.contains(loc),
            "rust diagnostic mismatch for {name}: {rust_err}"
        );
        let self_out = run_compiler_vm(&stage1, "frontend", false, src, 5_000_000);
        let self_err = self_out
            .lines()
            .find(|l| l.starts_with("FLOW_ERR:"))
            .unwrap_or_else(|| panic!("expected FLOW_ERR for {name}, got:\n{self_out}"));
        let expected_prefix = format!("FLOW_ERR:{code}:{loc}:");
        assert!(
            self_err.starts_with(&expected_prefix),
            "selfhost frontend mismatch for {name}: expected {expected_prefix}..., got {self_err}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selfhost_checker_semantic_diagnostics() {
    let dir = temp_dir("checker");
    let stage1 = build_stage1(&dir);

    let factorial = fs::read_to_string("examples/factorial.flow").unwrap();
    let ok_out = run_compiler_vm(&stage1, "check", false, &factorial, 5_000_000);
    assert!(
        ok_out.contains("FLOW_CHECK_OK"),
        "unexpected check output:\n{ok_out}"
    );

    let cases = [
        ("f2001_assign_ty", "Set x as whole number to \"hi\"\n", "2001", "1:1"),
        ("f2001_cond_ty", "If 42\nSay 1\nEnd if\n", "2001", "1:4"),
        ("f2001_text_plus", "Say \"a\" plus \"b\"\n", "2001", "1:9"),
        (
            "f2002_def_assign",
            "If true\nSet x to 1\nEnd if\nSay x\n",
            "2002",
            "4:5",
        ),
        ("f2003_unknown_call", "Run missing\n", "2003", "1:1"),
        (
            "f2003_dup_def",
            "Define foo\nSay 1\nEnd definition\nDefine foo\nSay 2\nEnd definition\n",
            "2003",
            "4:1",
        ),
        ("f2004_break_outside", "Break\n", "2004", "1:1"),
        (
            "f2004_missing_return",
            "Define f with x as whole number returning whole number\nIf x is 1\nReturn 1\nEnd if\nEnd definition\n",
            "2004",
            "1:1",
        ),
    ];
    for (name, src, code, loc) in cases {
        let rust_err = check_with_rust_err(src, false, &dir, name);
        assert!(
            rust_err.contains(&format!("F{code}")) && rust_err.contains(loc),
            "rust diagnostic mismatch for {name}: {rust_err}"
        );
        let self_out = run_compiler_vm(&stage1, "check", false, src, 5_000_000);
        let self_err = self_out
            .lines()
            .find(|l| l.starts_with("FLOW_ERR:"))
            .unwrap_or_else(|| panic!("expected FLOW_ERR for {name}, got:\n{self_out}"));
        let expected_prefix = format!("FLOW_ERR:{code}:{loc}:");
        assert!(
            self_err.starts_with(&expected_prefix),
            "selfhost checker mismatch for {name}: expected {expected_prefix}..., got {self_err}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selfhost_corpus_compilation_and_execution_parity() {
    let dir = temp_dir("corpus");
    let stage1 = build_stage1(&dir);

    let corpus: &[(&str, bool, Option<&str>)] = &[
        ("examples/hello.flow", false, Some("")),
        ("examples/balance.flow", false, Some("")),
        ("examples/factorial.flow", false, Some("")),
        ("examples/functions.flow", false, Some("")),
        ("examples/repetition.flow", false, Some("")),
        ("profiles/collections/names.flow", true, Some("")),
        ("tests/images/scalars.flow", false, Some("")),
        ("tests/images/lists.flow", true, Some("")),
        (
            "tools/select-version.flow",
            false,
            Some("true\n1\n0\n0\n1\n1\n2\n0\n"),
        ),
        ("stdlib/FlowCore.flow", false, None),
        ("stdlib/FlowPhysics.flow", false, None),
        ("stdlib/tasks/parts.flow", false, Some("")),
        ("stdlib/tasks/labor.flow", false, Some("")),
    ];

    for (idx, (path, coll, stdin_opt)) in corpus.iter().enumerate() {
        let src = fs::read_to_string(path).unwrap();
        let rust_bytes = compile_with_rust(&src, *coll, &dir, &format!("corpus_{idx}"));
        let self_bytes = compile_with_selfhost(&stage1, *coll, &src, 50_000_000)
            .unwrap_or_else(|e| panic!("selfhost failed on {path}: {e}"));
        assert_eq!(
            self_bytes,
            rust_bytes,
            "FlowB bytecode mismatch on {path} (self={} bytes, rust={} bytes)",
            self_bytes.len(),
            rust_bytes.len()
        );

        let self_path = dir.join(format!("corpus_{idx}.self.flowb"));
        let rust_path = dir.join(format!("corpus_{idx}.rust.flowb"));
        fs::write(&self_path, &self_bytes).unwrap();

        let chk = Command::new(flowvm_bin())
            .args(["check"])
            .arg(&self_path)
            .output()
            .unwrap();
        assert!(
            chk.status.success(),
            "flowvm check rejected selfhost image for {path}: {}",
            String::from_utf8_lossy(&chk.stderr)
        );

        if let Some(stdin_text) = stdin_opt {
            let (r_ok, r_out) = run_flowb(&rust_path, stdin_text);
            let (s_ok, s_out) = run_flowb(&self_path, stdin_text);
            assert!(r_ok && s_ok, "execution failed for {path}");
            assert_eq!(s_out, r_out, "stdout parity mismatch for {path}");
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selfhost_stage0_stage1_stage2_stage3_reproducible_bootstrap() {
    let dir = temp_dir("bootstrap");

    let composed_path = dir.join("composed_flowc.flow");
    let comp = Command::new(flow_bin())
        .args([
            "compose",
            "compiler/driver.flow",
            "compiler/frontend.flow",
            "compiler/checker.flow",
            "compiler/compiler.flow",
            "-o",
        ])
        .arg(&composed_path)
        .arg("--collections")
        .output()
        .unwrap();
    assert!(
        comp.status.success(),
        "flow compose failed: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let flowc_src = fs::read_to_string("compiler/flowc.flow").unwrap();
    let fresh_src = fs::read_to_string(&composed_path).unwrap();
    assert_eq!(
        flowc_src, fresh_src,
        "compiler/flowc.flow is out of sync with modular compiler/*.flow sources"
    );

    // Stage 0: Rust bootstrap compiles compiler/flowc.flow -> stage1.flowb
    let stage1_path = build_stage1(&dir);
    let stage1_bytes = fs::read(&stage1_path).unwrap();

    // Stage 1: flowvm stage1.flowb compiles compiler/flowc.flow -> stage2.flowb
    let stage2_bytes = compile_with_selfhost(&stage1_path, true, &flowc_src, 500_000_000)
        .expect("stage 1 self-compilation failed");
    let stage2_path = dir.join("stage2.flowb");
    fs::write(&stage2_path, &stage2_bytes).unwrap();

    let chk2 = Command::new(flowvm_bin())
        .args(["check"])
        .arg(&stage2_path)
        .output()
        .unwrap();
    assert!(
        chk2.status.success(),
        "flowvm check rejected stage2.flowb: {}",
        String::from_utf8_lossy(&chk2.stderr)
    );

    // Stage 2: flowvm stage2.flowb compiles compiler/flowc.flow -> stage3.flowb
    let stage3_bytes = compile_with_selfhost(&stage2_path, true, &flowc_src, 500_000_000)
        .expect("stage 2 self-compilation failed");
    let stage3_path = dir.join("stage3.flowb");
    fs::write(&stage3_path, &stage3_bytes).unwrap();

    // Stage 3 Reproducibility: stage2.flowb == stage3.flowb AND stage1.flowb == stage2.flowb byte for byte
    assert_eq!(
        stage2_bytes,
        stage3_bytes,
        "stage2.flowb ({} bytes) != stage3.flowb ({} bytes)",
        stage2_bytes.len(),
        stage3_bytes.len()
    );
    assert_eq!(
        stage1_bytes,
        stage2_bytes,
        "stage1.flowb ({} bytes) != stage2.flowb ({} bytes)",
        stage1_bytes.len(),
        stage2_bytes.len()
    );

    // Smoke-test stage3.flowb by compiling and running examples/factorial.flow
    let factorial_src = fs::read_to_string("examples/factorial.flow").unwrap();
    let fact_bytes = compile_with_selfhost(&stage3_path, false, &factorial_src, 50_000_000)
        .expect("stage 3 failed to compile examples/factorial.flow");
    let fact_path = dir.join("factorial.stage3.flowb");
    fs::write(&fact_path, &fact_bytes).unwrap();
    let (ok, stdout) = run_flowb(&fact_path, "");
    assert!(ok);
    assert_eq!(stdout, "120\n");

    let _ = fs::remove_dir_all(&dir);
}
