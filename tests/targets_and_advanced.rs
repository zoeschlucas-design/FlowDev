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
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "flow-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn u16_le(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(bytes[off..off + 2].try_into().unwrap())
}

fn u32_le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap())
}

fn u64_le(bytes: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(bytes[off..off + 8].try_into().unwrap())
}

fn run_native(args: &[&str], src: &Path, dest: &Path) -> std::process::Output {
    let mut cmd = Command::new(FLOW);
    cmd.arg("native");
    cmd.args(args);
    cmd.arg(src).arg("-o").arg(dest);
    cmd.output().unwrap()
}

#[test]
fn embedded_target_valid_static_and_deterministic() {
    let dir = Temp::new("emb-ok");
    let src = dir.0.join("sensor.flow");
    fs::write(
        &src,
        "Set reading to 21\nSet scaled to result of double with (reading)\nSay scaled\n\nDefine double with x as whole number returning whole number\n    Return x times 2\nEnd definition\n",
    )
    .unwrap();

    let out1 = dir.0.join("sensor1.elf");
    let out2 = dir.0.join("sensor2.elf");

    let r1 = run_native(&["--target", "embedded"], &src, &out1);
    assert!(
        r1.status.success(),
        "{}",
        String::from_utf8_lossy(&r1.stderr)
    );
    let r2 = run_native(&["embedded"], &src, &out2);
    assert!(
        r2.status.success(),
        "{}",
        String::from_utf8_lossy(&r2.stderr)
    );

    let img1 = fs::read(&out1).unwrap();
    let img2 = fs::read(&out2).unwrap();
    assert_eq!(img1, img2, "Embedded image must be deterministic");

    // Verify ELF64 ET_EXEC x86-64 with single PT_LOAD, zero PT_INTERP/PT_DYNAMIC.
    assert_eq!(&img1[..7], b"\x7fELF\x02\x01\x01");
    assert_eq!(u16_le(&img1, 16), 2); // ET_EXEC
    assert_eq!(u16_le(&img1, 18), 62); // EM_X86_64
    assert_eq!(u64_le(&img1, 24), 0x40_0100); // e_entry == _start
    assert_eq!(u16_le(&img1, 56), 1); // single PT_LOAD
    assert_eq!(u32_le(&img1, 64), 1); // PT_LOAD
    assert!(
        img1.windows(4).any(|w| w == b"FLEM"),
        "missing .flow.embedded FLEM metadata"
    );
    assert!(img1.windows(19).any(|w| w == b"flow_embedded_entry"));
    assert!(img1.windows(6).any(|w| w == b"_start"));
}

