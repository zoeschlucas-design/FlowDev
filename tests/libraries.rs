use std::{fs, path::PathBuf, process::Command};
const FLOW: &str = env!("CARGO_BIN_EXE_flow");
const CORE: &str = "stdlib/FlowCore.flow";
const MATH: &str = "stdlib/FlowMath.flow";
const PHYSICS: &str = "stdlib/FlowPhysics.flow";
struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("flow libs {name} {}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn parity(name: &str, source: &str, libs: &[&str], stdout: &str, error: &str) {
    let dir = Scratch::new(name);
    let app = dir.0.join("app.flow");
    let joined = dir.0.join("joined.flow");
    let image = dir.0.join("app.flowb");
    fs::write(&app, source).unwrap();
    let compiler = || {
        let mut cmd = Command::new(FLOW);
        if libs.contains(&MATH) {
            cmd.arg("--collections");
        }
        cmd
    };
    let compose = || {
        compiler()
            .arg("compose")
            .arg(&app)
            .args(libs)
            .arg("-o")
            .arg(&joined)
            .output()
            .unwrap()
    };
    let r = compose();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.stdout.is_empty() && r.stderr.is_empty());
    let bytes = fs::read(&joined).unwrap();
    assert!(!compose().status.success());
    assert_eq!(fs::read(&joined).unwrap(), bytes);
    assert!(compiler()
        .arg("build")
        .arg(&joined)
        .arg("-o")
        .arg(&image)
        .status()
        .unwrap()
        .success());
    let source_run = compiler().arg(&joined).output().unwrap();
    fs::remove_file(joined).unwrap();
    let vm = Command::new(env!("CARGO_BIN_EXE_flowvm"))
        .arg(image)
        .output()
        .unwrap();
    for r in [source_run, vm] {
        assert_eq!(r.status.success(), error.is_empty(), "{name}");
        assert_eq!(r.stdout, stdout.as_bytes(), "{name}");
        if error.is_empty() {
            assert!(r.stderr.is_empty());
        } else {
            assert!(String::from_utf8_lossy(&r.stderr).contains(error), "{name}");
        }
    }
}
#[test]
fn source_libraries_and_bytecode() {
    parity(
        "gauge",
        include_str!("../stdlib/demos/gauge.flow"),
        &[CORE],
        "false\n100\n",
        "",
    );
    parity("bounds","\u{feff}Say result of core clamp with (-4, 5, -2)\nSay result of core contains with (2, 2, 2)",&[CORE],"-2\ntrue\n","");
    parity("trajectory",include_str!("../stdlib/demos/trajectory.flow"),&[PHYSICS],"0 s: 50 m, 0 m/s, 0 J\n1 s: 45.095 m, -9.81 m/s, 96.2361 J\n2 s: 30.38 m, -19.62 m/s, 384.9444 J\n3 s: 5.855 m, -29.43 m/s, 866.1249 J\n","");
    parity("motion","Say result of physics displacement with (5, -2, 3)\nSay result of physics kinetic energy with (3, -2)",&[PHYSICS],"6\n6\n","");
    parity(
        "stats",
        include_str!("../stdlib/demos/statistics.flow"),
        &[CORE, MATH],
        "18\n4.5\n11\n",
        "",
    );
    parity("empty","Set xs to list of whole number ()\nSay result of math spread with (xs)\nSay result of math mean with (xs)",&[CORE,MATH],"0\n","F3002");
    parity(
        "inexact",
        "Set xs to list of whole number (1,0,0)\nSay result of math mean with (xs)",
        &[CORE, MATH],
        "",
        "F3004",
    );
    parity("overflow","Set xs to list of whole number (9223372036854775807,1)\nSay result of math total with (xs)",&[CORE,MATH],"","F3001");
}
#[test]
fn reject_invalid_compositions_before_writing() {
    let dir = Scratch::new("reject");
    let dest = dir.0.join("output.flow");
    for libs in [
        vec![CORE, CORE],
        vec!["examples/hello.flow"],
        vec![MATH],
        vec![PHYSICS],
    ] {
        let r = Command::new(FLOW)
            .args(["--collections", "compose", "stdlib/demos/gauge.flow"])
            .args(libs)
            .arg("-o")
            .arg(&dest)
            .output()
            .unwrap();
        assert!(
            !r.status.success() && r.stdout.is_empty() && !r.stderr.is_empty() && !dest.exists()
        );
    }
}
