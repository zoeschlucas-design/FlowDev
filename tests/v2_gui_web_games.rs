use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const FLOW: &str = env!("CARGO_BIN_EXE_flow");

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("flow-v2-gui-{tag}-{}-{n}", std::process::id()));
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

fn manifest_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

#[cfg(unix)]
fn compile_flow_gfx(out_dir: &Path) -> PathBuf {
    let so_path = out_dir.join("libflow_gfx.so");
    let c_src = manifest_path("bindings/desktop/flow_gfx.c");
    let out = Command::new("cc")
        .args(["-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror"])
        .arg(&c_src)
        .arg("-o")
        .arg(&so_path)
        .output()
        .expect("cc must be available to compile libflow_gfx.so");
    assert!(
        out.status.success(),
        "cc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    so_path
}

#[cfg(unix)]
fn read_ppm_pixel(
    ppm_bytes: &[u8],
    expected_w: usize,
    expected_h: usize,
    x: usize,
    y: usize,
) -> (u8, u8, u8) {
    let expected_hdr = format!("P6\n{expected_w} {expected_h}\n255\n");
    assert!(
        ppm_bytes.starts_with(expected_hdr.as_bytes()),
        "PPM header mismatch; expected {expected_hdr:?}"
    );
    let data = &ppm_bytes[expected_hdr.len()..];
    assert_eq!(
        data.len(),
        expected_w * expected_h * 3,
        "PPM RGB payload length mismatch"
    );
    let idx = (y * expected_w + x) * 3;
    (data[idx], data[idx + 1], data[idx + 2])
}

#[cfg(unix)]
#[test]
fn desktop_c_abi_dashboard_and_pong_render_verified_ppm_frames() {
    let dir = TempDir::new("desktop");
    let so_path = compile_flow_gfx(&dir.0);
    let grant = format!("gfx={}", so_path.display());

    // 1. Capability gating: running without --allow-ffi must fail with F6001.
    let dashboard_flow = manifest_path("examples/gui_dashboard_frame.flow");
    let denied = Command::new(FLOW)
        .args(["ffi"])
        .arg(&dashboard_flow)
        .current_dir(&dir.0)
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(
        String::from_utf8_lossy(&denied.stderr).contains("F6001"),
        "expected F6001 denial, got: {}",
        String::from_utf8_lossy(&denied.stderr)
    );

    // 2. Run examples/gui_dashboard_frame.flow via --ffi alias with explicit grant.
    let dash = Command::new(FLOW)
        .args(["--ffi"])
        .arg(&dashboard_flow)
        .args(["--allow-ffi", &grant])
        .current_dir(&dir.0)
        .output()
        .unwrap();
    assert!(
        dash.status.success(),
        "gui_dashboard_frame.flow failed: {}",
        String::from_utf8_lossy(&dash.stderr)
    );
    let dash_stdout = String::from_utf8_lossy(&dash.stdout);
    // Expected packed RGBA readbacks in stdout:
    // (10,10)=0xF8FAFCFF (4177198335), (100,60)=0x0EA5E9FF (245754367),
    // (296,16)=0x22C55EFF (583360255), (150,128)=0xF59E0BFF (4120775679),
    // (150,180)=0x0F172AFF (253176575)
    assert!(dash_stdout.contains("4177198335"), "stdout: {dash_stdout}");
    assert!(dash_stdout.contains("245754367"), "stdout: {dash_stdout}");
    assert!(dash_stdout.contains("583360255"), "stdout: {dash_stdout}");
    assert!(dash_stdout.contains("4120775679"), "stdout: {dash_stdout}");
    assert!(dash_stdout.contains("253176575"), "stdout: {dash_stdout}");

    let dash_ppm = fs::read(dir.0.join("gui_dashboard_frame.ppm")).expect("read dashboard ppm");
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 10, 10),
        (0xF8, 0xFA, 0xFC)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 20, 10),
        (0x1E, 0x29, 0x3B)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 20, 80),
        (0x17, 0x25, 0x54)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 100, 60),
        (0x0E, 0xA5, 0xE9)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 240, 60),
        (0x10, 0xB9, 0x81)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 150, 128),
        (0xF5, 0x9E, 0x0B)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 296, 16),
        (0x22, 0xC5, 0x5E)
    );
    assert_eq!(
        read_ppm_pixel(&dash_ppm, 320, 200, 150, 180),
        (0x0F, 0x17, 0x2A)
    );

    let dash_bmp = fs::read(dir.0.join("gui_dashboard_frame.bmp")).expect("read dashboard bmp");
    assert_eq!(&dash_bmp[..2], b"BM");
    assert_eq!(dash_bmp.len(), 54 + 320 * 200 * 3);

    // 3. Run examples/game_pong_sim.flow via flow ffi and verify multi-frame PPM output & input queue.
    let pong_flow = manifest_path("examples/game_pong_sim.flow");
    let pong = Command::new(FLOW)
        .args(["ffi"])
        .arg(&pong_flow)
        .args(["--allow-ffi", &grant])
        .current_dir(&dir.0)
        .output()
        .unwrap();
    assert!(
        pong.status.success(),
        "game_pong_sim.flow failed: {}",
        String::from_utf8_lossy(&pong.stderr)
    );
    let pong_stdout = String::from_utf8_lossy(&pong.stdout);
    let lines: Vec<&str> = pong_stdout.lines().collect();
    // Key queue poll results: 87 ('W'), 40 (Down), 0 (empty)
    assert!(
        lines.contains(&"87"),
        "missing polled key 87 in {pong_stdout}"
    );
    assert!(
        lines.contains(&"40"),
        "missing polled key 40 in {pong_stdout}"
    );

    let frame1 = fs::read(dir.0.join("game_pong_frame1.ppm")).expect("read pong frame 1");
    let frame2 = fs::read(dir.0.join("game_pong_frame2.ppm")).expect("read pong frame 2");
    assert_ne!(
        frame1, frame2,
        "frame 2 must differ from frame 1 as ball and paddles move"
    );

    // Frame 1 checks: left paddle, right paddle, center line, ball at (120,90)
    assert_eq!(
        read_ppm_pixel(&frame1, 320, 180, 20, 80),
        (0x38, 0xBD, 0xF8)
    );
    assert_eq!(
        read_ppm_pixel(&frame1, 320, 180, 300, 90),
        (0xF4, 0x3F, 0x5E)
    );
    assert_eq!(
        read_ppm_pixel(&frame1, 320, 180, 160, 40),
        (0x33, 0x41, 0x55)
    );
    assert_eq!(
        read_ppm_pixel(&frame1, 320, 180, 120, 90),
        (0xF8, 0xFA, 0xFC)
    );

    // Frame 2 checks: old ball pos (120,90) cleared to background, new ball pos (184,104) is white
    assert_eq!(
        read_ppm_pixel(&frame2, 320, 180, 120, 90),
        (0x09, 0x0D, 0x16)
    );
    assert_eq!(
        read_ppm_pixel(&frame2, 320, 180, 184, 104),
        (0xF8, 0xFA, 0xFC)
    );
    assert_eq!(
        read_ppm_pixel(&frame2, 320, 180, 20, 60),
        (0x38, 0xBD, 0xF8)
    );
    assert_eq!(
        read_ppm_pixel(&frame2, 320, 180, 300, 120),
        (0xF4, 0x3F, 0x5E)
    );
}

