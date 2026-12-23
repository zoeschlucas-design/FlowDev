use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

fn flowvm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowvm")
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "flow-stage3-winpe-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn decode_hex(hex: &str) -> Vec<u8> {
    let bytes = hex.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "odd hex length {}",
        bytes.len()
    );
    let val = |b: u8| -> u8 {
        match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => panic!("invalid hex byte {b}"),
        }
    };
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| (val(c[0]) << 4) | val(c[1]))
        .collect()
}

fn u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(buf[off..off + 2].try_into().unwrap())
}

fn u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn i32_le(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().unwrap())
}

fn align_up(v: usize, align: usize) -> usize {
    if v == 0 {
        align
    } else {
        v.next_multiple_of(align)
    }
}

fn read_cstr(buf: &[u8], off: usize) -> String {
    let end = buf[off..]
        .iter()
        .position(|&b| b == 0)
        .expect("unterminated C string");
    String::from_utf8(buf[off..off + end].to_vec()).unwrap()
}

fn compile_with_flowc(flowc_img: &Path, collections: bool, source: &str, budget: u64) -> Vec<u8> {
    let lines: Vec<&str> = source.lines().collect();
    let mut payload = format!(
        "compile\n{}\n{}\n",
        if collections { 1 } else { 0 },
        lines.len()
    );
    for line in &lines {
        payload.push_str(line);
        payload.push('\n');
    }
    let mut child = Command::new(flowvm_bin())
        .arg(flowc_img)
        .arg("--budget")
        .arg(budget.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowc.flow failed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        !stdout.contains("FLOW_ERR:"),
        "flowc.flow reported error:\n{stdout}"
    );
    let mut hex = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOWB_HEX_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOWB_HEX_END" {
            break;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    assert!(!hex.is_empty(), "missing FLOWB_HEX output:\n{stdout}");
    decode_hex(&hex)
}

fn compile_flow_native_win64(compiler_image: &Path, source: &str) -> Vec<u8> {
    let lines: Vec<&str> = source.lines().collect();
    let mut stdin_payload = format!("native-win64\n0\n{}\n", lines.len());
    for line in &lines {
        stdin_payload.push_str(line);
        stdin_payload.push('\n');
    }
    let mut child = Command::new(flowvm_bin())
        .arg(compiler_image)
        .arg("--budget")
        .arg("50000000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowc_win64 failed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        !stdout.contains("FLOW_ERR:"),
        "flowc_win64 reported error:\n{stdout}"
    );
    let mut hex = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOW_PE_HEX_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOW_PE_HEX_END" {
            break;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    assert!(!hex.is_empty(), "missing FLOW_PE_HEX output:\n{stdout}");
    decode_hex(&hex)
}