#[test]
fn embedded_target_rejects_heap_recursion_and_budget_violations() {
    let dir = Temp::new("emb-reject");

    // 1. Dynamic list / heap allocation rejected with F5002.
    let list_src = dir.0.join("list.flow");
    fs::write(
        &list_src,
        "Set items to list of whole number (1, 2, 3)\nSay 1\n",
    )
    .unwrap();
    let list_out = dir.0.join("list.elf");
    let r = Command::new(FLOW)
        .args(["--collections", "native", "embedded"])
        .arg(&list_src)
        .arg("-o")
        .arg(&list_out)
        .output()
        .unwrap();
    assert!(!r.status.success() && !list_out.exists());
    assert!(
        String::from_utf8_lossy(&r.stderr).contains("F5002"),
        "expected F5002, got: {}",
        String::from_utf8_lossy(&r.stderr)
    );

    // 2. Dynamic string concatenation rejected with F5002.
    let concat_src = dir.0.join("concat.flow");
    fs::write(&concat_src, "Set n to 7\nSay \"val=\" followed by n\n").unwrap();
    let concat_out = dir.0.join("concat.elf");
    let r = run_native(&["embedded"], &concat_src, &concat_out);
    assert!(!r.status.success() && !concat_out.exists());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F5002"));

    // 3. Unbounded recursion rejected with F5003.
    let rec_src = dir.0.join("rec.flow");
    fs::write(
        &rec_src,
        "Say result of countdown with (3)\n\nDefine countdown with n as whole number returning whole number\n    If n is zero\n        Return 0\n    End if\n    Return result of countdown with (n minus 1)\nEnd definition\n",
    )
    .unwrap();
    let rec_out = dir.0.join("rec.elf");
    let r = run_native(&["embedded"], &rec_src, &rec_out);
    assert!(!r.status.success() && !rec_out.exists());
    assert!(
        String::from_utf8_lossy(&r.stderr).contains("F5003"),
        "expected F5003, got: {}",
        String::from_utf8_lossy(&r.stderr)
    );

    // 4. Stack budget exceeded rejected with F5003.
    let ok_src = dir.0.join("ok.flow");
    fs::write(&ok_src, "Set x to 1\nSay x\n").unwrap();
    let stack_out = dir.0.join("stack.elf");
    let r = Command::new(FLOW)
        .args(["native", "embedded", "--stack-limit", "256"])
        .arg(&ok_src)
        .arg("-o")
        .arg(&stack_out)
        .output()
        .unwrap();
    assert!(!r.status.success() && !stack_out.exists());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F5003"));

    // 5. Static memory budget exceeded rejected with F5004.
    let static_out = dir.0.join("static.elf");
    let r = Command::new(FLOW)
        .args(["native", "embedded", "--static-limit", "700"])
        .arg(&ok_src)
        .arg("-o")
        .arg(&static_out)
        .output()
        .unwrap();
    assert!(!r.status.success() && !static_out.exists());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F5004"));
}

#[test]
fn freestanding_target_emits_bare_metal_elf_with_start_and_no_os_deps() {
    let dir = Temp::new("freestanding");
    let src = dir.0.join("kernel.flow");
    fs::write(
        &src,
        "Set acc to 0\nRepeat 5 times\n    Set acc to acc plus 3\nEnd repeat\nSay acc\n",
    )
    .unwrap();

    let out1 = dir.0.join("kernel1.elf");
    let out2 = dir.0.join("kernel2.elf");

    let r1 = run_native(&["--target", "freestanding"], &src, &out1);
    assert!(
        r1.status.success(),
        "{}",
        String::from_utf8_lossy(&r1.stderr)
    );
    let r2 = run_native(&["freestanding"], &src, &out2);
    assert!(
        r2.status.success(),
        "{}",
        String::from_utf8_lossy(&r2.stderr)
    );

    let img = fs::read(&out1).unwrap();
    assert_eq!(
        img,
        fs::read(&out2).unwrap(),
        "Freestanding ELF must be deterministic"
    );

    // Verify ELF64 header, single PT_LOAD, entry point, and section headers.
    assert_eq!(&img[..7], b"\x7fELF\x02\x01\x01");
    assert_eq!(u16_le(&img, 16), 2); // ET_EXEC
    assert_eq!(u16_le(&img, 18), 62); // EM_X86_64
    assert_eq!(u64_le(&img, 24), 0x40_0100); // e_entry
    assert_eq!(u16_le(&img, 56), 1); // e_phnum == 1 (only PT_LOAD, no PT_INTERP/PT_DYNAMIC)
    assert_eq!(u16_le(&img, 60), 5); // NULL, .text, .shstrtab, .strtab, .symtab

    // Verify with readelf and objdump on Linux hosts where binutils is installed.
    if let Ok(re) = Command::new("readelf")
        .args(["-h", "-l", "-S", "-s"])
        .arg(&out1)
        .output()
    {
        assert!(re.status.success());
        let txt = String::from_utf8_lossy(&re.stdout);
        assert!(txt.contains("Entry point address:") && txt.contains("0x400100"));
        assert!(txt.contains("_start"));
        assert!(
            !txt.contains("INTERP"),
            "freestanding ELF must have no PT_INTERP"
        );
        assert!(
            !txt.contains("DYNAMIC"),
            "freestanding ELF must have no PT_DYNAMIC"
        );
        assert!(
            !txt.contains("NEEDED"),
            "freestanding ELF must have zero shared library deps"
        );
    }
    if let Ok(od) = Command::new("objdump").args(["-d"]).arg(&out1).output() {
        assert!(od.status.success());
        let dis = String::from_utf8_lossy(&od.stdout);
        assert!(dis.contains("<_start>:"), "disassembly must show _start");
        assert!(
            !dis.contains("syscall"),
            "freestanding target must emit zero OS syscalls"
        );
        assert!(
            dis.contains("cli") && dis.contains("hlt"),
            "freestanding exit must use bare-metal cli/hlt"
        );
        assert!(
            dis.contains("out"),
            "freestanding output must use explicit UART port boundary"
        );
    }
}

