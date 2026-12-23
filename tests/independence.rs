use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

fn flowvm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowvm")
}

fn flowpkg_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flowpkg")
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "flow-independence-{label}-{}-{nanos}",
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

fn compile_flow_native_x64(compiler_image: &Path, source: &str) -> Vec<u8> {
    let lines: Vec<&str> = source.lines().collect();
    let mut stdin_payload = format!("native-x64\n0\n{}\n", lines.len());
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
        "flowc_native failed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        !stdout.contains("FLOW_ERR:"),
        "flowc_native reported error:\n{stdout}"
    );
    let mut hex = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOW_ELF_HEX_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOW_ELF_HEX_END" {
            break;
        }
        if inside {
            hex.push_str(line.trim());
        }
    }
    assert!(!hex.is_empty(), "missing FLOW_ELF_HEX output:\n{stdout}");
    decode_hex(&hex)
}

#[test]
fn flow_native_x64_elf_parity_and_reproducibility() {
    let dir = temp_dir("native-x64");
    let compiler_img = dir.join("flowc_native.flowb");
    let build = Command::new(flow_bin())
        .args(["build", "compiler/flowc_native.flow", "--collections", "-o"])
        .arg(&compiler_img)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "failed to build flowc_native.flow: {}",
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

    let cases: Vec<(&str, String, bool)> = vec![
        (
            "hello",
            fs::read_to_string("examples/hello.flow").unwrap(),
            true,
        ),
        (
            "repetition",
            fs::read_to_string("examples/repetition.flow").unwrap(),
            true,
        ),
        (
            "balance",
            fs::read_to_string("examples/balance.flow").unwrap(),
            true,
        ),
        (
            "factorial",
            fs::read_to_string("examples/factorial.flow").unwrap(),
            true,
        ),
        ("control_and_arith", custom_prog.to_string(), false),
    ];

    for (name, source, compare_rust_native) in &cases {
        let src_path = dir.join(format!("{name}.flow"));
        fs::write(&src_path, source).unwrap();

        // 1. Run with Rust interpreter (flow run)
        let run_out = Command::new(flow_bin())
            .args(["run"])
            .arg(&src_path)
            .output()
            .unwrap();
        assert!(
            run_out.status.success(),
            "flow run failed for {name}: {}",
            String::from_utf8_lossy(&run_out.stderr)
        );

        // 2. Compile with Flow-written native x86-64 compiler (compiler/flowc_native.flow)
        let elf_bytes = compile_flow_native_x64(&compiler_img, source);
        assert!(
            elf_bytes.len() > 0x100 && &elf_bytes[..7] == b"\x7fELF\x02\x01\x01",
            "invalid ELF64 header for {name}"
        );
        let elf_path = dir.join(format!("{name}.flow.elf"));
        fs::write(&elf_path, &elf_bytes).unwrap();
        fs::set_permissions(&elf_path, fs::Permissions::from_mode(0o755)).unwrap();

        // Execute standalone ELF directly on Linux (zero flowvm, zero Rust runtime)
        let elf_out = Command::new(&elf_path).output().unwrap();
        assert_eq!(
            elf_out.status.code(),
            run_out.status.code(),
            "exit code mismatch for {name}"
        );
        assert_eq!(
            elf_out.stdout, run_out.stdout,
            "stdout mismatch vs flow run for {name}"
        );
        assert!(elf_out.stderr.is_empty(), "unexpected stderr for {name}");

        // 3. Also compare against Rust flow native linux-x64
        if *compare_rust_native {
            let rust_elf = dir.join(format!("{name}.rust.elf"));
            let rust_nat = Command::new(flow_bin())
                .args(["native", "linux-x64"])
                .arg(&src_path)
                .arg("-o")
                .arg(&rust_elf)
                .output()
                .unwrap();
            assert!(
                rust_nat.status.success(),
                "rust native failed for {name}: {}",
                String::from_utf8_lossy(&rust_nat.stderr)
            );
            let rust_elf_out = Command::new(&rust_elf).output().unwrap();
            assert_eq!(
                elf_out.stdout, rust_elf_out.stdout,
                "stdout mismatch vs rust flow native for {name}"
            );
            assert_eq!(elf_out.status.code(), rust_elf_out.status.code());
        }
    }

    // 4. Reproducibility: two consecutive compilations must be byte-for-byte identical
    let fac_src = fs::read_to_string("examples/factorial.flow").unwrap();
    let elf_1 = compile_flow_native_x64(&compiler_img, &fac_src);
    let elf_2 = compile_flow_native_x64(&compiler_img, &fac_src);
    assert_eq!(
        elf_1, elf_2,
        "Flow-written native x86-64 ELF output must be byte-for-byte reproducible"
    );

    let _ = fs::remove_dir_all(&dir);
}

