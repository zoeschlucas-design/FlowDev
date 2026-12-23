use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

fn flowvm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowvm")
}

fn cargo_bin_dir() -> PathBuf {
    // Ensure flow, flowvm, and flowpkg are all built in this test profile
    let _ = env!("CARGO_BIN_EXE_flowpkg");
    Path::new(flow_bin()).parent().unwrap().to_path_buf()
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "flow-stage2-sdk-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_stripped_path(base: &Path) -> PathBuf {
    let bin = base.join("stripped-bin");
    fs::create_dir_all(&bin).unwrap();
    // Standard POSIX utilities only: NO python3, python, node, rustc, cargo, or zip CLI.
    let tools = [
        "sh",
        "awk",
        "sed",
        "od",
        "printf",
        "sha256sum",
        "shasum",
        "gzip",
        "unzip",
        "cat",
        "cmp",
        "cp",
        "mv",
        "rm",
        "mkdir",
        "chmod",
        "grep",
        "find",
        "sort",
        "wc",
        "tr",
        "mktemp",
        "dirname",
        "basename",
        "head",
        "tail",
        "uname",
        "env",
        "ln",
    ];
    for tool in tools {
        for dir in ["/usr/bin", "/bin"] {
            let candidate = Path::new(dir).join(tool);
            if candidate.is_file() {
                let dst = bin.join(tool);
                if !dst.exists() {
                    symlink(&candidate, &dst).unwrap();
                }
                break;
            }
        }
    }
    for forbidden in ["python3", "python", "node", "rustc", "cargo", "zip"] {
        assert!(
            !bin.join(forbidden).exists(),
            "forbidden tool {forbidden} must not be on stripped PATH"
        );
    }
    bin
}