#[cfg(unix)]
#[test]
fn ffi_capability_gating_and_c_abi_calls() {
    let dir = Temp::new("ffi");
    let c_src = dir.0.join("testlib.c");
    let so_path = dir.0.join("libflowtest.so");

    fs::write(
        &c_src,
        r#"
#include <stdint.h>
#include <stddef.h>

int64_t flow_add(int64_t a, int64_t b) {
    return a + b;
}

uint8_t flow_is_even(int64_t a) {
    return (a % 2 == 0) ? 1 : 0;
}

int64_t flow_sum_bytes(uint8_t *buf, size_t len) {
    int64_t total = 0;
    for (size_t i = 0; i < len; i++) {
        total += buf[i];
    }
    return total;
}

int64_t flow_xor_bytes(uint8_t *buf, size_t len, int64_t key) {
    uint8_t k = (uint8_t)(key & 0xff);
    for (size_t i = 0; i < len; i++) {
        buf[i] ^= k;
    }
    return (int64_t)len;
}
"#,
    )
    .unwrap();

    let cc = Command::new("cc")
        .args(["-shared", "-fPIC", "-O2"])
        .arg(&c_src)
        .arg("-o")
        .arg(&so_path)
        .output()
        .expect("cc must be available to compile FFI test library");
    assert!(
        cc.status.success(),
        "{}",
        String::from_utf8_lossy(&cc.stderr)
    );

    let script = dir.0.join("calls.flowffi");
    fs::write(
        &script,
        r#"
Extern "flow_add" from "math" (whole, whole) -> whole
Extern "flow_is_even" from "math" (whole) -> boolean
Extern "flow_sum_bytes" from "math" (buffer) -> whole
Extern "flow_xor_bytes" from "math" (buffer, whole) -> whole
Buffer "pkt" bytes "01020304"
Call "math" "flow_add" (17, 25)
Call "math" "flow_is_even" (42)
Call "math" "flow_is_even" (7)
Call "math" "flow_sum_bytes" (buffer "pkt")
Call "math" "flow_xor_bytes" (buffer "pkt", 255)
Show "pkt"
"#,
    )
    .unwrap();

    // 1. Rejected by default without --allow-ffi capability grant (F6001).
    let denied = Command::new(FLOW)
        .args(["ffi"])
        .arg(&script)
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("F6001"));

    // 2. Rejected when a different library name is granted (F6001).
    let wrong_grant = Command::new(FLOW)
        .args(["ffi"])
        .arg(&script)
        .args(["--allow-ffi", &format!("other={}", so_path.display())])
        .output()
        .unwrap();
    assert!(!wrong_grant.status.success());
    assert!(String::from_utf8_lossy(&wrong_grant.stderr).contains("F6001"));

    // 3. Succeeds with explicit --allow-ffi grant and returns exact C-ABI results.
    let ok = Command::new(FLOW)
        .args(["ffi"])
        .arg(&script)
        .args(["--allow-ffi", &format!("math={}", so_path.display())])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ok.stdout),
        "42\ntrue\nfalse\n10\n4\nfefdfcfb\n"
    );

    // 4. Rejects ABI arity mismatch (F6002).
    let bad_arity = dir.0.join("bad_arity.flowffi");
    fs::write(
        &bad_arity,
        r#"Extern "flow_add" from "math" (whole, whole) -> whole
Call "math" "flow_add" (1)
"#,
    )
    .unwrap();
    let r = Command::new(FLOW)
        .args(["ffi"])
        .arg(&bad_arity)
        .args(["--allow-ffi", &format!("math={}", so_path.display())])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6002"));

    // 5. Rejects ABI type mismatch (F6002).
    let bad_type = dir.0.join("bad_type.flowffi");
    fs::write(
        &bad_type,
        r#"Extern "flow_add" from "math" (whole, whole) -> whole
Call "math" "flow_add" (true, 2)
"#,
    )
    .unwrap();
    let r = Command::new(FLOW)
        .args(["ffi"])
        .arg(&bad_type)
        .args(["--allow-ffi", &format!("math={}", so_path.display())])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6002"));

    // 6. Rejects missing symbol (F6003).
    let bad_sym = dir.0.join("bad_sym.flowffi");
    fs::write(
        &bad_sym,
        r#"Extern "no_such_symbol" from "math" (whole) -> whole
Call "math" "no_such_symbol" (1)
"#,
    )
    .unwrap();
    let r = Command::new(FLOW)
        .args(["ffi"])
        .arg(&bad_sym)
        .args(["--allow-ffi", &format!("math={}", so_path.display())])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6003"));
}

