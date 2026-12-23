use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
const FLOW: &str = env!("CARGO_BIN_EXE_flow");
fn case(source: impl AsRef<[u8]>, input: &str, expected: &str, code: u16) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "flow-{}-{}.flow",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&path, source.as_ref()).unwrap();
    let mut child = Command::new(FLOW)
        .arg("run")
        .arg(&path)
        .args(["--budget", "1000"])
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
    let result = child.wait_with_output().unwrap();
    let artifact = path.with_extension("flowb");
    let built = Command::new(FLOW).arg("build").arg(&path).output().unwrap();
    if built.status.success() {
        let mut vm = Command::new(env!("CARGO_BIN_EXE_flowvm"))
            .arg(&artifact)
            .args(["--budget", "1000"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        vm.stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let other = vm.wait_with_output().unwrap();
        assert_eq!(other.status, result.status);
        assert_eq!(other.stdout, result.stdout);
        let vm_error = String::from_utf8(other.stderr)
            .unwrap()
            .replace(artifact.to_str().unwrap(), path.to_str().unwrap());
        assert_eq!(
            vm_error.lines().take(2).collect::<Vec<_>>(),
            String::from_utf8_lossy(&result.stderr)
                .lines()
                .take(2)
                .collect::<Vec<_>>()
        );
        fs::remove_file(&artifact).unwrap();
    } else {
        assert_ne!(code, 0);
        assert_eq!(built.stderr, result.stderr);
        assert!(!artifact.exists());
    }
    fs::remove_file(&path).unwrap();
    let err = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(i32::from(code != 0)), "{err}");
    assert_eq!(result.stdout, expected.as_bytes(), "{err}");
    if code == 0 {
        assert!(err.is_empty())
    } else {
        assert!(err.starts_with(&format!("Flow error F{code} — ")), "{err}");
        if let Ok(src) = std::str::from_utf8(source.as_ref()) {
            let loc = err
                .lines()
                .nth(1)
                .unwrap()
                .strip_prefix(path.to_str().unwrap())
                .unwrap();
            let (line, column) = loc[1..].split_once(':').unwrap();
            let excerpt = src.lines().nth(line.parse::<usize>().unwrap() - 1).unwrap();
            assert!(column.parse::<usize>().unwrap() > 0);
            assert_eq!(err.lines().nth(2).unwrap(), format!("  {excerpt}"));
            if src == "Say \"🌿\" followed by missing" {
                assert_eq!(loc, ":1:21")
            }
        }
    }
}
#[test]
fn fixtures() {
    for path in fs::read_dir("examples").unwrap() {
        let path = path.unwrap().path();
        if !path.extension().is_some_and(|x| x == "flow") {
            continue;
        }
        if fs::read_to_string(&path)
            .map(|s| s.contains("\nExtern \"") || s.starts_with("Extern \""))
            .unwrap_or(false)
        {
            continue;
        }
        let expected = fs::read(format!(
            "tests/fixtures/{}.stdout",
            path.file_stem().unwrap().to_str().unwrap()
        ))
        .unwrap();
        for args in [vec!["check"], vec![], vec!["run"]] {
            let out = Command::new(FLOW).args(&args).arg(&path).output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty());
            assert_eq!(
                out.stdout,
                if args == ["check"] {
                    vec![]
                } else {
                    expected.clone()
                }
            )
        }
    }
    assert_eq!(
        Command::new(FLOW).arg("--version").output().unwrap().stdout,
        format!("Flow {}\n", env!("CARGO_PKG_VERSION")).as_bytes()
    )
}
#[test]
fn f01() {
    case("Say \"Hello, world!\"", "", "Hello, world!\n", 0)
}
#[test]
fn f02() {
    case(
        "Say \"Hi\"\nPrint \"Hi\"\nDisplay \"Hi\"\nShow \"Hi\"",
        "",
        "Hi\nHi\nHi\nHi\n",
        0,
    )
}
#[test]
fn f03() {
    case(
        "Set total to 100\nIncrease total by ten\nSay total",
        "",
        "110\n",
        0,
    )
}
#[test]
fn f04() {
    case(
        "Let total be 100\nAdd 10 to total\nSay total\nIncrement total by 10\nSay total",
        "",
        "110\n120\n",
        0,
    )
}
#[test]
fn f05() {
    case("Set total pay to 10\nSay TOTAL PAY", "", "10\n", 0)
}
#[test]
fn f06() {
    case("Say \"Keep # and .\" # comment", "", "Keep # and .\n", 0)
}
#[test]
fn f07() {
    case("Say 2 plus 3 multiplied by 4", "", "14\n", 0)
}
#[test]
fn f08() {
    case("Say (2 plus 3) multiplied by 4", "", "20\n", 0)
}
#[test]
fn f09() {
    case("Say 10 divided by 4", "", "2.5\n", 0)
}
#[test]
fn f10() {
    case("Say 1 divided by 3", "", "", 3004)
}
#[test]
fn f11() {
    case("Say 9223372036854775807 plus 1", "", "", 3001)
}
#[test]
fn f12() {
    case("Say 1 divided by 0", "", "", 3002)
}
#[test]
fn f13() {
    case("Say 9\nSet age to 28\nAdd \"5\" to age", "", "", 2001)
}
#[test]
fn f14() {
    case("Say missing variable", "", "", 2002)
}
#[test]
fn f15() {
    case("If false\nSet age to 9\nEnd if\nSay age", "", "", 2002)
}
#[test]
fn f16() {
    case("Repeat zero times\nSay \"no\"\nEnd repeat", "", "", 0)
}
#[test]
fn f17() {
    case(
        "Repeat three times\nSay \"yes\"\nEnd repeat",
        "",
        "yes\nyes\nyes\n",
        0,
    )
}
#[test]
fn f18() {
    case(
        "x is 0\nWhile true\nAdd 1 to x\nIf x exceeds 2\nStop repeating\nEnd if\nEnd while\nSay x",
        "",
        "3\n",
        0,
    )
}
#[test]
fn f19() {
    case("Say false and (1 divided by 0 is 0)", "", "false\n", 0)
}
#[test]
fn f20() {
    case(
        "Ask \"?\" and save the answer as age as whole number",
        "xyz\n",
        "?\n",
        3006,
    )
}
#[test]
fn f21() {
    case("Ask \"?\" and save the answer as age", "", "?\n", 3007)
}
#[test]
fn f22() {
    case("Define greet with person as text\n    Say \"Hello, \" followed by person\nEnd definition\n\nDefine calculate total with price as decimal and quantity as whole number returning decimal\n    Return price multiplied by quantity\nEnd definition\n\nRun greet with \"Lucas\"\nSet total to result of calculate total with (19.99, 3)\nSay total\n","","Hello, Lucas\n59.97\n",0)
}
#[test]
fn f23() {
    case("Define greet with person as text\n    Say \"Hello, \" followed by person\nEnd definition\n\nDefine calculate total with price as decimal and quantity as whole number returning decimal\n    Return price multiplied by quantity\nEnd definition\n\nRun greet with \"Lucas\"\nSet total to result of calculate total with (19.99, 3)\nSay total\nRun greet","","",2003)
}
#[test]
fn f24() {
    case(
        "Define test returning text\nIf true\nReturn \"ok\"\nEnd if\nEnd definition",
        "",
        "",
        2004,
    )
}
#[test]
fn f25() {
    case("If true", "", "", 1003)
}
#[test]
fn f26() {
    case("Increse balance by 10", "", "", 1002)
}
#[test]
fn f27() {
    case("While true\nEnd while", "", "", 3008)
}
#[test]
fn f28() {
    case("Read file \"secret\"", "", "", 1002)
}
#[test]
fn f29() {
    case("# comment", "", "", 0)
}
#[test]
fn f30() {
    case("SAY \"Case is Preserved\".", "", "Case is Preserved\n", 0)
}
#[test]
fn f31() {
    case("End repeat", "", "", 1003)
}
#[test]
fn f32() {
    case(
        "Provided that false\nSay 1\nElse if true\nSay 2\nOtherwise\nSay 3\nEnd if",
        "",
        "2\n",
        0,
    )
}
#[test]
fn f33() {
    case(
        "Loop 2 times 2 times\nSkip to next\nSay 9\nEnd repeat",
        "",
        "",
        0,
    )
}
#[test]
fn f34() {
    case(
        "Run recurse\nDefine recurse\nRun recurse\nEnd definition",
        "",
        "",
        3008,
    )
}
#[test]
fn f35() {
    case("Say 9223372036854.775807 plus 0.000001", "", "", 3001)
}
#[test]
fn f36() {
    case(
        "Say negative nine hundred ninety nine\nSay zero",
        "",
        "-999\n0\n",
        0,
    )
}
#[test]
fn f37() {
    case("Set price as decimal to 9223372036855", "", "", 3001)
}
#[test]
fn f38() {
    case("Set one to 2", "", "", 1004)
}
#[test]
fn f39() {
    case(
        "Define greet\nEnd definition\nDeclare GREET\nEnd definition",
        "",
        "",
        2003,
    )
}
#[test]
fn f40() {
    case("﻿Say \"🌿\"\r\nSay \"é\"", "", "🌿\né\n", 0)
}
#[test]
fn f41() {
    case(b"Say \"\xff\"", "", "", 1001)
}
#[test]
fn f42() {
    case("Say \"__import__\"\nSay 1; halt", "", "", 1001)
}
#[test]
fn f43() {
    case("Say \"bad\\q\"", "", "", 1001)
}
#[test]
fn f44() {
    case(
        "Say \"before\"\nSay 3 divided by 0\nSay \"after\"",
        "",
        "before\n",
        3002,
    )
}
#[test]
fn f45() {
    case("Say 1 is 1 is true", "", "", 1002)
}
#[test]
fn f46() {
    case("Break", "", "", 2004)
}
#[test]
fn f47() {
    case("Repeat -1 times\nEnd repeat", "", "", 3005)
}
#[test]
fn f48() {
    case("Make cost equal to 12.5\nMultiply cost by 2\nDivide cost by 4\nReduce cost by 1\nSubtract 2 from cost\nSay cost","","3.25\n",0)
}
#[test]
fn f49() {
    case("Assign 1 added to 2 to total\nSay total", "", "3\n", 0)
}
#[test]
fn f50() {
    case("Say result of factorial with (5)\nDefine factorial with x as whole number returning whole number\nIf x is zero\nReturn 1\nEnd if\nGive back x times result of factorial with (x minus 1)\nEnd definition","","120\n",0)
}
#[test]
fn f51() {
    case(
        "Say 0.1 times 0.1\nSay -9223372036854.775808",
        "",
        "0.01\n-9223372036854.775808\n",
        0,
    )
}
#[test]
fn f52() {
    case("Say \"🌿\" followed by missing", "", "", 2002)
}
#[test]
fn f53() {
    case("Say not false or true and false", "", "true\n", 0)
}
#[test]
fn f54() {
    case("Say \"a\\nb\"\nSay nothing", "", "a\nb\nnothing\n", 0)
}
#[test]
fn f55() {
    case(
        "Ask \"?\" and save the answer as age as boolean\nSay age",
        " TRUE \n",
        "?\ntrue\n",
        0,
    )
}
#[test]
fn f56() {
    case("Set x to 1\nDivide x by 2", "", "", 2001)
}
#[test]
fn f57() {
    case("If true\nx is 1\nElse\nx is \"hi\"\nEnd if", "", "", 2001)
}
#[test]
fn f58() {
    case("Say 1\nHalt\nSay 2", "", "1\n", 0)
}
#[test]
fn f59() {
    case(
        "Set x to 1\nRun greet\nDefine greet\nSay x\nEnd definition",
        "",
        "",
        2002,
    )
}
#[test]
fn f60() {
    case("Say 1\nSay 9223372036854775808", "", "", 3001)
}
#[test]
fn all_comparisons() {
    for phrase in [
        "is",
        "equals",
        "is equal to",
        "is the same as",
        "is at least",
        "is no less than",
        "is at most",
        "is no more than",
    ] {
        case(format!("Say 2 {phrase} 2.0"), "", "true\n", 0)
    }
    for phrase in [
        "is not",
        "does not equal",
        "is not equal to",
        "is greater than",
        "is more than",
        "exceeds",
    ] {
        case(format!("Say 3 {phrase} 2"), "", "true\n", 0)
    }
    for phrase in ["is less than", "is below"] {
        case(format!("Say 2 {phrase} 3"), "", "true\n", 0)
    }
}
#[test]
fn alternate_statements() {
    case("Declare greet with who as text\nPrint who\nGive back\nEnd definition\nExecute greet with \"Hello\"\nPerform greet with \"Flow\"\nEnd program\nSay 0","","Hello\nFlow\n",0);
    case(
        "Prompt \"Cost?\" and save the answer as cost as decimal\nDecrease cost by 1\nSay cost",
        " 12.500000\r\n",
        "Cost?\n11.5\n",
        0,
    );
    case(
        "If false\nSay 1\nOtherwise if true\nSay 2\nEnd if",
        "",
        "2\n",
        0,
    );
    case(
        "Repeat 2 times\nLoop 3 times\nBreak\nEnd repeat\nSay 4\nContinue\nSay 5\nEnd repeat",
        "",
        "4\n4\n",
        0,
    );
}
#[test]
fn exact_numeric_boundaries() {
    for (source, want) in [
        ("9223372036854775807 times 0.000001", "9223372036854.775807"),
        (
            "-9223372036854775808 divided by 1000000",
            "-9223372036854.775808",
        ),
        (
            "9223372036854775807 is greater than 9223372036854.775807",
            "true",
        ),
        ("0.000001 divided by 0.000001", "1"),
        ("12 minus 3 minus 2", "7"),
        ("negative zero", "0"),
    ] {
        case(format!("Say {source}"), "", &format!("{want}\n"), 0)
    }
    for (source, code) in [
        ("0.000001 times 0.000001", 3004),
        ("1.0000001", 1001),
        ("9223372036854.775808", 3001),
        ("-9223372036854775808 minus 1", 3001),
        ("9223372036854775807 divided by 0.000001", 3001),
    ] {
        case(format!("Say {source}"), "", "", code)
    }
}
#[test]
fn flow_analysis() {
    case("If true\nx is 4\nElse\nx is 0\nEnd if\nSay x", "", "4\n", 0);
    case("Repeat 1 times\nx is 1\nEnd repeat\nSay x", "", "", 2002);
    case(
        "Set count to 2\nRepeat count times\nIncrease count by 1\nEnd repeat\nSay count",
        "",
        "4\n",
        0,
    );
    case("Say result of widen with (2)\nDefine widen with x as decimal returning decimal\nDivide x by 4\nReturn x\nEnd definition","","0.5\n",0);
    case(
        "Define test returning decimal\nReturn 1\nEnd definition\nRun test",
        "",
        "",
        2003,
    );
    case("Define test\nBreak\nEnd definition", "", "", 2004);
    case("Return 1", "", "", 2004);
    case("Say true or result of bad\nDefine bad returning boolean\nSay 9\nReturn false\nEnd definition","","true\n",0);
}
#[test]
fn malformed() {
    for (src, code) in [
        ("Say", 1002),
        ("If true\nEnd while", 1003),
        ("Say 1 plus", 1002),
        ("If true\nElse\nElse\nEnd if", 1003),
        ("Ask \"x\" and save the answer as x as nothing", 2001),
        ("Say \"abc", 1001),
        ("Say true and 1", 2001),
        ("Say one hundred and five", 2001),
        ("Say hundred", 1002),
        ("Say 1 2", 1002),
        ("Say 1..", 1002),
        ("Say \"abc\" is 1", 2001),
        ("Assign to x", 1002),
        ("Repeat times\nEnd repeat", 1002),
        ("Say true is below false", 2001),
        ("Say 1\nDefine broken\nSay unknown\nEnd definition", 2002),
    ] {
        case(src, "", "", code)
    }
}
#[test]
fn invalid_utf8_location() {
    let path = std::env::temp_dir().join(format!("flow-invalid-{}.flow", std::process::id()));
    let mut bytes = "Say 1\nSay \"🌿".as_bytes().to_vec();
    bytes.push(255);
    fs::write(&path, bytes).unwrap();
    let out = Command::new(FLOW).arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().ends_with(":2:7\n"));
    fs::write(&path, vec![b' '; 8 * 1024 * 1024 + 1]).unwrap();
    let out = Command::new(FLOW).arg(&path).output().unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.starts_with(b"Flow error F3008"));
}

