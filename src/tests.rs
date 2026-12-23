use super::*;
#[test]
fn spans_and_original_spelling() {
    let lines = lexer::lex("\tSaY \"🌿 #\" followed BY Total\tPay. # ignored\r\n").unwrap();
    let l = &lines[0];
    assert_eq!(l[0].raw, "SaY");
    assert_eq!(l[0].key, "say");
    assert_eq!(l[1].text.as_deref(), Some("🌿 #"));
    assert_eq!(l[2].p.col, 12);
    assert_eq!(l[4].raw, "Total");
    assert_eq!(l[5].p.line, 1);
}
#[test]
fn registry_integrity() {
    let v = vocabulary::registry();
    assert_eq!(v.numbers.len(), 1000);
    for row in include_str!("../vocabulary/fsv.tsv").lines().skip(1) {
        let f: Vec<_> = row.split('\t').collect();
        for idx in [0, 1, 3, 4] {
            assert!(!f[idx].is_empty())
        }
        assert_eq!(f[5], "0.1")
    }
    for (s, n) in &v.numbers {
        let typed = compile(&format!("Say {s}")).unwrap().into_program();
        let Stmt::Say(e) = &typed.body[0].1 else {
            panic!()
        };
        assert!(matches!(e.kind,Kind::Lit(Value::Whole(x)) if x==*n))
    }
}
#[test]
fn canonical_tree() {
    for prefix in ["say", "print", "display", "show"] {
        let program = compile(&format!("{prefix} 1 added to 2 times 3"))
            .unwrap()
            .into_program();
        let Stmt::Say(e) = &program.body[0].1 else {
            panic!()
        };
        assert_eq!(e.ty, Some(Ty::Whole));
        let Kind::Apply(Op::Plus, args) = &e.kind else {
            panic!()
        };
        assert!(matches!(args[1].kind, Kind::Apply(Op::Times, _)));
    }
    for line in [
        "Set x to 1",
        "Let x be 1",
        "Assign 1 to x",
        "Make x equal to 1",
        "x is 1",
    ] {
        let program = compile(line).unwrap().into_program();
        assert!(matches!(&program.body[0].1,Stmt::Set(n,Some(Ty::Whole),_) if n=="x"))
    }
}
#[test]
#[ignore = "manual release benchmark"]
fn benchmark() {
    use std::time::Instant;
    let source = format!("total is 0\n{}", "Add 1 to total\n".repeat(10000));
    let _ = compile("Say 0").unwrap();
    let mut results = vec![];
    for _ in 0..11 {
        let start = Instant::now();
        let typed = compile(&source).unwrap();
        results.push(start.elapsed());
        drop(typed)
    }
    results.sort();
    println!("compile 10001 statements median {:?}", results[5]);
    results.clear();
    for _ in 0..11 {
        let typed =
            compile("total is 0\nRepeat 100000 times\nAdd 1 to total\nEnd repeat\nSay total")
                .unwrap();
        let mut out = vec![];
        let start = Instant::now();
        runtime::run(typed, io::empty(), &mut out, 1000000).unwrap();
        results.push(start.elapsed());
        assert_eq!(out, b"100000\n");
    }
    results.sort();
    println!("run 100000 increments median {:?}", results[5]);
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        println!("{:?}", status.lines().find(|s| s.starts_with("VmHWM:")))
    }
}
#[test]
fn resource_failures_are_flow_errors() {
    for src in [
        format!("Say {}1{}", "(".repeat(65), ")".repeat(65)),
        format!("Say {}1", "1 plus ".repeat(140)),
        format!("{}{}", "If true\n".repeat(65), "End if\n".repeat(65)),
    ] {
        assert!(matches!(compile(&src), Err(Error(_, 3008, _))))
    }
    for src in [
"s is \"x\"\nRepeat 21 times\nSet s to s followed by s\nEnd repeat",
"s is \"x\"\nRepeat 20 times\nSet s to s followed by s\nEnd repeat\nRepeat 65 times\nSet s to s followed by \"\"\nEnd repeat",
"s is \"x\"\nRepeat 20 times\nSet s to s followed by s\nEnd repeat\nRepeat 5 times\nSay s\nEnd repeat"
]{
let typed=compile(src).unwrap();
assert!(matches!(runtime::run(typed,io::empty(),io::sink(),10000),Err(Error(_,3008,_))))
}
}
#[test]
fn diagnostic_window_includes_offending_token() {
    let line = format!("{}bad", " ".repeat(500));
    let msg = Pos {
        file: 0,
        line: 1,
        col: 501,
    }
    .err(1002, "Invalid")
    .render("test.flow", &line);
    assert!(msg.ends_with("bad") && msg.len() < 200);
}