#[test]
fn lowlevel_memory_profile_alignment_bounds_and_determinism() {
    let dir = Temp::new("lowlevel");
    let prog = dir.0.join("frame.flowmem");
    fs::write(
        &prog,
        r#"
Region "a" size 32 align 8
Region "b" size 32 align 8
Write u8 "a" at 0 value 255
Write u16 "a" at 2 value 1024
Write u32 "a" at 4 value 305419896
Write u64 "a" at 8 value 123456789012345
Write i64 "a" at 16 value -42
Read u8 "a" at 0
Read u16 "a" at 2
Read u32 "a" at 4
Read u64 "a" at 8
Read i64 "a" at 16
Copy from "a" at 0 to "b" at 0 length 24
Read i64 "b" at 16
Checksum "a"
Checksum "b"
Zero "b" at 16 length 8
Read i64 "b" at 16
"#,
    )
    .unwrap();

    let r1 = Command::new(FLOW)
        .args(["--profile", "low-level"])
        .arg(&prog)
        .output()
        .unwrap();
    assert!(
        r1.status.success(),
        "{}",
        String::from_utf8_lossy(&r1.stderr)
    );
    let r2 = Command::new(FLOW)
        .args(["--profile", "low-level"])
        .arg(&prog)
        .output()
        .unwrap();
    assert_eq!(
        r1.stdout, r2.stdout,
        "Low-level memory profile must be deterministic"
    );

    let out = String::from_utf8_lossy(&r1.stdout);
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines[0], "255");
    assert_eq!(lines[1], "1024");
    assert_eq!(lines[2], "305419896");
    assert_eq!(lines[3], "123456789012345");
    assert_eq!(lines[4], "-42");
    assert_eq!(lines[5], "-42");
    assert_eq!(
        lines[6], lines[7],
        "Copied region must have identical checksum"
    );
    assert_eq!(lines[8], "0");

    // Unaligned access rejected with F6102.
    let unaligned = dir.0.join("unaligned.flowmem");
    fs::write(
        &unaligned,
        "Region \"r\" size 16 align 8\nWrite u32 \"r\" at 2 value 1\n",
    )
    .unwrap();
    let r = Command::new(FLOW)
        .args(["--profile", "low-level"])
        .arg(&unaligned)
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6102"));

    // Out-of-bounds access rejected with F6103.
    let oob = dir.0.join("oob.flowmem");
    fs::write(&oob, "Region \"r\" size 16 align 8\nRead u64 \"r\" at 16\n").unwrap();
    let r = Command::new(FLOW)
        .args(["--profile", "low-level"])
        .arg(&oob)
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6103"));

    // Implicit heap growth / budget overflow rejected with F6101.
    let grow = dir.0.join("grow.flowmem");
    fs::write(
        &grow,
        "Region \"r\" size 16 align 8\nResize \"r\" size 32\n",
    )
    .unwrap();
    let r = Command::new(FLOW)
        .args(["--profile", "low-level"])
        .arg(&grow)
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6101"));

    let over_budget = dir.0.join("over.flowmem");
    fs::write(&over_budget, "Region \"r\" size 128 align 8\n").unwrap();
    let r = Command::new(FLOW)
        .args(["--profile", "low-level", "--memory-budget", "64"])
        .arg(&over_budget)
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6101"));

    // Host device authority separation rejected with F6104.
    let dev = dir.0.join("dev.flowmem");
    fs::write(&dev, "Device \"uart\" at 0x3f8\n").unwrap();
    let r = Command::new(FLOW)
        .args(["--profile", "low-level"])
        .arg(&dev)
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("F6104"));
}

