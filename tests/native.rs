use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
const FLOW: &str = env!("CARGO_BIN_EXE_flow");
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "flow native {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn build(target: &str, source: &Path, dest: &Path, budget: &str) -> std::process::Output {
    Command::new(FLOW)
        .args(["native", target])
        .arg(source)
        .arg("-o")
        .arg(dest)
        .args(["--budget", budget])
        .output()
        .unwrap()
}
#[test]
fn cross_build_and_reject_unsupported_features() {
    let dir = Temp::new();
    for (target, header) in [
        ("linux-x64", b"\x7fELF".as_slice()),
        ("windows-x64", b"MZ".as_slice()),
    ] {
        let out = dir.0.join(target);
        let bad = build(target, Path::new("examples/functions.flow"), &out, "1000");
        assert!(!bad.status.success() && !out.exists());
        assert!(String::from_utf8_lossy(&bad.stderr).contains("F5001"));
        let source = Path::new("examples/balance.flow");
        assert!(build(target, source, &out, "1000").status.success());
        let image = fs::read(&out).unwrap();
        assert!(image.starts_with(header));
        let second = dir.0.join(format!("{target}.copy"));
        assert!(build(target, source, &second, "1000").status.success());
        assert_eq!(image, fs::read(second).unwrap());
        assert!(
            !build(target, Path::new("examples/hello.flow"), &out, "1000")
                .status
                .success()
        );
        assert_eq!(image, fs::read(out).unwrap());
    }
}
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "linux", target_os = "windows")
))]
fn compare(src: &str, budget: &str) {
    let dir = Temp::new();
    let source = dir.0.join("program.flow");
    let dest = dir.0.join("app.exe");
    let target = if cfg!(windows) {
        "windows-x64"
    } else {
        "linux-x64"
    };
    fs::write(&source, src).unwrap();
    let expected = Command::new(FLOW)
        .arg(&source)
        .args(["--budget", budget])
        .output()
        .unwrap();
    let r = build(target, &source, &dest, budget);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let baseline = dir.0.join("baseline.exe");
    let result = Command::new(FLOW)
        .args(["native", target])
        .arg(&source)
        .arg("-o")
        .arg(&baseline)
        .args(["--budget", budget, "--no-opt"])
        .output()
        .unwrap();
    assert!(result.status.success());
    fs::remove_file(source).unwrap();
    for dest in [dest, baseline] {
        let actual = Command::new(dest)
            .current_dir(&dir.0)
            .env("PATH", "")
            .output()
            .unwrap();
        assert_eq!(expected.status.code(), actual.status.code(), "{src}");
        assert_eq!(expected.stdout, actual.stdout, "{src}");
        let code = |data: &[u8]| {
            String::from_utf8_lossy(data)
                .split_whitespace()
                .nth(2)
                .map(str::to_owned)
        };
        assert_eq!(code(&expected.stderr), code(&actual.stderr), "{src}");
    }
}
#[test]
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "linux", target_os = "windows")
))]
fn standalone_execution() {
    for src in [
 include_str!("../examples/hello.flow"),include_str!("../examples/repetition.flow"),include_str!("../examples/balance.flow"),
 "x is -9223372036854775808\nSay x\nSay 1 minus 1\nSay 9223372036854775806 plus 1",
 "x is 4\ny is 3\nSay (x minus y) times (x plus y)\nSay x is at most y\nSay not false and x is at least 4",
 "Say false and (9223372036854775807 plus 1 is 0)\nSay true or false",
 "x is 0\nWhile x is below 5\nIncrement x by 1\nIf x is 2\nContinue\nEnd if\nRepeat 3 times\nSay x\nBreak\nEnd repeat\nEnd while",
 "x is 2\nRepeat x times\nDecrease x by 1\nSay \"🌿 \" followed by x\nEnd repeat",
 "Say \"before\"\nSay 1 plus (9223372036854775807 plus 1)\nSay \"after\"",
 "Repeat -1 times\nEnd repeat","Say 9223372036854775807 times 2",
 "If false\nSay 1\nOtherwise if true\nSay 2\nElse\nSay 3\nEnd if\nHalt\nSay 4",
 "Repeat 0 times\nSay 0\nEnd repeat","While true\nEnd while"
 ]{compare(src,"1000")}
    compare(
        "x is 3\nSay x minus (x times (x plus (x times (x plus x))))",
        "500",
    );
    compare("x is 2\nSay (x plus 1) times (x minus (x plus 3))", "500");
    for n in 0..14 {
        compare("Repeat two times\nSay 1 plus 2\nEnd repeat", &n.to_string())
    }
}

const FACTORIAL: &str = include_str!("../examples/factorial.flow");

#[test]
fn cross_build_recursive_calls() {
    let dir = Temp::new();
    let source = dir.0.join("recursive.flow");
    fs::write(&source, FACTORIAL).unwrap();
    for target in ["windows-x64", "linux-x64"] {
        assert!(build(target, &source, &dir.0.join(target), "1000")
            .status
            .success());
    }
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "linux", target_os = "windows")
))]
fn standalone_calls() {
    for src in [
        FACTORIAL,
        "Run recurse\nDefine recurse\nRun recurse\nEnd definition",
        "Say true or result of bad\nDefine bad returning boolean\nSay 9\nReturn false\nEnd definition",
        "x is 77\nRun report with x\nSay x\nDefine report with x as whole number\nIncrement x by 1\nSay x\nReturn\nSay 42\nEnd definition",
        "Say 1 plus (2 plus (3 plus (4 plus result of difference with (13, 8))))\nDefine difference with x as whole number and y as whole number returning whole number\nSay x\nSay y\nReturn x minus y\nEnd definition",
        "Say result of invert with (false)\nDefine invert with flag as boolean returning boolean\nReturn not flag\nEnd definition",
        "Say result of recurse\nDefine recurse returning whole number\nReturn 1 plus (2 plus (3 plus result of recurse))\nEnd definition",
        "Say result of square with (result of square with (3))\nDefine square with x as whole number returning whole number\nReturn x times x\nEnd definition",
        "Say result of boom\nDefine boom returning whole number\nReturn 9223372036854775807 plus 1\nEnd definition",
    ] {compare(src,"10000");}
    for n in 0..15 {
        compare("Say 10 plus result of twice with (2)\nDefine twice with x as whole number returning whole number\nSay x\nReturn x plus x\nEnd definition",&n.to_string());
    }
}
