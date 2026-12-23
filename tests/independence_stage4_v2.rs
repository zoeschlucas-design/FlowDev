use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const FLOW: &str = env!("CARGO_BIN_EXE_flow");

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("flow-stage4b-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("create temp dir");
        Self(p)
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

fn run_flowc_wasm(flowc_wasm_flowb: &Path, source_path: &Path) -> Vec<u8> {
    let source = fs::read_to_string(source_path).expect("read example flow source");
    let line_count = source.lines().count();
    let mut stdin_payload = format!("wasm\n0\n{line_count}\n{source}");
    if !stdin_payload.ends_with('\n') {
        stdin_payload.push('\n');
    }

    let mut child = Command::new(FLOW)
        .args(["run"])
        .arg(flowc_wasm_flowb)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn flow run flowc_wasm.flowb");

    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("stdin");
        stdin
            .write_all(stdin_payload.as_bytes())
            .expect("write stdin");
    }

    let output = child.wait_with_output().expect("wait flowc_wasm");
    assert!(
        output.status.success(),
        "flowc_wasm failed on {}:\nstderr: {}\nstdout: {}",
        source_path.display(),
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().map(str::trim).collect();
    let start = lines
        .iter()
        .position(|&l| l == "WASM_HEX_BEGIN")
        .expect("WASM_HEX_BEGIN marker");
    let end = lines
        .iter()
        .position(|&l| l == "WASM_HEX_END")
        .expect("WASM_HEX_END marker");
    assert!(end > start + 1, "empty wasm hex payload");
    let hex: String = lines[start + 1..end].concat();
    assert_eq!(hex.len() % 2, 0, "odd hex length");
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

#[cfg(unix)]
#[test]
fn stage4b_c99_embeddable_runtime_passes_zero_rust_suite() {
    let root = repo_root();
    let script = root.join("runtime/c_embed/test_c_runtime.sh");
    assert!(
        script.is_file(),
        "missing runtime/c_embed/test_c_runtime.sh"
    );

    let out = Command::new(&script)
        .current_dir(&root)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("run test_c_runtime.sh");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "test_c_runtime.sh failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("ALL 10 C99 RUNTIME CHECKS PASSED"),
        "missing pass banner in stdout:\n{stdout}"
    );
}

#[test]
fn stage4b_pure_flow_wasm_emitter_runs_web_counter_and_web_pong() {
    let root = repo_root();
    let dir = TempDir::new("wasm");
    let flowc_wasm_src = root.join("compiler/flowc_wasm.flow");
    let flowc_wasm_flowb = dir.0.join("flowc_wasm.flowb");

    let build = Command::new(FLOW)
        .args(["build", "--collections"])
        .arg(&flowc_wasm_src)
        .arg("-o")
        .arg(&flowc_wasm_flowb)
        .output()
        .expect("compile compiler/flowc_wasm.flow");
    assert!(
        build.status.success(),
        "failed to compile compiler/flowc_wasm.flow:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    for (name, rel, min_cmds) in [
        ("web_counter", "examples/web_counter.flow", 8usize),
        ("web_pong", "examples/web_pong.flow", 20usize),
    ] {
        let example = root.join(rel);
        let wasm_bytes = run_flowc_wasm(&flowc_wasm_flowb, &example);
        assert!(
            wasm_bytes.starts_with(b"\0asm\x01\0\0\0"),
            "{name} did not emit valid Wasm magic header"
        );
        let wasm_path = dir.0.join(format!("{name}.wasm"));
        fs::write(&wasm_path, &wasm_bytes).expect("write wasm");

        // Reference stdout from Flow interpreter
        let ref_out = Command::new(FLOW)
            .args(["run"])
            .arg(&example)
            .output()
            .expect("flow run reference");
        assert!(ref_out.status.success());
        let expected_stdout = String::from_utf8_lossy(&ref_out.stdout).into_owned();

        // Execute Wasm via Node + web/flow-web-runtime.js
        let node_script = r#"
import fs from "node:fs";
import { FlowWebRuntime } from "./web/flow-web-runtime.js";

const wasmPath = process.argv[1];
const minCmds = Number(process.argv[2]);
const byId = new Map();
function makeEl(tag) {
  return {
    tagName: tag.toUpperCase(),
    id: "",
    textContent: "",
    style: {},
    attrs: {},
    children: [],
    setAttribute(k, v) { this.attrs[k] = v; },
    appendChild(c) { this.children.push(c); if (c.id) byId.set(c.id, c); },
    addEventListener() {},
    getContext(kind) {
      if (kind !== "2d") return null;
      return {
        fillStyle: "", strokeStyle: "", lineWidth: 1, font: "",
        clearRect() {}, fillRect() {}, strokeRect() {},
        beginPath() {}, arc() {}, fill() {}, stroke() {},
        moveTo() {}, lineTo() {}, fillText() {},
      };
    },
  };
}
const root = makeEl("div");
root.id = "app";
byId.set("app", root);
const doc = {
  body: root,
  getElementById(id) { return byId.get(id) ?? null; },
  createElement(tag) { return makeEl(tag); },
};
const rt = new FlowWebRuntime({ document: doc, root });
const res = await rt.runWasmBytes(fs.readFileSync(wasmPath));
rt.stopLoop();
if (res.status !== 0) process.exit(2);
if (res.commands.length < minCmds) process.exit(3);
process.stdout.write(res.stdout);
"#;

        let node_out = Command::new("node")
            .current_dir(&root)
            .args(["--input-type=module", "-e", node_script])
            .arg(&wasm_path)
            .arg(min_cmds.to_string())
            .output()
            .expect("run node with flow-web-runtime.js");
        assert!(
            node_out.status.success(),
            "node execution of {name}.wasm failed:\nstderr: {}",
            String::from_utf8_lossy(&node_out.stderr)
        );
        let wasm_stdout = String::from_utf8_lossy(&node_out.stdout);
        assert_eq!(
            wasm_stdout, expected_stdout,
            "stdout parity mismatch for {name}"
        );
    }
}

#[test]
fn stage4b_mobile_configs_are_rust_free() {
    let root = repo_root();
    let files = [
        "mobile/ios/FlowKit/Package.swift",
        "mobile/ios/build-xcframework.sh",
        "mobile/android/flow-android/src/main/cpp/CMakeLists.txt",
        "mobile/android/build-android-libs.sh",
    ];
    for rel in files {
        let text = fs::read_to_string(root.join(rel)).expect("read mobile build file");
        assert!(
            text.contains("runtime/c_embed"),
            "{rel} must compile runtime/c_embed directly"
        );
        assert!(
            !text.contains("cargo build"),
            "{rel} must not invoke cargo build"
        );
    }
}