#[test]
fn bytecode_commands_and_corrupt_artifacts() {
    let path = std::env::temp_dir().join(format!("flow-image-{}.flowb", std::process::id()));
    let out = Command::new(FLOW)
        .args(["build", "examples/functions.flow", "-o"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(out.status.success());
    for op in ["check", "disassemble", "run"] {
        let r = Command::new(FLOW).arg(op).arg(&path).output().unwrap();
        assert!(r.status.success() && r.stderr.is_empty());
        match op {
            "check" => assert!(r.stdout.is_empty()),
            "disassemble" => assert!(String::from_utf8(r.stdout)
                .unwrap()
                .contains("CALL calculate total")),
            _ => assert_eq!(r.stdout, include_bytes!("fixtures/functions.stdout")),
        }
    }
    let mut data = fs::read(&path).unwrap();
    data.push(0);
    fs::write(&path, data).unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_flowvm"))
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        !r.status.success() && r.stdout.is_empty() && r.stderr.starts_with(b"Flow error F4001")
    );
    fs::remove_file(path).unwrap()
}

#[test]
fn linux_reference_images_execute_and_rebuild_identically() {
    for (name, src, expected) in [
        (
            "functions",
            "examples/functions.flow",
            "Hello, Lucas\n59.97\n",
        ),
        (
            "scalars",
            "tests/images/scalars.flow",
            "🌿nothing\n2.5\ntrue\n10\ntrue\ntrue\ntrue\ntrue\n-9223372036854775808\n-0.000001\n",
        ),
        (
            "lists",
            "tests/images/lists.flow",
            "7\n1\nFlow\nfalse\nnothing\n",
        ),
        ("names", "profiles/collections/names.flow", "3\n2\nLee\n"),
    ] {
        let hex = fs::read_to_string(format!("tests/images/{name}.hex")).unwrap();
        assert_eq!(hex.trim().len() % 2, 0);
        let bytes: Vec<u8> = hex
            .trim()
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let image =
            std::env::temp_dir().join(format!("flow-portable-{}-{name}.flowb", std::process::id()));
        fs::write(&image, &bytes).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_flowvm"))
            .arg(&image)
            .output()
            .unwrap();
        assert!(result.status.success() && result.stderr.is_empty());
        assert_eq!(result.stdout, expected.as_bytes());
        fs::remove_file(&image).unwrap();
        let mut cmd = Command::new(FLOW);
        if matches!(name, "names" | "lists") {
            cmd.arg("--collections");
        }
        assert!(cmd
            .args(["build", src, "-o"])
            .arg(&image)
            .status()
            .unwrap()
            .success());
        assert_eq!(fs::read(&image).unwrap(), bytes);
        fs::remove_file(image).unwrap();
    }
}

#[test]
fn format_does_not_execute_or_overwrite() {
    let file = std::env::temp_dir().join(format!("flow-format-{}.flow", std::process::id()));
    let src = "\u{feff}DISPLAY 1 divided by 0.\r\n";
    fs::write(&file, src).unwrap();
    let r = Command::new(FLOW)
        .arg("format")
        .arg(&file)
        .output()
        .unwrap();
    assert!(r.status.success() && r.stderr.is_empty());
    assert_eq!(r.stdout, "\u{feff}Say 1 divided by 0.\r\n".as_bytes());
    assert_eq!(fs::read_to_string(&file).unwrap(), src);
    fs::remove_file(file).unwrap()
}

#[test]
fn debugger_input_is_separate_from_commands() {
    let file = std::env::temp_dir().join(format!("debug-flow-{}.flow", std::process::id()));
    fs::write(
        &file,
        "Ask \"Name?\" and save the answer as person\nSay person",
    )
    .unwrap();
    let mut child = Command::new(FLOW)
        .arg("debug")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"go 2\nstep\nnext\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"Name?\nstep\n");
    let trace = String::from_utf8(output.stderr).unwrap();
    assert!(trace.contains("@input\n"));
    assert!(trace.contains("@stop\tbreakpoint"));
    assert!(trace.contains("@local\tperson\tText\t\"step\""));
    fs::remove_file(file).unwrap()
}

#[test]
fn debugger_reports_only_statement_lines_in_source_order() {
    for (file, lines) in [
        ("balance", "1 2 4 5 7"),
        ("repetition", "1 2"),
        ("functions", "2 6 9 10 11"),
    ] {
        let output = Command::new(FLOW)
            .args(["debug", &format!("examples/{file}.flow")])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        let trace = String::from_utf8(output.stderr).unwrap();
        assert_eq!(trace.lines().next().unwrap(), format!("@lines\t{lines}"));
    }
}