#[test]
fn sdk_sign_manifest_and_detached_signature_pipeline() {
    let dir = Temp::new("sdk-sign");
    let stage = dir.0.join("stage");
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("hello.txt"), b"Flow SDK artifact\n").unwrap();

    // Generate manifest and verify without secrets (CI mode).
    let m = Command::new("python3")
        .args(["sdk/sign.py", "manifest"])
        .arg(&stage)
        .output()
        .unwrap();
    assert!(m.status.success(), "{}", String::from_utf8_lossy(&m.stderr));
    let v = Command::new("python3")
        .args(["sdk/sign.py", "verify-manifest"])
        .arg(&stage)
        .output()
        .unwrap();
    assert!(v.status.success(), "{}", String::from_utf8_lossy(&v.stderr));

    // Test detached signature creation, verification, and tamper detection with ephemeral OpenSSL key.
    let priv_key = dir.0.join("test.key.pem");
    let pub_key = dir.0.join("test.pub.pem");
    let gen = Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:2048",
            "-out",
        ])
        .arg(&priv_key)
        .output()
        .unwrap();
    assert!(
        gen.status.success(),
        "{}",
        String::from_utf8_lossy(&gen.stderr)
    );
    let pubgen = Command::new("openssl")
        .args(["pkey", "-in"])
        .arg(&priv_key)
        .args(["-pubout", "-out"])
        .arg(&pub_key)
        .output()
        .unwrap();
    assert!(pubgen.status.success());

    let manifest = stage.join("SHA256SUMS");
    let sign = Command::new("python3")
        .args(["sdk/sign.py", "sign"])
        .arg(&manifest)
        .arg("--key")
        .arg(&priv_key)
        .output()
        .unwrap();
    assert!(
        sign.status.success(),
        "{}",
        String::from_utf8_lossy(&sign.stderr)
    );

    let verify = Command::new("python3")
        .args(["sdk/sign.py", "verify"])
        .arg(&manifest)
        .arg("--pubkey")
        .arg(&pub_key)
        .output()
        .unwrap();
    assert!(
        verify.status.success(),
        "{}",
        String::from_utf8_lossy(&verify.stderr)
    );

    // Tamper with manifest and confirm signature verification rejects it.
    fs::write(
        &manifest,
        b"0000000000000000000000000000000000000000000000000000000000000000  hello.txt\n",
    )
    .unwrap();
    let tampered = Command::new("python3")
        .args(["sdk/sign.py", "verify"])
        .arg(&manifest)
        .arg("--pubkey")
        .arg(&pub_key)
        .output()
        .unwrap();
    assert!(
        !tampered.status.success(),
        "tampered manifest must fail signature check"
    );
}