fn run_flowsdk(img: &Path, input: &str) -> String {
    let mut child = Command::new(flowvm_bin())
        .arg(img)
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
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowsdk.flow failed:
stderr: {}
stdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8(out.stdout).unwrap()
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

#[test]
fn flowsdk_sha256_and_zip_parity() {
    let dir = temp_dir("parity");
    let img = dir.join("flowsdk.flowb");
    let build = Command::new(flow_bin())
        .args(["build", "--collections", "tools/flowsdk.flow", "-o"])
        .arg(&img)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "failed to build tools/flowsdk.flow: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    // 1. NIST SHA-256 vectors: "" and "abc"
    let empty_out = run_flowsdk(
        &img,
        "sha256
0
",
    );
    assert!(
        empty_out.contains(
            "FLOWSDK_SHA256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        ),
        "unexpected empty SHA-256 output:
{empty_out}"
    );

    let abc_out = run_flowsdk(
        &img,
        "sha256
3
97
98
99
",
    );
    assert!(
        abc_out.contains(
            "FLOWSDK_SHA256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ),
        "unexpected 'abc' SHA-256 output:
{abc_out}"
    );

    // 2. ISO 3309 / IEEE 802.3 CRC-32 vector: "123456789" -> 0xcbf43926 (3421780262)
    let crc_out = run_flowsdk(
        &img,
        "crc32
9
49
50
51
52
53
54
55
56
57
",
    );
    assert!(
        crc_out.contains("FLOWSDK_CRC32:3421780262"),
        "unexpected CRC-32 output:
{crc_out}"
    );

    // 3. Deterministic pure-Flow PKZIP emission + unzip integrity & Unix mode check
    let zip_in = "zip
0
23585
2
b.txt
0
3
97
98
99
a.sh
1
2
104
105
";
    let zip_out1 = run_flowsdk(&img, zip_in);
    let zip_out2 = run_flowsdk(&img, zip_in);
    assert_eq!(
        zip_out1, zip_out2,
        "pure-Flow ZIP output must be deterministic"
    );

    let mut hex = String::new();
    let mut inside = false;
    for line in zip_out1.lines() {
        if line == "FLOWSDK_ZIP_HEX_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOWSDK_ZIP_HEX_END" {
            break;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    let zip_bytes = decode_hex(&hex);
    assert!(
        zip_bytes.starts_with(b"PK"),
        "missing PKZIP local file header signature"
    );

    let zip_path = dir.join("pure.zip");
    fs::write(&zip_path, &zip_bytes).unwrap();

    let test_zip = Command::new("unzip")
        .args(["-t"])
        .arg(&zip_path)
        .output()
        .unwrap();
    assert!(
        test_zip.status.success(),
        "unzip -t failed:
{}",
        String::from_utf8_lossy(&test_zip.stderr)
    );

    let ext_dir = dir.join("ext");
    fs::create_dir_all(&ext_dir).unwrap();
    let extract = Command::new("unzip")
        .args(["-q"])
        .arg(&zip_path)
        .arg("-d")
        .arg(&ext_dir)
        .output()
        .unwrap();
    assert!(extract.status.success());
    assert_eq!(fs::read_to_string(ext_dir.join("b.txt")).unwrap(), "abc");
    assert_eq!(fs::read_to_string(ext_dir.join("a.sh")).unwrap(), "hi");

    let sh_mode = fs::metadata(ext_dir.join("a.sh"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let txt_mode = fs::metadata(ext_dir.join("b.txt"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        sh_mode, 0o755,
        "a.sh should preserve executable permissions"
    );
    assert_eq!(txt_mode, 0o644, "b.txt should preserve regular permissions");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn build_sdk_sh_reproducible_zero_python_node() {
    let dir = temp_dir("repro");
    let stripped = build_stripped_path(&dir);
    let bin_dir = cargo_bin_dir();
    let out1 = dir.join("out1");
    let out2 = dir.join("out2");

    for out_dir in [&out1, &out2] {
        let res = Command::new("sh")
            .arg("sdk/build-sdk.sh")
            .arg("--release-dir")
            .arg(&bin_dir)
            .arg("--out-dir")
            .arg(out_dir)
            .arg("--verify")
            .env_clear()
            .env("PATH", &stripped)
            .env("HOME", &dir)
            .env("TMPDIR", &dir)
            .env("SOURCE_DATE_EPOCH", "1767225600")
            .output()
            .unwrap();
        assert!(
            res.status.success(),
            "build-sdk.sh failed in stripped PATH:
stdout: {}
stderr: {}",
            String::from_utf8_lossy(&res.stdout),
            String::from_utf8_lossy(&res.stderr)
        );
    }

    let find_sha = |out_dir: &Path| -> String {
        let entry = fs::read_dir(out_dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.to_string_lossy().ends_with(".zip.sha256"))
            .expect("missing .zip.sha256");
        fs::read_to_string(entry).unwrap()
    };

    let sha1 = find_sha(&out1);
    let sha2 = find_sha(&out2);
    assert_eq!(
        sha1, sha2,
        "reproducible SDK ZIP SHA-256 must match across runs"
    );

    // Verify tampered SHA256SUMS is rejected by tools/flowsdk.flow verify-digests
    let img = dir.join("flowsdk.flowb");
    let build = Command::new(flow_bin())
        .args(["build", "--collections", "tools/flowsdk.flow", "-o"])
        .arg(&img)
        .output()
        .unwrap();
    assert!(build.status.success());

    let tampered = run_flowsdk(
        &img,
        "verify-digests
1
0000000000000000000000000000000000000000000000000000000000000000
README.md
1
README.md
ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff
",
    );
    assert!(
        tampered.contains("FLOWSDK_ERR:Checksum mismatch for README.md"),
        "expected tampered SHA256SUMS rejection, got:
{tampered}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn clean_install_test_sh_zero_toolchain() {
    let dir = temp_dir("clean-install");
    let stripped = build_stripped_path(&dir);
    let bin_dir = cargo_bin_dir();
    let out_dir = dir.join("sdk-out");

    let build = Command::new("sh")
        .arg("sdk/build-sdk.sh")
        .arg("--release-dir")
        .arg(&bin_dir)
        .arg("--out-dir")
        .arg(&out_dir)
        .env_clear()
        .env("PATH", &stripped)
        .env("HOME", &dir)
        .env("TMPDIR", &dir)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "build-sdk.sh failed:
stdout: {}
stderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let bundle = fs::read_dir(&out_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("zip"))
        .expect("missing SDK zip");

    let clean = Command::new("sh")
        .arg("sdk/clean-install-test.sh")
        .arg("--bundle")
        .arg(&bundle)
        .env_clear()
        .env("PATH", &stripped)
        .env("HOME", &dir)
        .env("TMPDIR", &dir)
        .output()
        .unwrap();
    assert!(
        clean.status.success(),
        "clean-install-test.sh failed in stripped PATH:
stdout: {}
stderr: {}",
        String::from_utf8_lossy(&clean.stdout),
        String::from_utf8_lossy(&clean.stderr)
    );
    let stdout = String::from_utf8_lossy(&clean.stdout);
    assert!(
        stdout
            .contains("Clean-machine Flow SDK install, verify, flowpkg, and uninstall test passed"),
        "unexpected clean-install-test.sh output:
{stdout}"
    );

    let _ = fs::remove_dir_all(&dir);
}