fn validate_pe32_plus(pe: &[u8], name: &str) {
    assert!(pe.len() >= 1536, "{name}: PE too small ({})", pe.len());

    // 1. DOS Header
    assert_eq!(&pe[0..2], b"MZ", "{name}: missing MZ signature");
    let e_lfanew = u32_le(pe, 0x3c) as usize;
    assert_eq!(e_lfanew, 0x80, "{name}: expected e_lfanew == 0x80");

    // 2. PE Signature + COFF Header
    assert_eq!(
        &pe[e_lfanew..e_lfanew + 4],
        b"PE\0\0",
        "{name}: missing PE signature"
    );
    let coff = e_lfanew + 4;
    assert_eq!(u16_le(pe, coff), 0x8664, "{name}: Machine != AMD64");
    assert_eq!(u16_le(pe, coff + 2), 2, "{name}: expected 2 sections");
    assert_eq!(
        u32_le(pe, coff + 4),
        0,
        "{name}: TimeDateStamp must be 0 for determinism"
    );
    assert_eq!(
        u16_le(pe, coff + 16),
        240,
        "{name}: SizeOfOptionalHeader != 240"
    );
    assert_eq!(
        u16_le(pe, coff + 18),
        0x0022,
        "{name}: Characteristics != 0x0022"
    );

    // 3. Optional Header PE32+
    let opt = coff + 20;
    assert_eq!(u16_le(pe, opt), 0x020b, "{name}: Magic != PE32+ (0x020B)");
    let entry_rva = u32_le(pe, opt + 16) as usize;
    assert_eq!(entry_rva, 0x1000, "{name}: AddressOfEntryPoint != 0x1000");
    assert_eq!(
        u64_le(pe, opt + 24),
        0x140000000,
        "{name}: ImageBase != 0x140000000"
    );
    let section_align = u32_le(pe, opt + 32) as usize;
    let file_align = u32_le(pe, opt + 36) as usize;
    assert_eq!(section_align, 0x1000, "{name}: SectionAlignment != 0x1000");
    assert_eq!(file_align, 0x200, "{name}: FileAlignment != 0x200");
    assert_eq!(u16_le(pe, opt + 40), 6, "{name}: MajorOSVersion != 6");
    assert_eq!(
        u16_le(pe, opt + 48),
        6,
        "{name}: MajorSubsystemVersion != 6"
    );
    let size_of_image = u32_le(pe, opt + 56) as usize;
    let size_of_headers = u32_le(pe, opt + 60) as usize;
    assert_eq!(size_of_headers, 0x200, "{name}: SizeOfHeaders != 0x200");
    assert_eq!(
        u16_le(pe, opt + 68),
        3,
        "{name}: Subsystem != WINDOWS_CUI (3)"
    );
    assert_eq!(
        u16_le(pe, opt + 70),
        0x8160,
        "{name}: DllCharacteristics != 0x8160"
    );
    assert_eq!(
        u32_le(pe, opt + 108),
        16,
        "{name}: NumberOfRvaAndSizes != 16"
    );

    // Data directories
    let dd = opt + 112;
    let import_rva = u32_le(pe, dd + 8) as usize;
    let import_sz = u32_le(pe, dd + 12) as usize;
    let reloc_rva = u32_le(pe, dd + 5 * 8) as usize;
    let reloc_sz = u32_le(pe, dd + 5 * 8 + 4) as usize;
    let iat_rva = u32_le(pe, dd + 12 * 8) as usize;
    let iat_sz = u32_le(pe, dd + 12 * 8 + 4) as usize;

    // 4. Section Table (.text and .rdata)
    let sec0 = opt + 240;
    assert_eq!(&pe[sec0..sec0 + 8], b".text\0\0\0", "{name}: sec0 != .text");
    let text_vsize = u32_le(pe, sec0 + 8) as usize;
    let text_rva = u32_le(pe, sec0 + 12) as usize;
    let text_raw_sz = u32_le(pe, sec0 + 16) as usize;
    let text_raw_ptr = u32_le(pe, sec0 + 20) as usize;
    let text_chars = u32_le(pe, sec0 + 36);
    assert_eq!(text_rva, 0x1000, "{name}: .text RVA != 0x1000");
    assert_eq!(text_raw_ptr, 0x200, "{name}: .text raw ptr != 0x200");
    assert_eq!(text_raw_sz, align_up(text_vsize, file_align));
    assert_eq!(text_chars, 0x60000020, "{name}: .text characteristics");
    assert!(
        entry_rva >= text_rva && entry_rva < text_rva + text_vsize,
        "{name}: entry point outside .text"
    );

    let sec1 = sec0 + 40;
    assert_eq!(&pe[sec1..sec1 + 8], b".rdata\0\0", "{name}: sec1 != .rdata");
    let rdata_vsize = u32_le(pe, sec1 + 8) as usize;
    let rdata_rva = u32_le(pe, sec1 + 12) as usize;
    let rdata_raw_sz = u32_le(pe, sec1 + 16) as usize;
    let rdata_raw_ptr = u32_le(pe, sec1 + 20) as usize;
    let rdata_chars = u32_le(pe, sec1 + 36);
    assert_eq!(rdata_rva, text_rva + align_up(text_vsize, section_align));
    assert_eq!(rdata_raw_ptr, text_raw_ptr + text_raw_sz);
    assert_eq!(rdata_raw_sz, align_up(rdata_vsize, file_align));
    assert_eq!(rdata_chars, 0x40000040, "{name}: .rdata characteristics");
    assert_eq!(
        size_of_image,
        rdata_rva + align_up(rdata_vsize, section_align),
        "{name}: SizeOfImage mismatch"
    );
    assert_eq!(
        pe.len(),
        size_of_headers + text_raw_sz + rdata_raw_sz,
        "{name}: PE file size mismatch"
    );

    // 5. Import Directory, ILT, IAT, and Base Relocation verification
    assert_eq!(import_rva, rdata_rva, "{name}: Import RVA != rdata_rva");
    assert_eq!(import_sz, 40, "{name}: Import Size != 40");
    assert_eq!(iat_rva, rdata_rva + 0x48, "{name}: IAT RVA mismatch");
    assert_eq!(iat_sz, 32, "{name}: IAT Size != 32");
    assert_eq!(reloc_rva, rdata_rva + 0xa4, "{name}: Reloc RVA mismatch");
    assert_eq!(reloc_sz, 12, "{name}: Reloc Size != 12");

    let rva_to_off = |rva: usize| -> usize {
        assert!(
            rva >= rdata_rva && rva < rdata_rva + rdata_vsize,
            "{name}: RVA 0x{rva:x} outside .rdata"
        );
        rdata_raw_ptr + (rva - rdata_rva)
    };

    let idt = rva_to_off(import_rva);
    let ilt_rva = u32_le(pe, idt) as usize;
    let dll_name_rva = u32_le(pe, idt + 12) as usize;
    let first_thunk_rva = u32_le(pe, idt + 16) as usize;
    assert_eq!(first_thunk_rva, iat_rva, "{name}: FirstThunk != IAT RVA");
    assert_eq!(
        read_cstr(pe, rva_to_off(dll_name_rva)).to_ascii_lowercase(),
        "kernel32.dll",
        "{name}: DLL name mismatch"
    );
    // Null import descriptor terminator
    assert!(
        pe[idt + 20..idt + 40].iter().all(|&b| b == 0),
        "{name}: missing null import descriptor"
    );

    // Validate ILT and IAT entries resolve to GetStdHandle, WriteFile, ExitProcess
    let expected_imports = ["GetStdHandle", "WriteFile", "ExitProcess"];
    for (idx, expected) in expected_imports.iter().enumerate() {
        let ilt_entry = u64_le(pe, rva_to_off(ilt_rva + idx * 8)) as usize;
        let iat_entry = u64_le(pe, rva_to_off(iat_rva + idx * 8)) as usize;
        assert_eq!(ilt_entry, iat_entry, "{name}: ILT[{idx}] != IAT[{idx}]");
        let hn_off = rva_to_off(ilt_entry);
        let fn_name = read_cstr(pe, hn_off + 2);
        assert_eq!(&fn_name, expected, "{name}: import[{idx}] mismatch");
    }
    assert_eq!(u64_le(pe, rva_to_off(ilt_rva + 24)), 0, "{name}: ILT null");
    assert_eq!(u64_le(pe, rva_to_off(iat_rva + 24)), 0, "{name}: IAT null");

    // Validate empty Base Relocation block
    let reloc_off = rva_to_off(reloc_rva);
    assert_eq!(u32_le(pe, reloc_off), 0x1000, "{name}: reloc PageRVA");
    assert_eq!(u32_le(pe, reloc_off + 4), 12, "{name}: reloc SizeOfBlock");

    // 6. Verify RIP-relative call qword ptr [rip + disp32] (ff 15 disp32) in .text hit exact IAT slots
    let text = &pe[text_raw_ptr..text_raw_ptr + text_vsize];
    for (code_off, iat_slot, label) in [
        (0x09usize, 0usize, "GetStdHandle"),
        (0x25usize, 2usize, "ExitProcess"),
        (0x4eusize, 1usize, "WriteFile"),
    ] {
        assert_eq!(
            &text[code_off..code_off + 2],
            &[0xff, 0x15],
            "{name}: expected call [rip+disp32] for {label}"
        );
        let disp = i32_le(text, code_off + 2) as isize;
        let next_rip_rva = (text_rva + code_off + 6) as isize;
        let target_rva = (next_rip_rva + disp) as usize;
        assert_eq!(
            target_rva,
            iat_rva + iat_slot * 8,
            "{name}: {label} call target RVA mismatch"
        );
    }
}

