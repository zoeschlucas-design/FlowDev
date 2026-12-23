//! v0.1.0 release gates: CLI help and version, the interactive REPL,
//! diagnostic codes with exact source locations, and large-input stress cases.
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
const FLOW: &str = env!("CARGO_BIN_EXE_flow");
const FLOWVM: &str = env!("CARGO_BIN_EXE_flowvm");

fn run(exe: &str, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let data = input.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    output
}
fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}
fn file(name: &str, source: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("flow-release-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, source).unwrap();
    path
}

#[test]
fn help_and_version_flags_print_and_exit_zero() {
    let help = run(FLOW, &["--help"], "");
    assert!(help.status.success());
    assert!(help.stderr.is_empty());
    let help_text = text(&help.stdout);
    for flag in ["--help", "-h", "help"] {
        let other = run(FLOW, &[flag], "");
        assert!(other.status.success(), "{flag}");
        assert_eq!(other.stdout, help.stdout, "{flag}");
    }
    for command in [
        "run",
        "check",
        "repl",
        "format",
        "debug",
        "build",
        "disassemble",
        "native",
        "wasm",
        "compose",
        "specialize",
        "parallel",
        "tasks",
        "--budget",
        "--collections",
        "--version",
        "-V",
        "--help",
    ] {
        assert!(help_text.contains(command), "help omits {command}");
    }
    for flag in ["--version", "-V"] {
        let version = run(FLOW, &[flag], "");
        assert!(version.status.success(), "{flag}");
        assert_eq!(text(&version.stdout), "Flow 0.1.0\n");
        assert_eq!(
            text(&run(FLOWVM, &[flag], "").stdout),
            "FlowVM 0.1.0\n",
            "{flag}"
        );
    }
    for flag in ["--help", "-h", "help"] {
        let vm = run(FLOWVM, &[flag], "");
        assert!(vm.status.success(), "flowvm {flag}");
        assert!(text(&vm.stdout).starts_with("FlowVM"));
    }
    // Help combined with the collections flag still shows help.
    assert_eq!(
        run(FLOW, &["--collections", "--help"], "").stdout,
        help.stdout
    );
    // No arguments prints help on stderr and fails.
    let bare = run(FLOW, &[], "");
    assert_eq!(bare.status.code(), Some(1));
    assert_eq!(text(&bare.stderr), help_text);
    // An unknown command is not silently read as a missing file.
    let unknown = run(FLOW, &["--nope"], "");
    assert_eq!(unknown.status.code(), Some(1));
}

#[test]
fn repl_keeps_state_definitions_and_recovers_from_errors() {
    let session = "\
:help
Set total to 2
Say total
Increase total by three
If total is greater than 4
    Say \"big\"
End if
Define double with n as whole number returning whole number
    Return n multiplied by 2
End definition
Say result of double with (total)
:vars
Say 1 divided by 0
Say missing
Say total
Ask \"Name?\" and save the answer as person
Lucas
Say \"hi \" followed by person
:state
:bogus
:clear
:vars
Say \"fresh\"
:quit
Say \"never\"
";
    let output = run(FLOW, &["repl"], session);
    assert!(output.status.success());
    assert_eq!(
        text(&output.stdout),
        "REPL commands:\n  :help          Show this list\n  :vars, :state  Show the variables defined so far\n  :clear         Forget all definitions and variables\n  :quit, :exit   Leave the REPL (end of input also leaves)\nEnter a block such as If, Repeat, While or Define over several lines. The entry\nruns once its closing marker arrives. Failed entries change nothing.\n2\nbig\nDefined double\n10\ntotal = 5\n5\nName?\nhi Lucas\nperson = \"Lucas\"\ntotal = 5\nSession cleared\nNo variables defined\nfresh\n"
    );
    let errors = text(&output.stderr);
    assert!(
        errors.contains("Flow error F3002 — Division by zero\n<repl>:11:7"),
        "{errors}"
    );
    assert!(errors.contains("Flow error F2002 — 'missing'"), "{errors}");
    assert!(errors.contains("Unknown REPL command ':bogus'"), "{errors}");
    assert!(
        !errors.contains("flow> "),
        "piped sessions print no prompts"
    );

    // End of input leaves cleanly, :exit works, and an unfinished block is reported.
    let eof = run(FLOW, &["repl"], "Say 1\n");
    assert!(eof.status.success());
    assert_eq!(text(&eof.stdout), "1\n");
    let exit = run(FLOW, &["repl"], ":exit\nSay 2\n");
    assert_eq!(text(&exit.stdout), "");
    let open = run(FLOW, &["repl"], "Repeat 2 times\n  Say 1\n");
    assert!(open.status.success());
    assert_eq!(text(&open.stdout), "");
    assert!(text(&open.stderr).contains("Flow error F1003 — Expected 'end repeat'"));
    // A mismatched closing marker is an error, not a continuation.
    let mismatch = run(FLOW, &["repl"], "If true\n  Say 1\nEnd while\nSay 2\n");
    assert_eq!(text(&mismatch.stdout), "2\n");
    assert!(text(&mismatch.stderr).contains("Flow error F1003 — Expected 'end if'"));
    // Halt ends the session.
    let halt = run(FLOW, &["repl"], "Say 1\nHalt\nSay 2\n");
    assert_eq!(text(&halt.stdout), "1\n");
    // Collections profile.
    let lists = run(
        FLOW,
        &["repl", "--collections"],
        "Set items to list of whole number (3, 1)\nAppend 2 to items\n:vars\n",
    );
    assert_eq!(text(&lists.stdout), "items = [3, 1, 2]\n");
    // The session shares one step budget across entries.
    let budget = run(
        FLOW,
        &["repl", "--budget", "3"],
        "Say 1\nSay 2\nSay 3\nSay 4\n",
    );
    assert!(
        text(&budget.stderr).contains("Step budget exhausted"),
        "{}",
        text(&budget.stderr)
    );
    let extra = run(FLOW, &["repl", "extra"], "");
    assert_eq!(extra.status.code(), Some(1));
}

/// (source, code, line, column)
const DIAGNOSTICS: &[(&str, u16, usize, usize)] = &[
    ("Say \"open\n", 1001, 1, 5),
    ("Say \"a\" b\n", 1002, 1, 9),
    ("If true\n  Say 1\n", 1003, 1, 1),
    ("Say 1\nEnd if\n", 1003, 2, 1),
    ("Set a to 1\n", 1004, 1, 5),
    ("Set age to 1\nAdd \"x\" to age\n", 2001, 2, 1),
    ("Say \"x\"\nSay total\n", 2002, 2, 5),
    ("Run nowhere\n", 2003, 1, 1),
    ("Break\n", 2004, 1, 1),
    ("Say 9223372036854775807 plus 1\n", 3001, 1, 25),
    ("Say 1\nSay 1 divided by 0\n", 3002, 2, 7),
    ("Say 1 divided by 3\n", 3004, 1, 7),
    ("Repeat 0 minus 1 times\nEnd repeat\n", 3005, 1, 10),
];

#[test]
fn diagnostics_report_stable_codes_and_exact_locations() {
    for (source, code, line, column) in DIAGNOSTICS {
        let path = file("diagnostic.flow", source);
        let output = run(FLOW, &["check", path.to_str().unwrap()], "");
        let output = if output.status.success() || code / 1000 == 3 {
            run(FLOW, &["run", path.to_str().unwrap()], "")
        } else {
            output
        };
        let err = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{source:?}: {err}");
        let mut lines = err.lines();
        assert!(
            lines
                .next()
                .unwrap()
                .starts_with(&format!("Flow error F{code} — ")),
            "{source:?}: {err}"
        );
        assert_eq!(
            lines.next().unwrap(),
            format!("{}:{line}:{column}", path.display()),
            "{source:?}: {err}"
        );
        let excerpt = source.lines().nth(line - 1).unwrap();
        assert_eq!(lines.next().unwrap(), format!("  {excerpt}"), "{source:?}");
    }
    // Invalid input and end of input carry the Ask location.
    let path = file(
        "ask.flow",
        "Say 1\nAsk \"Age?\" and save the answer as age as whole number\n",
    );
    let bad = run(FLOW, &["run", path.to_str().unwrap()], "abc\n");
    assert!(text(&bad.stderr).contains("Flow error F3006"));
    assert!(text(&bad.stderr).contains(&format!("{}:2:1", path.display())));
    let end = run(FLOW, &["run", path.to_str().unwrap()], "");
    assert!(text(&end.stderr).contains("Flow error F3007"));
    assert!(text(&end.stderr).contains(&format!("{}:2:1", path.display())));
    // Invalid UTF-8 reports a byte offset and scalar column.
    let path = file("utf8.flow", "");
    fs::write(&path, b"Say 1\nSay \"\xff\"\n").unwrap();
    let utf8 = run(FLOW, &["check", path.to_str().unwrap()], "");
    assert!(text(&utf8.stderr).starts_with("Flow error F1001 — Invalid UTF-8 at byte 11"));
    // Corrupt bytecode is F4001.
    let path = file("bad.flowb", "not an image");
    let bad = run(FLOW, &["check", path.to_str().unwrap()], "");
    assert!(
        text(&bad.stderr).contains("Flow error F4001"),
        "{}",
        text(&bad.stderr)
    );
}

fn bounded(name: &str, args: &[&str], limit: Duration) -> Output {
    let start = Instant::now();
    let output = run(FLOW, args, "");
    assert!(start.elapsed() < limit, "{name} took {:?}", start.elapsed());
    output
}

#[test]
fn large_inputs_stay_bounded_and_report_limits() {
    let limit = Duration::from_secs(120);
    // A large valid program: 60,000 statements.
    let mut big = String::from("Set total to 0\n");
    for _ in 0..60_000 {
        big.push_str("Increase total by 1\n");
    }
    big.push_str("Say total\n");
    let path = file("big.flow", &big);
    let ok = bounded(
        "big",
        &["run", path.to_str().unwrap(), "--budget", "10000000"],
        limit,
    );
    assert!(ok.status.success(), "{}", text(&ok.stderr));
    assert_eq!(text(&ok.stdout), "60000\n");

    // More than 250,000 tokens.
    let tokens = "Say 1 plus 1 plus 1 plus 1 plus 1 plus 1\n".repeat(40_000);
    let path = file("tokens.flow", &tokens);
    let many = bounded("tokens", &["check", path.to_str().unwrap()], limit);
    assert!(
        text(&many.stderr).contains("F3008"),
        "{}",
        text(&many.stderr)
    );

    // Source above 8 MiB.
    let path = file(
        "huge.flow",
        &"# comment line that pads the file\n".repeat(260_000),
    );
    let huge = bounded("huge", &["check", path.to_str().unwrap()], limit);
    assert_eq!(huge.status.code(), Some(1));
    assert!(text(&huge.stderr).contains("Source exceeds 8 MiB"));

    // Deeply nested blocks and expressions.
    let mut nested = String::new();
    for i in 0..200 {
        nested.push_str(&"    ".repeat(i));
        nested.push_str("If true\n");
    }
    for i in (0..200).rev() {
        nested.push_str(&"    ".repeat(i));
        nested.push_str("End if\n");
    }
    let path = file("nested.flow", &nested);
    let deep = bounded("nested", &["check", path.to_str().unwrap()], limit);
    assert_eq!(deep.status.code(), Some(1));
    assert!(
        text(&deep.stderr).contains("F3008"),
        "{}",
        text(&deep.stderr)
    );
    let expr = format!("Say {}1{}\n", "(".repeat(500), ")".repeat(500));
    let path = file("expr.flow", &expr);
    let deep = bounded("expr", &["check", path.to_str().unwrap()], limit);
    assert_eq!(deep.status.code(), Some(1));
    assert!(
        text(&deep.stderr).starts_with("Flow error F"),
        "{}",
        text(&deep.stderr)
    );
    let line = format!("Say {}\n", vec!["1"; 400].join(" plus "));
    let path = file("line.flow", &line);
    let long = bounded("line", &["check", path.to_str().unwrap()], limit);
    assert!(
        text(&long.stderr).contains("Too many tokens on one line"),
        "{}",
        text(&long.stderr)
    );

    // Runaway loops stop at the step budget.
    let path = file("loop.flow", "While true\nEnd while\n");
    let spin = bounded("loop", &["run", path.to_str().unwrap()], limit);
    assert!(text(&spin.stderr).contains("Step budget exhausted"));

    // Runaway recursion stops at the call limit.
    let path = file(
        "recurse.flow",
        "Define again\n    Run again\nEnd definition\nRun again\n",
    );
    let recurse = bounded("recurse", &["run", path.to_str().unwrap()], limit);
    assert_eq!(recurse.status.code(), Some(1));
    assert!(
        text(&recurse.stderr).contains("Call limit of 64 reached"),
        "{}",
        text(&recurse.stderr)
    );

    // Text doubling exceeds the cumulative text allowance or value bound.
    let path = file(
        "text.flow",
        "Set message to \"0123456789abcdef\"\nRepeat 40 times\n    Set message to message followed by message\nEnd repeat\nSay message\n",
    );
    let text_growth = bounded("text", &["run", path.to_str().unwrap()], limit);
    assert_eq!(text_growth.status.code(), Some(1));
    assert!(
        text(&text_growth.stderr).contains("F3008"),
        "{}",
        text(&text_growth.stderr)
    );

    // Large list growth is bounded by the element allowance.
    let path = file(
        "list.flow",
        "Set items to list of whole number (1)\nRepeat 2000000 times\n    Append 1 to items\nEnd repeat\n",
    );
    let lists = run(
        FLOW,
        &[
            "run",
            "--collections",
            path.to_str().unwrap(),
            "--budget",
            "100000000",
        ],
        "",
    );
    assert_eq!(lists.status.code(), Some(1));
    assert!(
        text(&lists.stderr).contains("F3008"),
        "{}",
        text(&lists.stderr)
    );

    // Output above 4 MiB.
    let path = file(
        "output.flow",
        &format!(
            "Set line to \"{}\"\nRepeat 100 times\n    Say line\nEnd repeat\n",
            "x".repeat(100_000)
        ),
    );
    let output = bounded("output", &["run", path.to_str().unwrap()], limit);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("Output exceeds 4 MiB"),
        "{}",
        text(&output.stderr)
    );

    // A long REPL session with many entries stays consistent.
    let mut session = String::from("Set total to 0\n");
    for _ in 0..2000 {
        session.push_str("Increase total by 1\n");
    }
    session.push_str(":vars\n");
    let repl = run(FLOW, &["repl"], &session);
    assert!(repl.status.success());
    assert_eq!(text(&repl.stdout), "total = 2000\n");
}