#[test]
fn web_examples_check_run_compile_to_wasm_and_emit_valid_commands() {
    let dir = TempDir::new("web");

    for (rel, expected_ops) in [
        (
            "examples/web_counter.flow",
            &[
                "\"op\":\"dom.create\"",
                "\"op\":\"dom.on\"",
                "\"op\":\"dom.text\"",
                "Count: 3",
            ][..],
        ),
        (
            "examples/web_pong.flow",
            &[
                "\"op\":\"dom.create\"",
                "\"op\":\"canvas.clear\"",
                "\"op\":\"canvas.rect\"",
                "\"op\":\"canvas.circle\"",
                "\"op\":\"canvas.text\"",
                "\"op\":\"loop.raf\"",
            ][..],
        ),
    ] {
        let src = manifest_path(rel);

        let chk = Command::new(FLOW)
            .args(["check"])
            .arg(&src)
            .output()
            .unwrap();
        assert!(
            chk.status.success(),
            "flow check failed for {rel}: {}",
            String::from_utf8_lossy(&chk.stderr)
        );

        let run = Command::new(FLOW).args(["run"]).arg(&src).output().unwrap();
        assert!(
            run.status.success(),
            "flow run failed for {rel}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let stdout = String::from_utf8_lossy(&run.stdout);
        let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
        assert!(lines.len() >= 5, "expected >=5 command lines for {rel}");
        for line in &lines {
            assert!(
                line.starts_with('{') && line.ends_with('}'),
                "expected JSON object command line in {rel}, got: {line}"
            );
        }
        for needle in expected_ops {
            assert!(
                stdout.contains(needle),
                "{rel} output missing {needle}; stdout:\n{stdout}"
            );
        }

        let wasm_out = dir.0.join(format!("{}.wasm", rel.replace(['/', '.'], "_")));
        let wasm = Command::new(FLOW)
            .args(["wasm"])
            .arg(&src)
            .arg("-o")
            .arg(&wasm_out)
            .output()
            .unwrap();
        assert!(
            wasm.status.success(),
            "flow wasm failed for {rel}: {}",
            String::from_utf8_lossy(&wasm.stderr)
        );
        let wasm_bytes = fs::read(&wasm_out).expect("read compiled wasm");
        assert_eq!(&wasm_bytes[..4], b"\0asm", "invalid Wasm magic header");
    }

    // If Node.js is installed, execute web/test-web-runtime.mjs as well.
    if let Ok(node) = Command::new("node")
        .arg(manifest_path("web/test-web-runtime.mjs"))
        .current_dir(manifest_path("."))
        .output()
    {
        assert!(
            node.status.success(),
            "web/test-web-runtime.mjs failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&node.stdout),
            String::from_utf8_lossy(&node.stderr)
        );
    }
}