#[test]
fn flow_native_win64_pe_structure_and_reproducibility() {
    let dir = temp_dir("pe-structure");
    let compiler_img = dir.join("flowc_win64.flowb");
    let build = Command::new(flow_bin())
        .args(["build", "compiler/flowc_win64.flow", "--collections", "-o"])
        .arg(&compiler_img)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "failed to build flowc_win64.flow: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let custom_prog = r#"Define sum triple with x as whole number and y as whole number and z as whole number returning whole number
    Return x plus y plus z
End definition

Set total to 0
Set i to 1
While i is at most 10
    If i is 5
        Increase i by 1
        Continue
    End if
    If i is 8
        Break
    End if
    Increase total by i
    Increase i by 1
End while

Say "Total=" followed by total
Set neg to 0 minus 42
Say neg
Say result of sum triple with (10, 20, 30)
If total is 23 and not false
    Say true
Otherwise if total is 0
    Say false
Otherwise
    Say false
End if
"#;

    let cases: Vec<(&str, String)> = vec![
        ("hello", fs::read_to_string("examples/hello.flow").unwrap()),
        (
            "repetition",
            fs::read_to_string("examples/repetition.flow").unwrap(),
        ),
        (
            "balance",
            fs::read_to_string("examples/balance.flow").unwrap(),
        ),
        (
            "factorial",
            fs::read_to_string("examples/factorial.flow").unwrap(),
        ),
        ("control_and_arith", custom_prog.to_string()),
    ];

    let has_objdump = Command::new("objdump")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    for (name, source) in &cases {
        let pe_bytes = compile_flow_native_win64(&compiler_img, source);
        validate_pe32_plus(&pe_bytes, name);

        let exe_path = dir.join(format!("{name}.exe"));
        fs::write(&exe_path, &pe_bytes).unwrap();

        if has_objdump {
            let dump = Command::new("objdump")
                .args(["-x"])
                .arg(&exe_path)
                .output()
                .unwrap();
            assert!(
                dump.status.success(),
                "objdump -x failed for {name}: {}",
                String::from_utf8_lossy(&dump.stderr)
            );
            let out = String::from_utf8_lossy(&dump.stdout);
            assert!(
                out.contains("pei-x86-64") && out.contains("kernel32.dll"),
                "objdump -x missing pei-x86-64 / kernel32.dll for {name}"
            );
        }

        // On native Windows x86-64 runners, execute the emitted .exe and verify exact stdout parity
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            let src_path = dir.join(format!("{name}.flow"));
            fs::write(&src_path, source).unwrap();
            let expected = Command::new(flow_bin())
                .args(["run"])
                .arg(&src_path)
                .output()
                .unwrap();
            assert!(expected.status.success());

            let actual = Command::new(&exe_path).env("PATH", "").output().unwrap();
            assert_eq!(actual.status.code(), expected.status.code(), "{name}");
            assert_eq!(actual.stdout, expected.stdout, "{name}");
            assert!(actual.stderr.is_empty(), "{name}: unexpected stderr");
        }
    }

    // Reproducibility: two consecutive compilations must be byte-for-byte identical
    let fac_src = fs::read_to_string("examples/factorial.flow").unwrap();
    let pe_1 = compile_flow_native_win64(&compiler_img, &fac_src);
    let pe_2 = compile_flow_native_win64(&compiler_img, &fac_src);
    assert_eq!(
        pe_1, pe_2,
        "Flow-written native win64 PE output must be byte-for-byte reproducible"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn flow_native_win64_self_hosted_compiler_parity() {
    let dir = temp_dir("selfhost-winpe");

    // 1. Build flowc.flow and flowc_win64.flow with Rust flow build
    let flowc_img = dir.join("flowc.flowb");
    let build_flowc = Command::new(flow_bin())
        .args(["build", "compiler/flowc.flow", "--collections", "-o"])
        .arg(&flowc_img)
        .output()
        .unwrap();
    assert!(
        build_flowc.status.success(),
        "failed to build flowc.flow: {}",
        String::from_utf8_lossy(&build_flowc.stderr)
    );

    let rust_win64_img = dir.join("flowc_win64.rust.flowb");
    let build_win64 = Command::new(flow_bin())
        .args(["build", "compiler/flowc_win64.flow", "--collections", "-o"])
        .arg(&rust_win64_img)
        .output()
        .unwrap();
    assert!(
        build_win64.status.success(),
        "failed to build flowc_win64.flow: {}",
        String::from_utf8_lossy(&build_win64.stderr)
    );

    // 2. Compile compiler/flowc_win64.flow through self-hosted compiler/flowc.flow
    let win64_src = fs::read_to_string("compiler/flowc_win64.flow").unwrap();
    let self_win64_bytes = compile_with_flowc(&flowc_img, true, &win64_src, 500_000_000);
    let self_win64_img = dir.join("flowc_win64.self.flowb");
    fs::write(&self_win64_img, &self_win64_bytes).unwrap();

    // Verify self-hosted bytecode image matches Rust flow build byte-for-byte
    let rust_win64_bytes = fs::read(&rust_win64_img).unwrap();
    assert_eq!(
        self_win64_bytes, rust_win64_bytes,
        "self-hosted flowc.flow must produce byte-identical flowc_win64.flowb"
    );

    // 3. Verify self-hosted flowc_win64.flowb emits byte-identical PE32+ .exe binaries
    for name in ["hello", "factorial"] {
        let src = fs::read_to_string(format!("examples/{name}.flow")).unwrap();
        let pe_from_rust_build = compile_flow_native_win64(&rust_win64_img, &src);
        let pe_from_self_build = compile_flow_native_win64(&self_win64_img, &src);
        assert_eq!(
            pe_from_self_build, pe_from_rust_build,
            "self-hosted flowc_win64.flowb must emit byte-identical {name}.exe"
        );
        validate_pe32_plus(&pe_from_self_build, name);
    }

    let _ = fs::remove_dir_all(&dir);
}
