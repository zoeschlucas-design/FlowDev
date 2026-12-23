use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "flow-stage3-linux-{}-{}-{}",
        name,
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

fn flowvm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowvm")
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 2, 0, "odd hex length");
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.chunks(2) {
        let hi = (pair[0] as char).to_digit(16).expect("hex digit") as u8;
        let lo = (pair[1] as char).to_digit(16).expect("hex digit") as u8;
        out.push((hi << 4) | lo);
    }
    out
}

fn compile_with_flowc_native(compiler_img: &Path, source: &str, collections: bool) -> Vec<u8> {
    let lines: Vec<&str> = source.lines().collect();
    let mut stdin_payload = format!(
        "native-x64\n{}\n{}\n",
        if collections { "1" } else { "0" },
        lines.len()
    );
    for line in &lines {
        stdin_payload.push_str(line);
        stdin_payload.push('\n');
    }

    let mut child = Command::new(flowvm_bin())
        .arg(compiler_img)
        .args(["--budget", "10000000"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn flowvm for flowc_native");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin_payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowc_native failed (status {:?}): stdout={} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut hex = String::new();
    let mut in_elf = false;
    for line in stdout.lines() {
        if line == "FLOW_ELF_HEX_BEGIN" {
            in_elf = true;
            continue;
        }
        if line == "FLOW_ELF_HEX_END" {
            in_elf = false;
            continue;
        }
        if in_elf {
            hex.push_str(line);
        }
    }
    assert!(
        !hex.is_empty(),
        "missing FLOW_ELF_HEX output; got:\n{}",
        stdout
    );
    decode_hex_bytes(&hex)
}

fn assert_standalone_elf64(elf: &[u8]) {
    assert!(
        elf.len() > 0x100 && &elf[..7] == b"\x7fELF\x02\x01\x01",
        "invalid ELF64 header"
    );
    let phnum = u16::from_le_bytes(elf[56..58].try_into().unwrap()) as usize;
    assert_eq!(phnum, 3, "expected 3 ELF64 program headers");
    for ph_idx in 0..phnum {
        let off = 64 + ph_idx * 56;
        let p_type = u32::from_le_bytes(elf[off..off + 4].try_into().unwrap());
        assert_ne!(
            p_type, 3,
            "standalone native ELF must not depend on PT_INTERP/libc"
        );
    }
}

const COLLECTIONS_PARITY_PROGRAM: &str = r#"
Define build squares with limit as whole number returning list of whole number
    Set out to list of whole number ()
    Set i to 1
    While i is at most limit
        Append (i multiplied by i) to out
        Increase i by 1
    End while
    Return out
End definition

Define sum seq with xs as list of whole number returning whole number
    Set total to 0
    Set i to 1
    Set n to length of xs
    While i is at most n
        Increase total by item i of xs
        Increase i by 1
    End while
    Return total
End definition

Define replace elem with xs as list of whole number and target as whole number and val as whole number returning list of whole number
    Set out to list of whole number ()
    Set i to 1
    Set n to length of xs
    While i is at most n
        If i is target
            Append val to out
        Otherwise
            Append item i of xs to out
        End if
        Increase i by 1
    End while
    Return out
End definition

Define try mutate arg with xs as list of text returning whole number
    Append "mutated" to xs
    Return length of xs
End definition

Define join sep with xs as list of text and sep as text returning text
    Set out to ""
    Set i to 1
    Set n to length of xs
    While i is at most n
        If i is greater than 1
            Set out to out followed by sep
        End if
        Set out to out followed by item i of xs
        Increase i by 1
    End while
    Return out
End definition

Define sum chars with s as text returning whole number
    Set acc to 0
    Set i to 1
    Set n to length of s
    While i is at most n
        Increase acc by byte i of s
        Increase i by 1
    End while
    Return acc
End definition

Define fib with n as whole number returning whole number
    If n is at most 1
        Return n
    End if
    Return result of fib with (n minus 1) plus result of fib with (n minus 2)
End definition

# 1. Dynamic text: literals, concat, int/bool -> text, length, byte, equality
Set greeting to "Flow" followed by " " followed by "Native"
Say greeting
Say length of greeting
Say byte 1 of greeting
Say byte 6 of greeting
Say result of sum chars with (greeting)

Set pos str to "num=" followed by 42
Set neg str to "neg=" followed by (0 minus 1337)
Set z str to "zero=" followed by 0
Set bool str to "flags=" followed by true followed by "/" followed by false
Say pos str
Say neg str
Say z str
Say bool str

Set sa to "al" followed by "pha"
Set sb to "alp" followed by "ha"
Set sc to "beta"
Say sa is sb
Say sa is not sb
Say sa is sc
Say sa is not sc
Say sa is "alpha"

# 2. Dynamic lists of whole numbers: growth past initial capacity (8 -> 16 -> 32 -> 64)
Set squares to result of build squares with (40)
Say length of squares
Say item 1 of squares
Say item 10 of squares
Say item 40 of squares
Say result of sum seq with (squares)

# 3. Copy-on-write value semantics on assignment and function call
Set names to list of text ("Ada", "Jo")
Set orig names to names
Append "Lee" to names
Say length of names
Say length of orig names
Say item 3 of names
Say result of try mutate arg with (names)
Say length of names
Say result of join sep with (names, ", ")
Say result of join sep with (orig names, "-")

# 4. List update helper + recursion + While/Break/Continue
Set small to list of whole number (10, 20, 30, 40)
Set updated to result of replace elem with (small, 3, 999)
Say item 3 of small
Say item 3 of updated
Say result of sum seq with (updated)

Set evens to list of whole number ()
Set k to 0
While k is below 20
    Increase k by 1
    If k is 3 or k is 7
        Continue
    End if
    If k is 12
        Break
    End if
    Append k to evens
End while
Say length of evens
Say result of sum seq with (evens)
Say "fib10=" followed by result of fib with (10)
"#;

const FILE_READING_COLLECTIONS_CLI: &str = r#"
Define sys argc with unused as whole number returning whole number
    Return 0
End definition

Define sys open argv with idx as whole number and flags as whole number returning whole number
    Return 0 minus 1
End definition

Define sys read with fd as whole number and off as whole number and cnt as whole number returning whole number
    Return 0
End definition

Define sys close with fd as whole number returning whole number
    Return 0
End definition

Define sys exit with code as whole number returning whole number
    Return 0
End definition

Define buf get with off as whole number returning whole number
    Return 0
End definition

Define buf slice with off as whole number and cnt as whole number returning text
    Return ""
End definition

Set argc to result of sys argc with (0)
If argc is below 2
    Say "USAGE: flow_lines_native <file>"
    Set rc to result of sys exit with (2)
End if

Set fd to result of sys open argv with (1, 0)
If fd is below 0
    Say "ERR:cannot_open"
    Set rc to result of sys exit with (1)
End if

Set total to 0
Set reading to true
While reading and total is below 65000
    Set n to result of sys read with (fd, total, 65000 minus total)
    If n is at most 0
        Set reading to false
    Otherwise
        Increase total by n
    End if
End while
Set cl to result of sys close with (fd)

# Split file bytes into dynamic list of text lines + list of line lengths
Set lines to list of text ()
Set lens to list of whole number ()
Set start to 0
Set i to 0
While i is below total
    Set b to result of buf get with (i)
    If b is 10
        Set ln to result of buf slice with (start, i minus start)
        Append ln to lines
        Append (length of ln) to lens
        Set start to i plus 1
    End if
    Increase i by 1
End while
If start is below total
    Set ln to result of buf slice with (start, total minus start)
    Append ln to lines
    Append (length of ln) to lens
End if

Set lcnt to length of lines
Set sum len to 0
Set matches to list of text ()
Set idx to 1
While idx is at most lcnt
    Set cur line to item idx of lines
    Increase sum len by item idx of lens
    If cur line is "FLOW" or (length of cur line is greater than 0 and (byte 1 of cur line) is 43)
        Append ("" followed by idx followed by ":" followed by cur line) to matches
    End if
    Increase idx by 1
End while

Say "LINES=" followed by lcnt
Say "TOTAL_BYTES=" followed by total
Say "SUM_LINE_LEN=" followed by sum len
Say "MATCHES=" followed by length of matches
Set mi to 1
While mi is at most length of matches
    Say "MATCH=" followed by item mi of matches
    Increase mi by 1
End while
Set rc to result of sys exit with (0)
"#;

#[test]
fn native_x64_collections_text_and_lists_parity() {
    let dir = temp_dir("collections-parity");
    let compiler_img = dir.join("flowc_native.flowb");
    let b1 = Command::new(flow_bin())
        .args(["build", "compiler/flowc_native.flow", "--collections", "-o"])
        .arg(&compiler_img)
        .output()
        .unwrap();
    assert!(
        b1.status.success(),
        "failed to build compiler/flowc_native.flow: {}",
        String::from_utf8_lossy(&b1.stderr)
    );

    let prog_path = dir.join("collections_parity.flow");
    fs::write(&prog_path, COLLECTIONS_PARITY_PROGRAM).unwrap();

    // Reference execution via flow run --collections
    let ref_out = Command::new(flow_bin())
        .args(["run", "--collections"])
        .arg(&prog_path)
        .output()
        .unwrap();
    assert!(
        ref_out.status.success(),
        "flow run --collections failed: {}",
        String::from_utf8_lossy(&ref_out.stderr)
    );
    let ref_stdout = String::from_utf8(ref_out.stdout).unwrap();

    // Native compilation via pure-Flow compiler/flowc_native.flow (twice for reproducibility)
    let elf_1 = compile_with_flowc_native(&compiler_img, COLLECTIONS_PARITY_PROGRAM, true);
    let elf_2 = compile_with_flowc_native(&compiler_img, COLLECTIONS_PARITY_PROGRAM, true);
    assert_eq!(
        elf_1, elf_2,
        "native --collections ELF64 binary must be byte-for-byte reproducible"
    );
    assert_standalone_elf64(&elf_1);
    eprintln!("collections_parity ELF64 size = {} bytes", elf_1.len());

    let native_bin = dir.join("collections_parity");
    fs::write(&native_bin, &elf_1).unwrap();
    fs::set_permissions(&native_bin, fs::Permissions::from_mode(0o755)).unwrap();

    let empty_bin = dir.join("empty-path");
    fs::create_dir_all(&empty_bin).unwrap();

    let nat_out = Command::new(&native_bin)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(
        nat_out.status.code(),
        Some(0),
        "native binary failed: stderr={}",
        String::from_utf8_lossy(&nat_out.stderr)
    );
    let nat_stdout = String::from_utf8(nat_out.stdout).unwrap();
    assert_eq!(
        nat_stdout, ref_stdout,
        "native --collections stdout diverged from flow run --collections"
    );
    assert!(nat_out.stderr.is_empty());

    // Sanity check key expected lines
    assert!(nat_stdout.contains("Flow Native\n11\n70\n78\n"));
    assert!(nat_stdout.contains("num=42\nneg=-1337\nzero=0\nflags=true/false\n"));
    assert!(nat_stdout.contains("40\n1\n100\n1600\n22140\n"));
    assert!(nat_stdout.contains("Ada, Jo, Lee\nAda-Jo\n"));
    assert!(nat_stdout.contains("fib10=55\n"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn native_x64_collections_zero_rust_execution() {
    let dir = temp_dir("collections-zero-rust");
    let compiler_img = dir.join("flowc_native.flowb");
    let b1 = Command::new(flow_bin())
        .args(["build", "compiler/flowc_native.flow", "--collections", "-o"])
        .arg(&compiler_img)
        .output()
        .unwrap();
    assert!(
        b1.status.success(),
        "failed to build compiler/flowc_native.flow: {}",
        String::from_utf8_lossy(&b1.stderr)
    );

    let elf_1 = compile_with_flowc_native(&compiler_img, FILE_READING_COLLECTIONS_CLI, true);
    let elf_2 = compile_with_flowc_native(&compiler_img, FILE_READING_COLLECTIONS_CLI, true);
    assert_eq!(
        elf_1, elf_2,
        "file-reading --collections ELF64 CLI must be byte-for-byte reproducible"
    );
    assert_standalone_elf64(&elf_1);
    eprintln!("flow_lines_native ELF64 size = {} bytes", elf_1.len());

    let native_cli = dir.join("flow_lines_native");
    fs::write(&native_cli, &elf_1).unwrap();
    fs::set_permissions(&native_cli, fs::Permissions::from_mode(0o755)).unwrap();

    let sample_file = dir.join("sample.txt");
    let sample_data =
        "alpha\nFLOW\n+beta\ngamma\n+delta\nFLOW\nomega\n+zeta\n+eta\n+theta\n+iota\n+kappa\n";
    fs::write(&sample_file, sample_data).unwrap();

    let empty_bin = dir.join("empty-path");
    fs::create_dir_all(&empty_bin).unwrap();

    // Execute with completely stripped PATH (zero rustc, cargo, python, node, flow, flowvm)
    let out = Command::new(&native_cli)
        .arg(&sample_file)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout,
        concat!(
            "LINES=12\n",
            "TOTAL_BYTES=72\n",
            "SUM_LINE_LEN=60\n",
            "MATCHES=9\n",
            "MATCH=2:FLOW\n",
            "MATCH=3:+beta\n",
            "MATCH=5:+delta\n",
            "MATCH=6:FLOW\n",
            "MATCH=8:+zeta\n",
            "MATCH=9:+eta\n",
            "MATCH=10:+theta\n",
            "MATCH=11:+iota\n",
            "MATCH=12:+kappa\n",
        )
    );

    // Error handling paths inside empty PATH
    let out_missing = Command::new(&native_cli)
        .arg(dir.join("missing.txt"))
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_missing.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out_missing.stdout).unwrap(),
        "ERR:cannot_open\n"
    );

    let out_usage = Command::new(&native_cli)
        .env_clear()
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert_eq!(out_usage.status.code(), Some(2));
    assert!(String::from_utf8(out_usage.stdout)
        .unwrap()
        .starts_with("USAGE:"));

    let _ = fs::remove_dir_all(&dir);
}
