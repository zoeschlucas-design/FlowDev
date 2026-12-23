use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

const FLOW: &str = env!("CARGO_BIN_EXE_flow");
const FLOWVM: &str = env!("CARGO_BIN_EXE_flowvm");

fn temp_flow(source: &str) -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "flow-p2b-{}-{}.flow",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&path, source).unwrap();
    path
}

fn run_and_verify_parity(source: &str, collections: bool, expected_stdout: &str) {
    let path = temp_flow(source);
    let mut run_cmd = Command::new(FLOW);
    run_cmd.arg("run").arg(&path).args(["--budget", "200000"]);
    if collections {
        run_cmd.arg("--collections");
    }
    let run_out = run_cmd.output().unwrap();
    assert!(
        run_out.status.success(),
        "flow run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert_eq!(String::from_utf8(run_out.stdout).unwrap(), expected_stdout);

    // Build .flowb and run via flowvm to verify bytecode parity
    let artifact = path.with_extension("flowb");
    let mut build_cmd = Command::new(FLOW);
    build_cmd.arg("build").arg(&path).arg("-o").arg(&artifact);
    if collections {
        build_cmd.arg("--collections");
    }
    let build_out = build_cmd.output().unwrap();
    assert!(
        build_out.status.success(),
        "flow build failed:\nstderr: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );
    let vm_out = Command::new(FLOWVM)
        .arg(&artifact)
        .args(["--budget", "200000"])
        .output()
        .unwrap();
    assert!(
        vm_out.status.success(),
        "flowvm failed:\nstderr: {}",
        String::from_utf8_lossy(&vm_out.stderr)
    );
    assert_eq!(String::from_utf8(vm_out.stdout).unwrap(), expected_stdout);

    // Verify flow disassemble succeeds on the v3 image
    let dis_out = Command::new(FLOW)
        .arg("disassemble")
        .arg(&artifact)
        .output()
        .unwrap();
    assert!(
        dis_out.status.success(),
        "flow disassemble failed:\nstderr: {}",
        String::from_utf8_lossy(&dis_out.stderr)
    );

    // Verify flow format round-trip and idempotency
    let mut fmt_cmd = Command::new(FLOW);
    fmt_cmd.arg("format").arg(&path);
    if collections {
        fmt_cmd.arg("--collections");
    }
    let fmt_out = fmt_cmd.output().unwrap();
    assert!(
        fmt_out.status.success(),
        "flow format failed:\nstderr: {}",
        String::from_utf8_lossy(&fmt_out.stderr)
    );
    let formatted = String::from_utf8(fmt_out.stdout).unwrap();
    let fmt_path = temp_flow(&formatted);
    let mut fmt2_cmd = Command::new(FLOW);
    fmt2_cmd.arg("format").arg(&fmt_path);
    if collections {
        fmt2_cmd.arg("--collections");
    }
    let fmt2_out = fmt2_cmd.output().unwrap();
    assert!(
        fmt2_out.status.success(),
        "second flow format failed:\nstderr: {}",
        String::from_utf8_lossy(&fmt2_out.stderr)
    );
    assert_eq!(String::from_utf8(fmt2_out.stdout).unwrap(), formatted);

    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(&artifact);
    let _ = fs::remove_file(&fmt_path);
}

fn expect_error(source: &str, collections: bool, expected_code: u16) {
    let path = temp_flow(source);
    let mut cmd = Command::new(FLOW);
    cmd.arg("run").arg(&path).args(["--budget", "200000"]);
    if collections {
        cmd.arg("--collections");
    }
    let out = cmd.output().unwrap();
    assert!(
        !out.status.success(),
        "expected F{expected_code}, but program succeeded with stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let tag = format!("Flow error F{expected_code}");
    assert!(
        stderr.contains(&tag),
        "expected {tag} in stderr, got:\n{stderr}"
    );
    let _ = fs::remove_file(&path);
}

#[test]
fn records_create_read_update_value_semantics_and_functions() {
    let src = r#"Define record Point
    x is a whole number
    y is a whole number
End record

Define record Rect
    origin is a Point
    width is a decimal
End record

Define translate with p as Point, dx as whole number, dy as whole number returning Point
    Set field x of p to field x of p plus dx
    Set field y of p to field y of p plus dy
    Return p
End definition

Set p to new Point (y is 4, x is 3)
Set copy to p
Set field x of copy to 99
Say field x of p
Say field x of copy
Set moved to result of translate with (p, 5, 6)
Say moved
Say p is new Point (x is 3, y is 4)
Say p is not moved
Set r to new Rect (origin is moved, width is 12)
Say field x of field origin of r
Say field width of r
"#;
    run_and_verify_parity(src, false, "3\n99\npoint(x: 8, y: 10)\ntrue\ntrue\n8\n12\n");
}

#[test]
fn record_diagnostics() {
    expect_error(
        "Define record Point\n    x is a whole number\nEnd record\nSet p to new Point (x is \"nope\")\n",
        false,
        2001,
    );
    expect_error(
        "Define record Point\n    x is a whole number\n    y is a whole number\nEnd record\nSet p to new Point (x is 1)\n",
        false,
        2003,
    );
    expect_error(
        "Define record Point\n    x is a whole number\nEnd record\nSet p to new Point (x is 1)\nSay field z of p\n",
        false,
        2003,
    );
    expect_error(
        "Define record Point\n    x is a whole number\nEnd record\nSet p to new Point (x is 1)\nSet field x of p to true\n",
        false,
        2001,
    );
    expect_error(
        "Define record Node\n    child is a Node\nEnd record\n",
        false,
        2001,
    );
}

#[test]
fn enums_equality_match_exhaustiveness_and_functions() {
    let src = r#"Define choice Status
    Pending
    Active
    Closed
End choice

Define describe with s as Status returning text
    Match s
        When Pending
            Set label to "waiting"
        When Active
            Set label to "running"
        When Closed
            Set label to "done"
    End match
    Return label
End definition

Set s1 to choice Status of Pending
Set s2 to choice Status of Active
Say s1
Say s1 is choice Status of Pending
Say s1 is not s2
Say result of describe with (s1)
Say result of describe with (s2)
Say result of describe with (choice Status of Closed)

Match s2
    When Pending
        Say "p"
    Otherwise
        Say "not pending"
End match
"#;
    run_and_verify_parity(
        src,
        false,
        "pending\ntrue\ntrue\nwaiting\nrunning\ndone\nnot pending\n",
    );
}

#[test]
fn enum_diagnostics() {
    expect_error(
        "Define choice Status\n    Pending\n    Active\nEnd choice\nSet s to choice Status of Cancelled\n",
        false,
        2003,
    );
    expect_error(
        "Define choice Status\n    Pending\nEnd choice\nSet s to choice Status of Pending\nMatch s\n    When Missing\n        Say 1\nEnd match\n",
        false,
        2003,
    );
    expect_error(
        "Define choice Status\n    Pending\nEnd choice\nSet s to choice Status of Pending\nMatch s\n    When Pending\n        Say 1\n    When Pending\n        Say 2\nEnd match\n",
        false,
        2003,
    );
    expect_error(
        "Define choice Status\n    Pending\n    Active\nEnd choice\nSet s to choice Status of Pending\nMatch s\n    When Pending\n        Set x to 1\nEnd match\nSay x\n",
        false,
        2002,
    );
}

#[test]
fn maps_crud_ordering_copy_on_write_and_enum_keys() {
    let src = r#"Define choice Role
    Admin
    Guest
End choice

Set scores to map of text to whole number ("Jo" to 20, "Ada" to 10)
Set backup to scores
Set entry "Lee" of scores to 30
Set entry "Ada" of scores to 15
Say entry "Ada" of scores
Say entry "Ada" of backup
Say has entry "Lee" of scores
Say has entry "Lee" of backup
Say count of scores
Say count of backup
Say scores
Remove entry "Jo" from scores
Say count of scores
Say has entry "Jo" of scores
Say scores

Set perms to map of Role to boolean ()
Set entry choice Role of Admin of perms to true
Set entry choice Role of Guest of perms to false
Say entry choice Role of Admin of perms
Say count of perms
"#;
    run_and_verify_parity(
        src,
        false,
        "15\n10\ntrue\nfalse\n3\n2\n{Ada: 15, Jo: 20, Lee: 30}\n2\nfalse\n{Ada: 15, Lee: 30}\ntrue\n2\n",
    );
}

#[test]
fn map_diagnostics_and_bounds() {
    expect_error(
        "Set m to map of text to whole number (\"a\" to 1)\nSay entry \"b\" of m\n",
        false,
        3010,
    );
    expect_error(
        "Define record P\n    x is a whole number\nEnd record\nSet m to map of P to whole number ()\n",
        false,
        2001,
    );
    expect_error(
        "Set m to map of text to whole number ()\nSet entry \"a\" of m to \"bad\"\n",
        false,
        2001,
    );
}

#[test]
fn nested_lists_and_lists_of_records_and_maps() {
    let src = r#"Define record Entry
    name is text
    qty is a whole number
End record

Set r1 to list of whole number (1, 2, 3)
Set r2 to list of whole number (4, 5)
Set grid to list of list of whole number (r1, r2)
Say length of grid
Say length of item 1 of grid
Say length of item 2 of grid
Say item 3 of item 1 of grid
Say item 2 of item 2 of grid

Set sum to 0
Set row idx to 1
While row idx is at most length of grid
    Set row to item row idx of grid
    Set col idx to 1
    While col idx is at most length of row
        Add item col idx of row to sum
        Add 1 to col idx
    End while
    Add 1 to row idx
End while
Say sum

Set inv to list of Entry (new Entry (name is "bolt", qty is 4), new Entry (name is "nut", qty is 6))
Say field name of item 1 of inv
Say field qty of item 2 of inv

Set m1 to map of text to whole number ("a" to 7)
Set maps to list of map of text to whole number (m1)
Say entry "a" of item 1 of maps
"#;
    run_and_verify_parity(src, true, "2\n3\n2\n3\n5\n15\nbolt\n6\n7\n");
}

#[test]
fn structured_errors_try_catch_fail_runtime_nested_and_functions() {
    let src = r#"Define validate with n as whole number returning whole number
    If n is less than 0
        Fail with code "E_NEG" and message "Negative value not allowed"
    End if
    Return n multiplied by 2
End definition

Try
    Set out to result of validate with (5)
On error as err
    Set out to 0
End try
Say out

Try
    Set v to result of validate with (-3)
    Say v
On error as err
    Say field code of err
    Say field message of err
    Say err
End try

Try
    Set q to 10 divided by 0
    Say q
On error as div err
    Say field code of div err
    Say field message of div err
End try

Try
    Set m to map of text to whole number ()
    Say entry "missing" of m
On error as map err
    Say field code of map err
End try

Try
    Try
        Fail with code "E_INNER" and message "inner boom"
    On error as inner
        Say field code of inner
        Fail with code "E_OUTER" and message field message of inner
    End try
On error as outer
    Say field code of outer
    Say field message of outer
End try
"#;
    run_and_verify_parity(
        src,
        false,
        "10\nE_NEG\nNegative value not allowed\nE_NEG: Negative value not allowed\nF3002\nDivision by zero\nF3010\nE_INNER\nE_OUTER\ninner boom\n",
    );
}

#[test]
fn structured_error_diagnostics_and_safety() {
    expect_error(
        "Fail with code \"E_BOOM\" and message \"something failed\"\n",
        false,
        3011,
    );
    expect_error("Fail with code 42 and message \"bad\"\n", false, 2001);
    expect_error(
        "Try\n    Set x to 1\nOn error as err\n    Say field code of err\nEnd try\nSay x\n",
        false,
        2002,
    );
    expect_error(
        "Try\n    Say 1\nOn error as err\n    Say field unknown of err\nEnd try\n",
        false,
        2003,
    );
    expect_error(
        "Try\n    Set s to \"x\"\n    Repeat 25 times\n        Set s to s followed by s\n    End repeat\nOn error as err\n    Say \"should not catch\"\nEnd try\n",
        false,
        3008,
    );
}

#[test]
fn try_catches_list_bounds_and_map_budget_enforced() {
    let src = r#"Try
    Set xs to list of text ("only")
    Say item 5 of xs
On error as err
    Say field code of err
End try
"#;
    run_and_verify_parity(src, true, "F3009\n");

    // Exhaust map copy-on-write element budget (1,000,000 slots)
    expect_error(
        "Set m to map of whole number to whole number ()\nSet i to 1\nRepeat 1500 times\n    Set copy to m\n    Set entry i of m to i\n    Add 1 to i\nEnd repeat\n",
        false,
        3008,
    );
}
