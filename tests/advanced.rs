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

#[test]
fn tasks_wait_for_dependencies_and_publish_in_order() {
    let d = Temp::new("dag");
    for (name,src) in [
        ("slow.flow","Repeat 2000 times\nEnd repeat\nSay 10"),
        ("fast.flow","Say 3"),
        ("join.flow","Ask \"A\" and save the answer as x as whole number\nAsk \"B\" and save the answer as y as whole number\nSay x minus y"),
        ("plan.flowtasks","FlowTasks 1\nslow slow.flow\nfast fast.flowb\nnegative join.flow fast slow\npositive join.flowb slow fast\nlast fast.flow\n")
    ]{fs::write(d.0.join(name),src).unwrap()}
    d.ok(&["build", "fast.flow"]);
    d.ok(&["build", "join.flow"]);
    for jobs in ["1", "2", "8"] {
        for exe in [FLOW, VM] {
            let r = d.run(exe, &["tasks", "plan.flowtasks", "--jobs", jobs], "");
            assert!(r.status.success() && r.stderr.is_empty(), "{:?}", r);
            assert_eq!(r.stdout, b"A\nB\n-7\nA\nB\n7\n3\n");
        }
    }
}

#[test]
fn tasks_isolate_input_and_copies() {
    let d = Temp::new("task-stream");
    fs::write(
        d.0.join("input.flow"),
        "Ask \"Value\" and save the answer as x\nSay x",
    )
    .unwrap();
    fs::write(
        d.0.join("plan.flowtasks"),
        "FlowTasks 1\na input.flow stdin\nb input.flow stdin\n",
    )
    .unwrap();
    let r = d.run(FLOW, &["tasks", "plan.flowtasks", "--jobs", "2"], "Ada\n");
    assert_eq!(r.stdout, b"Value\nAda\nValue\nAda\n");
    assert!(r.status.success() && r.stderr.is_empty());
}

#[test]
fn tasks_cancel_later_work_and_report_first_declared_error() {
    let d = Temp::new("task-cancel");
    for (name,src) in [
        ("early.flow","Repeat 5000 times\nEnd repeat\nSay 1 divided by 0"),
        ("late.flow","Say 9223372036854775807 plus 1"),
        ("other.flow","While true\nEnd while"),
        ("ok.flow","Say 42"),
        ("plan.flowtasks","FlowTasks 1\nvisible ok.flow\nearly early.flow\nlate late.flow\nother other.flow\ndependent ok.flow early\n")
    ]{fs::write(d.0.join(name),src).unwrap()}
    for jobs in ["1", "2", "4"] {
        let r = d.run(FLOW, &["tasks", "plan.flowtasks", "--jobs", jobs], "");
        let error = String::from_utf8(r.stderr).unwrap();
        assert!(!r.status.success() && r.stdout.is_empty());
        assert!(
            error.contains("F3002") && error.contains("Task early"),
            "{error}"
        );
    }
    let r = d.run(
        FLOW,
        &["tasks", "plan.flowtasks", "--jobs", "3", "--budget", "2"],
        "",
    );
    assert!(
        !r.status.success()
            && r.stdout.is_empty()
            && String::from_utf8_lossy(&r.stderr).contains("F3008")
    );
}

#[test]
fn tasks_preflight_rejects_malformed_plans_before_execution() {
    let d = Temp::new("task-validate");
    fs::write(d.0.join("ok.flow"), "Say 1 divided by 0").unwrap();
    fs::write(d.0.join("bad.flowb"), "broken").unwrap();
    fs::write(d.0.join("bad.flow"), "Say missing").unwrap();
    for src in [
        "FlowTasks 2\na ok.flow",
        "FlowTasks 1\n",
        "FlowTasks 1\na ../ok.flow",
        "FlowTasks 1\na ok.flow b\nb ok.flow a",
        "FlowTasks 1\na ok.flow\na ok.flow",
        "FlowTasks 1\na ok.flow\nb ok.flow a a",
        "FlowTasks 1\na ok.flow\nb bad.flow",
        "FlowTasks 1\na ok.flow\nb bad.flowb",
        "FlowTasks 1\na ok.flow a",
    ] {
        fs::write(d.0.join("plan.flowtasks"), src).unwrap();
        let r = d.run(FLOW, &["tasks", "plan.flowtasks", "--jobs", "2"], "");
        assert!(!r.status.success() && r.stdout.is_empty() && !r.stderr.is_empty());
        assert!(!String::from_utf8_lossy(&r.stderr).contains("F3002"));
    }
}