struct StorePkg<'a> {
    name: &'a str,
    version: &'a str,
    manifest: &'a str,
    source: &'a str,
}

fn run_flowpkg_flow(
    tool_img: &Path,
    cmd: &str,
    root_manifest: &str,
    store: &[StorePkg<'_>],
    lockfile: Option<&str>,
) -> String {
    let mut payload = String::new();
    payload.push_str(cmd);
    payload.push('\n');

    let root_lines: Vec<&str> = root_manifest.lines().collect();
    payload.push_str(&format!("{}\n", root_lines.len()));
    for l in &root_lines {
        payload.push_str(l);
        payload.push('\n');
    }

    payload.push_str(&format!("{}\n", store.len()));
    for pkg in store {
        payload.push_str(pkg.name);
        payload.push('\n');
        payload.push_str(pkg.version);
        payload.push('\n');
        let dlines: Vec<&str> = pkg.manifest.lines().collect();
        payload.push_str(&format!("{}\n", dlines.len()));
        for l in &dlines {
            payload.push_str(l);
            payload.push('\n');
        }
        let slines: Vec<&str> = pkg.source.lines().collect();
        payload.push_str(&format!("{}\n", slines.len()));
        for l in &slines {
            payload.push_str(l);
            payload.push('\n');
        }
    }

    if let Some(lock) = lockfile {
        let llines: Vec<&str> = lock.lines().collect();
        payload.push_str(&format!("{}\n", llines.len()));
        for l in &llines {
            payload.push_str(l);
            payload.push('\n');
        }
    }

    let mut child = Command::new(flowvm_bin())
        .arg(tool_img)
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
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "flowpkg.flow crashed:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn setup_rust_pkg_dir(dir: &Path, root_manifest: &str, store: &[StorePkg<'_>]) {
    fs::write(dir.join("Flow.pkg"), root_manifest).unwrap();
    fs::create_dir_all(dir.join("packages")).unwrap();
    for pkg in store {
        let pdir = dir.join("packages").join(pkg.name).join(pkg.version);
        fs::create_dir_all(&pdir).unwrap();
        fs::write(pdir.join("Flow.pkg"), pkg.manifest).unwrap();
        fs::write(pdir.join("main.flow"), pkg.source).unwrap();
    }
}

fn extract_lock_output(stdout: &str) -> Result<String, String> {
    if let Some(err) = stdout.lines().find(|l| l.starts_with("FLOWPKG_ERR:")) {
        return Err(err.to_string());
    }
    let mut out = String::new();
    let mut inside = false;
    for line in stdout.lines() {
        if line == "FLOWPKG_LOCK_BEGIN" {
            inside = true;
            continue;
        }
        if line == "FLOWPKG_LOCK_END" {
            break;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    Ok(out)
}

#[test]
fn flowpkg_flow_differential_parity() {
    let dir = temp_dir("flowpkg-diff");
    let tool_img = dir.join("flowpkg.flowb");
    let build = Command::new(flow_bin())
        .args(["build", "tools/flowpkg.flow", "--collections", "-o"])
        .arg(&tool_img)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "failed to build tools/flowpkg.flow: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    // Scenario 1: Multi-dependency diamond with caret + exact + zero-major rules
    let root_1 = "# Multi-dep test\napp ^1.0.0\nzero-minor ^0.2.1\nzero-patch ^0.0.3\n";
    let store_1 = vec![
        StorePkg {
            name: "app",
            version: "1.0.0",
            manifest: "core ^1.0.0\n",
            source: "Say \"app 1.0\"\n",
        },
        StorePkg {
            name: "app",
            version: "1.2.0",
            manifest: "core 1.1.0\n",
            source: "Say \"app 1.2\"\n",
        },
        StorePkg {
            name: "core",
            version: "1.1.0",
            manifest: "",
            source: "Say \"core 1.1\"\n",
        },
        StorePkg {
            name: "core",
            version: "1.2.0",
            manifest: "",
            source: "Say \"core 1.2\"\n",
        },
        StorePkg {
            name: "zero-minor",
            version: "0.2.5",
            manifest: "",
            source: "Say \"zm 0.2.5\"\n",
        },
        StorePkg {
            name: "zero-minor",
            version: "0.3.0",
            manifest: "",
            source: "Say \"zm 0.3.0\"\n",
        },
        StorePkg {
            name: "zero-patch",
            version: "0.0.3",
            manifest: "",
            source: "Say \"zp 0.0.3\"\n",
        },
        StorePkg {
            name: "zero-patch",
            version: "0.0.4",
            manifest: "",
            source: "Say \"zp 0.0.4\"\n",
        },
    ];

    let rust_case1 = dir.join("case1");
    fs::create_dir_all(&rust_case1).unwrap();
    setup_rust_pkg_dir(&rust_case1, root_1, &store_1);
    let rust_lock_out = Command::new(flowpkg_bin())
        .arg("lock")
        .current_dir(&rust_case1)
        .output()
        .unwrap();
    assert!(
        rust_lock_out.status.success(),
        "rust flowpkg lock failed: {}",
        String::from_utf8_lossy(&rust_lock_out.stderr)
    );
    let rust_lock = fs::read_to_string(rust_case1.join("Flow.lock")).unwrap();

    let flow_lock_raw = run_flowpkg_flow(&tool_img, "lock", root_1, &store_1, None);
    let flow_lock = extract_lock_output(&flow_lock_raw).unwrap();
    assert_eq!(
        flow_lock, rust_lock,
        "tools/flowpkg.flow FlowLock 1 output must match Rust flowpkg byte for byte"
    );

    // Verify lockfile with tools/flowpkg.flow
    let verify_ok = run_flowpkg_flow(&tool_img, "verify", root_1, &store_1, Some(&rust_lock));
    assert_eq!(verify_ok.trim(), "FLOWPKG_VERIFY_OK:4");

    // Verify tampered lockfile is rejected by tools/flowpkg.flow
    let tampered = rust_lock.replace("core 1.1", "core 9.9");
    let verify_bad = run_flowpkg_flow(&tool_img, "verify", root_1, &store_1, Some(&tampered));
    assert!(
        verify_bad.contains("FLOWPKG_ERR:"),
        "tampered lock must be rejected, got: {verify_bad}"
    );

    // Scenario 2: Conflict rejection (both Rust flowpkg and tools/flowpkg.flow must fail)
    let root_conflict = "alpha 1.0.0\nbeta 1.0.0\n";
    let store_conflict = vec![
        StorePkg {
            name: "alpha",
            version: "1.0.0",
            manifest: "shared 1.0.0\n",
            source: "Say \"a\"\n",
        },
        StorePkg {
            name: "beta",
            version: "1.0.0",
            manifest: "shared 2.0.0\n",
            source: "Say \"b\"\n",
        },
        StorePkg {
            name: "shared",
            version: "1.0.0",
            manifest: "",
            source: "Say \"s1\"\n",
        },
        StorePkg {
            name: "shared",
            version: "2.0.0",
            manifest: "",
            source: "Say \"s2\"\n",
        },
    ];
    let rust_case2 = dir.join("case2");
    fs::create_dir_all(&rust_case2).unwrap();
    setup_rust_pkg_dir(&rust_case2, root_conflict, &store_conflict);
    assert!(!Command::new(flowpkg_bin())
        .arg("lock")
        .current_dir(&rust_case2)
        .output()
        .unwrap()
        .status
        .success());
    let flow_conflict = run_flowpkg_flow(&tool_img, "lock", root_conflict, &store_conflict, None);
    assert!(extract_lock_output(&flow_conflict).is_err());

    // Scenario 3: Cycle rejection (a -> b -> a)
    let root_cycle = "a 1.0.0\n";
    let store_cycle = vec![
        StorePkg {
            name: "a",
            version: "1.0.0",
            manifest: "b 1.0.0\n",
            source: "Say \"a\"\n",
        },
        StorePkg {
            name: "b",
            version: "1.0.0",
            manifest: "a 1.0.0\n",
            source: "Say \"b\"\n",
        },
    ];
    let rust_case3 = dir.join("case3");
    fs::create_dir_all(&rust_case3).unwrap();
    setup_rust_pkg_dir(&rust_case3, root_cycle, &store_cycle);
    assert!(!Command::new(flowpkg_bin())
        .arg("lock")
        .current_dir(&rust_case3)
        .output()
        .unwrap()
        .status
        .success());
    let flow_cycle = run_flowpkg_flow(&tool_img, "lock", root_cycle, &store_cycle, None);
    assert!(extract_lock_output(&flow_cycle).is_err());

    // Scenario 4: Invalid package names and invalid constraints
    for bad_root in ["con 1.0.0\n", "com1 1.0.0\n", "pkg 1.02.0\n", "pkg ^1.2\n"] {
        let rc = dir.join(format!("bad-{}", bad_root.len()));
        let _ = fs::remove_dir_all(&rc);
        fs::create_dir_all(&rc).unwrap();
        setup_rust_pkg_dir(&rc, bad_root, &[]);
        assert!(
            !Command::new(flowpkg_bin())
                .arg("lock")
                .current_dir(&rc)
                .output()
                .unwrap()
                .status
                .success(),
            "rust flowpkg should reject {bad_root:?}"
        );
        let flow_bad = run_flowpkg_flow(&tool_img, "lock", bad_root, &[], None);
        assert!(
            extract_lock_output(&flow_bad).is_err(),
            "tools/flowpkg.flow should reject {bad_root:?}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), &to).unwrap();
        }
    }
}

fn find_posix_tool(name: &str) -> PathBuf {
    for dir in ["/bin", "/usr/bin"] {
        let p = Path::new(dir).join(name);
        if p.is_file() {
            return p;
        }
    }
    panic!("required POSIX utility '{name}' not found in /bin or /usr/bin");
}

#[test]
fn sdk_stripped_path_zero_toolchain_install_and_self_verify() {
    let dir = temp_dir("sdk-zero-toolchain");
    let sdk_src = dir.join("Flow");
    fs::create_dir_all(sdk_src.join("bin")).unwrap();

    // Populate staged SDK with freshly built binaries + bundled files
    for (name, src) in [
        ("flow", flow_bin()),
        ("flowvm", flowvm_bin()),
        ("flowpkg", flowpkg_bin()),
    ] {
        let dest = sdk_src.join("bin").join(name);
        fs::copy(src, &dest).unwrap();
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).unwrap();
    }
    copy_dir_recursive(Path::new("examples"), &sdk_src.join("examples"));
    copy_dir_recursive(Path::new("compiler"), &sdk_src.join("compiler"));
    copy_dir_recursive(Path::new("tools"), &sdk_src.join("tools"));
    fs::copy("sdk/install.sh", sdk_src.join("install.sh")).unwrap();
    fs::copy("sdk/verify.sh", sdk_src.join("verify.sh")).unwrap();
    fs::set_permissions(
        sdk_src.join("install.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    fs::set_permissions(sdk_src.join("verify.sh"), fs::Permissions::from_mode(0o755)).unwrap();

    // Generate SHA256SUMS for the staged SDK
    let sums_out = Command::new("sh")
        .arg("-c")
        .arg("find . -type f ! -name SHA256SUMS | sed 's|^\\./||' | sort | xargs sha256sum")
        .current_dir(&sdk_src)
        .output()
        .unwrap();
    assert!(sums_out.status.success());
    fs::write(sdk_src.join("SHA256SUMS"), &sums_out.stdout).unwrap();

    // Build an isolated POSIX-only PATH directory that explicitly excludes rustc, cargo, python3, python, node
    let posix_bin = dir.join("posix-bin");
    fs::create_dir_all(&posix_bin).unwrap();
    for util in [
        "sh",
        "awk",
        "basename",
        "cat",
        "chmod",
        "cmp",
        "cp",
        "dirname",
        "grep",
        "mkdir",
        "mktemp",
        "mv",
        "rm",
        "sha256sum",
        "tr",
        "wc",
    ] {
        let target = find_posix_tool(util);
        std::os::unix::fs::symlink(target, posix_bin.join(util)).unwrap();
    }

    // Sanity check: confirm rustc, cargo, python3, python, node are absent from posix_bin
    for forbidden in ["rustc", "cargo", "python3", "python", "node"] {
        assert!(
            !posix_bin.join(forbidden).exists(),
            "{forbidden} must not exist in stripped PATH"
        );
    }

    let clean_home = dir.join("home");
    fs::create_dir_all(&clean_home).unwrap();
    let prefix = dir.join("installed-sdk");
    let stripped_path = posix_bin.to_str().unwrap();

    // 1. Install SDK using ONLY stripped POSIX PATH
    let install_out = Command::new(posix_bin.join("sh"))
        .arg(sdk_src.join("install.sh"))
        .env_clear()
        .env("HOME", &clean_home)
        .env("SHELL", "/bin/sh")
        .env("PATH", stripped_path)
        .env("PREFIX", &prefix)
        .output()
        .unwrap();
    assert!(
        install_out.status.success(),
        "install.sh failed under stripped PATH:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&install_out.stderr),
        String::from_utf8_lossy(&install_out.stdout)
    );
    assert!(prefix.join("bin/flow").is_file());
    assert!(prefix.join("verify.sh").is_file());

    // 2. Run installed verify.sh using ONLY stripped POSIX PATH (zero rustc/cargo/python/node)
    let verify_out = Command::new(posix_bin.join("sh"))
        .arg(prefix.join("verify.sh"))
        .env_clear()
        .env("HOME", &clean_home)
        .env("TMPDIR", &dir)
        .env("PATH", stripped_path)
        .output()
        .unwrap();
    assert!(
        verify_out.status.success(),
        "verify.sh failed under stripped PATH:\nstderr: {}\nstdout: {}",
        String::from_utf8_lossy(&verify_out.stderr),
        String::from_utf8_lossy(&verify_out.stdout)
    );
    let verify_stdout = String::from_utf8_lossy(&verify_out.stdout);
    assert!(
        verify_stdout.contains("factorial=120"),
        "expected self-hosted factorial=120 verification, got: {verify_stdout}"
    );

    // 3. Uninstall cleanly under stripped POSIX PATH
    let uninstall_out = Command::new(posix_bin.join("sh"))
        .arg(sdk_src.join("install.sh"))
        .arg("--uninstall")
        .env_clear()
        .env("HOME", &clean_home)
        .env("SHELL", "/bin/sh")
        .env("PATH", stripped_path)
        .env("PREFIX", &prefix)
        .output()
        .unwrap();
    assert!(uninstall_out.status.success());
    assert!(!prefix.exists(), "uninstall left behind PREFIX");

    let _ = fs::remove_dir_all(&dir);
}
