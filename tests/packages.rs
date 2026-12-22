use std::{fs, path::Path, process::Command};
fn pkg(root: &Path, name: &str, version: &str, deps: &str) {
    let dir = root.join("packages").join(name).join(version);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Flow.pkg"), deps).unwrap();
    fs::write(dir.join("main.flow"), format!("Say \"{name} {version}\"\n")).unwrap();
}
fn command(root: &Path, args: &[&str], success: bool) {
    let r = Command::new(env!("CARGO_BIN_EXE_flowpkg"))
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(
        r.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
}
#[test]
fn offline_lock_replay_and_rejection() {
    let root = std::env::temp_dir().join(format!("flowpkgs-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let run = |args: &[&str], ok| command(&root, args, ok);
    let spec = root.join("Flow.pkg");
    let lock = root.join("Flow.lock");
    fs::write(&spec, "app ^1.0.0\nbase 1.0.0\n").unwrap();
    pkg(&root, "app", "1.1.0", "base 2.0.0\n");
    pkg(&root, "app", "1.0.0", "base ^1.0.0\n");
    pkg(&root, "base", "1.0.0", "");
    pkg(&root, "base", "2.0.0", "");
    run(&["lock"], true);
    let snapshot = fs::read(&lock).unwrap();
    assert!(snapshot.starts_with(b"FlowLock 1\napp 1.0.0\nbase 1.0.0\n"));
    fs::remove_file(&lock).unwrap();
    run(&["lock"], true);
    assert_eq!(fs::read(&lock).unwrap(), snapshot);
    pkg(&root, "app", "1.2.0", "");
    run(&["install", "--locked"], true);
    run(&["install", "--locked"], false);
    let src = root.join("flow-vendor/app/main.flow");
    assert_eq!(fs::read_to_string(&src).unwrap(), "Say \"app 1.0.0\"\n");
    let image = root.join("app.flowb");
    assert!(Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("build")
        .arg(src)
        .arg("-o")
        .arg(&image)
        .status()
        .unwrap()
        .success());
    let out = Command::new(env!("CARGO_BIN_EXE_flowvm"))
        .arg(&image)
        .output()
        .unwrap();
    assert_eq!(out.stdout, b"app 1.0.0\n");
    fs::rename(root.join("flow-vendor"), root.join("previous")).unwrap();
    run(&["install", "--locked"], true);
    let second = root.join("rebuilt.flowb");
    assert!(Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("build")
        .arg(root.join("flow-vendor/app/main.flow"))
        .arg("-o")
        .arg(&second)
        .status()
        .unwrap()
        .success());
    assert_eq!(fs::read(image).unwrap(), fs::read(second).unwrap());
    fs::rename(root.join("flow-vendor"), root.join("second")).unwrap();
    fs::write(root.join("packages/base/1.0.0/main.flow"), "Say 5").unwrap();
    run(&["install", "--locked"], false);
    assert!(!root.join("flow-vendor").exists());
    fs::remove_file(lock).unwrap();
    pkg(&root, "cycle", "0.1.0", "cycle ^0.1.0");
    for bad in [
        "cycle 0.1.0",
        "../outside 1.0.0",
        "missing 2.0.0",
        "app ^3.0.0",
        "app 1.1.0\nbase 1.0.0",
        "con 1.0.0",
        "app ^0.0.1",
    ] {
        fs::write(&spec, bad).unwrap();
        run(&["lock"], false)
    }
    fs::remove_dir_all(root).unwrap()
}

#[test]
fn portable_restore_without_store_and_detect_modified_files() {
    let root = std::env::temp_dir().join(format!("flow-restore-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let spec = root.join("Flow.pkg");
    fs::write(&spec, "app 1.0.0\n").unwrap();
    pkg(&root, "app", "1.0.0", "base ^1.0.0\n");
    pkg(&root, "base", "1.0.0", "");
    let source = "Say \"🌿\"\r\n# blank lines\n\n# 123 456";
    fs::write(root.join("packages/app/1.0.0/main.flow"), source).unwrap();
    command(&root, &["lock"], true);
    fs::rename(root.join("packages"), root.join("offline")).unwrap();
    command(&root, &["install", "--locked"], false);
    command(&root, &["install", "--from-lock"], true);
    command(&root, &["verify"], true);
    let installed = root.join("flow-vendor/app/main.flow");
    assert_eq!(fs::read_to_string(&installed).unwrap(), source);
    fs::write(&installed, "Say 9").unwrap();
    command(&root, &["verify"], false);
    command(&root, &["install", "--from-lock"], false);
    assert_eq!(fs::read_to_string(installed).unwrap(), "Say 9");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn malformed_portable_locks_never_create_output() {
    let root = std::env::temp_dir().join(format!("flow-bad-restore-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Flow.pkg"), "a 1.0.0\n").unwrap();
    for text in [
        "FlowLock 2\n\n",
        "FlowLock 1\n../a 1.0.0\n\n",
        "FlowLock 1\na 1.0.0\na 1.0.0\n\n",
        "FlowLock 1\na 1.0.0\n\n8\na 1.0.0\n0 1\n🌿",
        "FlowLock 1\na 1.0.0\n\n8\na 1.0.0\n0 18446744073709551615\n",
        "FlowLock 1\na 1.0.0\n\n8\na 1.0.0\n0 1\naextra",
        "FlowLock 1\na 1.0.0\n\n8\na 1.0.0\n8 0\na 1.0.0\n",
        "FlowLock 1\na 2.0.0\n\n8\na 1.0.0\n0 0\n",
        "FlowLock 1\na 1.0.0\n\n8\na 2.0.0\n0 0\n",
        "FlowLock 1\na 1.0.0\n\n8\na 1.0.0\n8 0\nb 1.0.0\n",
    ] {
        fs::write(root.join("Flow.lock"), text).unwrap();
        command(&root, &["install", "--from-lock"], false);
        assert!(!root.join("flow-vendor").exists());
    }
    fs::remove_dir_all(root).unwrap()
}