#[test]
fn editor_check_never_executes_and_keeps_scopes() {
    let mut out = Vec::new();
    let src="Say \"not executed\"\nSet total pay to 1\nDefine greet with total pay as text\nSay total pay\nEnd definition\nRun greet with 1";
    editor::inspect(false, src.as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(!text.contains("not executed"));
    assert!(text.contains("variable\t0\ttotal pay"));
    assert!(text.contains("variable\t3\ttotal pay"));
    assert!(text.contains("call\t0\tgreet"));
    assert!(text.contains("E\t6\t16\t2001"));
}

#[test]
fn bytecode_structure_and_verification() {
    let image = bytecode::encode(compile("Say 1").unwrap());
    assert_eq!(image, bytecode::encode(compile("Say 1").unwrap()));
    for end in 0..image.len() {
        assert!(bytecode::decode(&image[..end], false).is_err())
    }
    for (idx, b) in [(5, 255), (7, 9), (12, 255), (16, 0), (24, 255), (33, 254)] {
        let mut bad = image.clone();
        bad[idx] = b;
        assert!(bytecode::decode(&bad, false).is_err())
    }
    let mut bad = bytecode::encode(compile("Halt").unwrap());
    bad[24] = 41;
    assert!(bytecode::decode(&bad, false).is_err());
    let mut bad = bytecode::encode(compile("Say true").unwrap());
    bad[33] = 7;
    assert!(bytecode::decode(&bad, false).is_err());
    for source in [
        include_str!("../examples/functions.flow"),
        include_str!("../examples/balance.flow"),
        "If true\nSay 1\nElse\nSay 2\nEnd if",
    ] {
        let bytes = bytecode::encode(compile(source).unwrap());
        let (typed, _) = bytecode::decode(&bytes, false).unwrap();
        assert_eq!(bytecode::encode(typed), bytes);
        for i in 0..bytes.len() {
            let mut mutated = bytes.clone();
            mutated[i] ^= 0xff;
            let _ = bytecode::decode(&mutated, false);
        }
    }
}
#[test]
#[ignore = "manual release benchmark"]
fn bytecode_benchmark() {
    use std::time::Instant;
    let src = format!("total is 0\n{}", "Add 1 to total\n".repeat(10000));
    let small = bytecode::encode(
        compile("total is 0\nRepeat 100000 times\nAdd 1 to total\nEnd repeat\nSay total").unwrap(),
    );
    let (mut encode, mut decode, mut run) = (vec![], vec![], vec![]);
    for _ in 0..11 {
        let typed = compile(&src).unwrap();
        let t = Instant::now();
        let image = bytecode::encode(typed);
        encode.push(t.elapsed());
        let t = Instant::now();
        let (typed, _) = bytecode::decode(&image, false).unwrap();
        decode.push(t.elapsed());
        drop(typed);
        let (typed, _) = bytecode::decode(&small, false).unwrap();
        let mut out = vec![];
        let t = Instant::now();
        runtime::run(typed, io::empty(), &mut out, 1000000).unwrap();
        run.push(t.elapsed());
        assert_eq!(out, b"100000\n");
    }
    encode.sort();
    decode.sort();
    run.sort();
    println!(
        "FlowB median encode {:?}, verify/load {:?}, run {:?}",
        encode[5], decode[5], run[5]
    )
}
#[test]
fn collections_profile() {
    for (source,stdout) in [
 (include_str!("../profiles/collections/names.flow"),"3\n2\nLee\n"),
 ("Set prices as list of decimal to list of decimal ()\nAppend 3 to prices\nAppend 4.5 to prices\nSay item 1 plus 1 of prices","4.5\n"),
 ("Define extend with xs as list of text returning list of text\nAppend \"b\" to xs\nReturn xs\nEnd definition\nxs is list of text (\"a\")\nys is result of extend with (xs)\nSay length of xs\nSay item 2 of ys","1\nb\n"),
 ("flags is list of boolean (true,false)\nIf item 1 of flags\nSay item 2 of flags\nEnd if","false\n"),
 ("xs is list of nothing (nothing)\nSay item 1 of xs","nothing\n")
 ]{
 let typed=compile_profile(source,true).unwrap();
 let image=bytecode::encode(compile_profile(source,true).unwrap());
 assert_eq!(image[5],2);
 let (loaded,_)=bytecode::decode(&image,true).unwrap();
 for t in [typed,loaded]{
 let mut out=vec![];runtime::run(t,io::empty(),&mut out,1000).unwrap();assert_eq!(out,stdout.as_bytes())
 }
 let mut old=image;old[5]=1;assert!(bytecode::decode(&old,false).is_err())
 }
    assert!(compile("Set item to 3\nSet list to item\nSay list").is_ok());
    assert!(compile(include_str!("../profiles/collections/names.flow")).is_err())
}
#[test]
fn collection_errors() {
    for source in [
        "xs is list of text (1)",
        "xs is list of boolean ()\nAppend 1 to xs",
        "xs is list of text ()\nSay item 1.0 of xs",
        "xs is 1\nSay length of xs",
        "xs is list of text ()\nSay xs",
        "xs is list of text ()\nSay xs followed by 1",
        "xs is list of text ()\nSay xs is xs",
        "Ask \"?\" and save the answer as xs as list of text",
    ] {
        assert!(
            matches!(compile_profile(source, true), Err(Error(_, 2001, _))),
            "{source}"
        )
    }
    for n in ["0", "1", "-9223372036854775808", "9223372036854775807"] {
        let src = format!("xs is list of text ()\nSay item {n} of xs");
        let typed = compile_profile(&src, true).unwrap();
        assert!(matches!(
            runtime::run(typed, io::empty(), io::sink(), 100),
            Err(Error(_, 3009, _))
        ))
    }
    let typed = compile_profile(
        "xs is list of decimal ()\nAppend 9223372036854775807 to xs",
        true,
    )
    .unwrap();
    assert!(matches!(
        runtime::run(typed, io::empty(), io::sink(), 100),
        Err(Error(_, 3001, _))
    ));
}
#[test]
#[ignore = "manual release benchmark"]
fn list_benchmark() {
    let mut samples = Vec::new();
    for _ in 0..11 {
        let p=compile_profile("xs is list of whole number ()\nRepeat 100000 times\nAppend 1 to xs\nEnd repeat\nSay length of xs",true).unwrap();
        let start = std::time::Instant::now();
        let mut out = vec![];
        runtime::run(p, io::empty(), &mut out, 1000000).unwrap();
        samples.push(start.elapsed());
        assert_eq!(out, b"100000\n")
    }
    samples.sort();
    println!("100000 list appends median {:?}", samples[5]);
}

#[test]
fn canonical_output_is_idempotent() {
    let input="LET Total Pay BE 2. # keep\r\nIncrement Total Pay by three times 2\r\nProvided that TOTAL PAY is no less than 1\r\n  # Note\r\nshow \"Print # . 🌿\" FOLLOWED BY TOTAL PAY\r\nELSE IF false\r\nHalt\r\nElse\r\nReduce Total Pay by one\r\nEND IF";
    let expected="Set Total Pay to 2. # keep\r\nAdd three multiplied by 2 to Total Pay\r\nIf TOTAL PAY is at least 1\r\n    # Note\r\n    Say \"Print # . 🌿\" followed by TOTAL PAY\r\nOtherwise if false\r\n    End program\r\nOtherwise\r\n    Subtract one from Total Pay\r\nEnd if";
    let out = parser::format::document(input, false, "    ").unwrap();
    assert_eq!(out, expected);
    assert_eq!(parser::format::document(&out, false, "    ").unwrap(), out)
}

#[test]
fn canonical_statement_forms() {
    for src in [
        "Declare greet with who as text\nPrint who\nGive back\nEnd definition\nPerform greet with \"a\"",
        "Loop 2 times 2 times\nContinue\nBreak\nEnd repeat",
        "Make age equal to 2\nAssign age added to 3 to age\nage is age minus one",
        "Prompt \"🌿?\" and save the answer as age as a whole number\nSay age is the same as 3",
        "Assign 1 is equal to 2 to flag\nSay flag\nSay 1 does not equal 2",
        "Set list to 1\nSet item to list\nSet append to item\nSay append",
        include_str!("../examples/balance.flow"),
        include_str!("../examples/functions.flow"),
    ]{
        let out=parser::format::document(src,false,"\t").unwrap();
        assert_eq!(parser::format::document(&out,false,"\t").unwrap(),out)
    }
    let src = include_str!("../profiles/collections/names.flow");
    assert_eq!(parser::format::document(src, true, "  ").unwrap(), src);
    assert!(parser::format::document("Say missing", false, " ").is_err());
}

#[test]
fn flowb_v01_symbol_compatibility() {
    let frozen: Vec<_> = include_str!("../vocabulary/flowb-0.1.txt")
        .split_whitespace()
        .collect();
    assert!(frozen.windows(2).all(|p| p[0] < p[1]));
    let mut source: Vec<_> = vocabulary::registry().reserved.iter().copied().collect();
    source.sort_unstable();
    assert_eq!(
        source, frozen,
        "Review source version and image compatibility before changing this table"
    );
}

#[test]
fn flowb_rejects_incompatible_headers_and_partial_records() {
    for (src, profile) in [
        (include_str!("../tests/images/scalars.flow"), false),
        (include_str!("../tests/images/lists.flow"), true),
    ] {
        let image = bytecode::encode(compile_profile(src, profile).unwrap());
        assert_eq!(
            &image[..8],
            if profile {
                b"FLOWB\x02\0\x01"
            } else {
                b"FLOWB\x01\0\x01"
            }
        );
        for end in 0..image.len() {
            assert!(
                bytecode::decode(&image[..end], false).is_err(),
                "accepted prefix of {end} bytes"
            );
        }
        for i in 0..8 {
            let mut bad = image.clone();
            bad[i] = 255;
            assert!(bytecode::decode(&bad, false).is_err());
        }
        for format in 0..=255 {
            let mut candidate = image.clone();
            candidate[5] = format;
            assert_eq!(
                bytecode::decode(&candidate, false).is_ok(),
                format == 2 || (!profile && format == 1)
            );
        }
    }
}
