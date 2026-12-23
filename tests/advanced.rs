use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
const FLOW: &str = env!("CARGO_BIN_EXE_flow");
const VM: &str = env!("CARGO_BIN_EXE_flowvm");
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("flow advanced {name} {}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn run(&self, exe: &str, args: &[&str], input: &str) -> Output {
        let mut child = Command::new(exe)
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str]) {
        let o = self.run(FLOW, args, "");
        assert!(
            o.status.success() && o.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn sequence_specializes_for_each_scalar() {
    for (ty, a, b, want) in [
        ("whole", "1", "2", "2\n1\n"),
        ("text", "\"Ada\"", "\"Jo\"", "Jo\nAda\n"),
        ("decimal", "2.5", "3.7", "3.7\n2.5\n"),
        ("boolean", "true", "false", "false\ntrue\n"),
        ("nothing", "nothing", "nothing", "nothing\nnothing\n"),
    ] {
        let d = Temp::new(ty);
        let name = if ty == "whole" { "whole number" } else { ty };
        fs::copy(
            "stdlib/FlowSequence.flowtemplate",
            d.0.join("seq.flowtemplate"),
        )
        .unwrap();
        d.ok(&[
            "--collections",
            "specialize",
            "seq.flowtemplate",
            &format!("element={ty}"),
            "-o",
            "lib.flow",
        ]);
        fs::write(d.0.join("main.flow"),format!("Set values to list of {name} ({a}, {b})\nSet backwards to result of reversed with (values)\nSay item 1 of backwards\nSay result of choose with (true, item 1 of values, item 1 of backwards)")).unwrap();
        d.ok(&[
            "--collections",
            "compose",
            "main.flow",
            "lib.flow",
            "-o",
            "all.flow",
        ]);
        d.ok(&["--collections", "build", "all.flow"]);
        for out in [
            d.run(FLOW, &["--collections", "all.flow"], ""),
            d.run(VM, &["all.flowb"], ""),
        ] {
            assert!(out.status.success());
            assert_eq!(out.stdout, want.as_bytes());
        }
    }
}
#[test]
fn specialization_is_checked_and_preserves_non_types() {
    let d = Temp::new("reject");
    let src="Set element as ELEMENT to 2 # element\r\nSet label as kind to \"🌿 element\"\r\nSay label followed by element";
    fs::write(d.0.join("src.flowtemplate"), src).unwrap();
    for bindings in [
        vec!["element=text", "kind=text"],
        vec!["element=whole"],
        vec!["element=whole", "kind=text", "x=text"],
        vec!["element=whole", "kind=text", "KIND=whole"],
        vec!["kind=text", "element=unknown"],
    ] {
        let mut args = vec!["specialize", "src.flowtemplate"];
        args.extend(bindings);
        args.extend(["-o", "out.flow"]);
        let r = d.run(FLOW, &args, "");
        assert!(!r.status.success() && !r.stderr.is_empty() && !d.0.join("out.flow").exists());
    }
    let good = [
        "specialize",
        "src.flowtemplate",
        "element=whole",
        "kind=text",
        "-o",
        "out.flow",
    ];
    d.ok(&good);
    assert!(!d.run(FLOW, &good, "").status.success());
    assert_eq!(
        fs::read_to_string(d.0.join("out.flow")).unwrap(),
        src.replace("ELEMENT", "whole number")
            .replace("as kind", "as text")
    );
}
#[test]
fn parallel_preserves_order_and_isolation() {
    let d = Temp::new("order");
    fs::write(d.0.join("job.flow"),"Ask \"Value\" and save the answer as n as whole number\nSet values to list of whole number (n)\nRepeat n times\nAppend n to values\nEnd repeat\nSay length of values").unwrap();
    d.ok(&["--collections", "build", "job.flow"]);
    for workers in ["1", "2", "4", "8"] {
        for (exe, file) in [(FLOW, "job.flow"), (VM, "job.flowb")] {
            let r = d.run(
                exe,
                &["--collections", "parallel", file, "--jobs", workers],
                "3000\r\n0\n4\n12\n1",
            );
            assert!(r.status.success() && r.stderr.is_empty());
            assert_eq!(
                r.stdout,
                b"Value\n3001\nValue\n1\nValue\n5\nValue\n13\nValue\n2\n"
            );
        }
    }
}
#[test]
fn parallel_stops_at_first_error() {
    let d = Temp::new("failure");
    fs::copy("stdlib/demos/squares.flow", d.0.join("job.flow")).unwrap();
    let args = ["parallel", "job.flow", "--jobs", "3"];
    let r = d.run(FLOW, &args, "2\nbad\n4\n5\n");
    assert!(!r.status.success());
    assert_eq!(r.stdout, b"Input\n2 squared = 4\n");
    let error = String::from_utf8(r.stderr).unwrap();
    assert!(error.contains("F3006") && error.contains("record 2"));
    for n in ["0", "9", "-1"] {
        assert!(!d
            .run(FLOW, &["parallel", "job.flow", "--jobs", n], "")
            .status
            .success())
    }
    let empty = d.run(FLOW, &args, "");
    assert!(empty.status.success() && empty.stdout.is_empty());
    let excess = d.run(FLOW, &args, &"1\n".repeat(4097));
    assert!(!excess.status.success() && excess.stdout.is_empty());
    let limited = d.run(
        FLOW,
        &["parallel", "job.flow", "--jobs", "2", "--budget", "1"],
        "1\n2\n",
    );
    assert!(
        !limited.status.success() && String::from_utf8_lossy(&limited.stderr).contains("F3008")
    );
}

#[test]
fn failed_record_cancels_later_work_and_keeps_prior_results() {
    let d = Temp::new("cancel");
    fs::write(d.0.join("job.flow"),"Ask \"Value\" and save the answer as n as whole number\nIf n is 9\nWhile true\nEnd while\nEnd if\nSay n").unwrap();
    let output = d.run(
        FLOW,
        &[
            "parallel", "job.flow", "--jobs", "3", "--budget", "10000000",
        ],
        "3\nbad\n9\n",
    );
    assert_eq!(output.stdout, b"Value\n3\n");
    assert!(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("record 2")
    );
}