#[test]
fn flow_io_requires_exact_grants_and_preserves_existing_files() {
    let d = Temp::new("grants");
    for file in ["report.flowtasks", "report.flow", "readings.txt"] {
        fs::copy(format!("stdlib/tasks/{file}"), d.0.join(file)).unwrap();
    }
    let dest = d.0.join("report file.txt");
    let base = ["tasks", "report.flowtasks", "--jobs", "2"];
    let read = "readings=readings.txt";
    let create = "report=report file.txt";
    for grants in [
        vec![],
        vec!["--read", read],
        vec!["--create", create],
        vec!["--read", "wrong=readings.txt", "--create", create],
        vec!["--read", read, "--read", create],
        vec!["--read", read, "--read", read, "--create", create],
        vec![
            "--read",
            read,
            "--create",
            create,
            "--read",
            "unused=readings.txt",
        ],
        vec![
            "--read",
            read,
            "--create",
            create,
            "--create",
            "copy=other.txt",
        ],
    ] {
        let args = [base.as_slice(), grants.as_slice()].concat();
        let r = d.run(FLOW, &args, "");
        assert!(
            !r.status.success() && r.stdout.is_empty() && !r.stderr.is_empty() && !dest.exists()
        );
    }
    let args = [base.as_slice(), &["--read", read, "--create", create]].concat();
    let r = d.run(VM, &args, "");
    assert!(r.status.success() && r.stdout.is_empty() && r.stderr.is_empty());
    let expected = b"Opening balance\nAmount received\nClosing balance: 55.25\n";
    assert_eq!(fs::read(&dest).unwrap(), expected);
    fs::write(d.0.join("readings.txt"), "1\n1\n").unwrap();
    assert!(!d.run(FLOW, &args, "").status.success());
    assert_eq!(fs::read(dest).unwrap(), expected);
}
#[test]
fn flow_io_defers_publication_and_validates_input() {
    let d = Temp::new("deferred");
    let file = d.0.join("sample.txt");
    let output = d.0.join("final.txt");
    let plan = d.0.join("io.flowtasks");
    let args = [
        "tasks",
        "io.flowtasks",
        "--jobs",
        "3",
        "--read",
        "sample=sample.txt",
        "--create",
        "result=final.txt",
    ];
    let copy = "FlowTasks 1\nsample FlowIO.read\nresult FlowIO.create sample\n";
    fs::write(&plan, copy).unwrap();
    for bytes in [vec![0xff], vec![b'a'; (4 << 20) + 1]] {
        fs::write(&file, bytes).unwrap();
        let r = d.run(FLOW, &args, "");
        assert!(!r.status.success() && r.stdout.is_empty() && !output.exists());
    }
    fs::write(&file, "Flow 🍃\n").unwrap();
    fs::write(
        d.0.join("fail.flow"),
        "Repeat 200 times\nEnd repeat\nSay 1 divided by 0",
    )
    .unwrap();
    fs::write(&plan, format!("{copy}later fail.flow\n")).unwrap();
    let r = d.run(FLOW, &args, "");
    assert!(String::from_utf8_lossy(&r.stderr).contains("F3002") && !output.exists());
    fs::write(&plan, copy).unwrap();
    d.ok(&args);
    assert_eq!(fs::read_to_string(output).unwrap(), "Flow 🍃\n");
}
