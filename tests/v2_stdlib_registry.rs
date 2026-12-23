use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const FLOW: &str = env!("CARGO_BIN_EXE_flow");
const FLOWPKG: &str = env!("CARGO_BIN_EXE_flowpkg");

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "flow-v2-stdlib-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let full = self.0.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&full, text).unwrap();
        full
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_cmd(bin: &str, cwd: &Path, args: &[&str]) -> Output {
    Command::new(bin)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn repo_stdlib_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("stdlib")
}

#[test]
fn sha256_nist_vectors() {
    assert_eq!(
        flow::pkg::sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        flow::pkg::sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn all_seven_stdlib_packages_check_and_run_via_modules() {
    let stdlib_dir = repo_stdlib_dir();
    let pkgs = ["math", "strings", "json", "crypto", "http", "fs", "time"];

    // 1. Every stdlib package passes flow check --modules --collections standalone.
    for pkg in pkgs {
        let lib = stdlib_dir.join(pkg).join("src").join("lib.flow");
        assert!(lib.is_file(), "Missing {}", lib.display());
        let out = run_cmd(
            FLOW,
            &stdlib_dir,
            &["check", lib.to_str().unwrap(), "--modules", "--collections"],
        );
        assert!(
            out.status.success(),
            "flow check failed for stdlib/{pkg}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 2. Publish all 7 stdlib packages to a temp registry and install them into a consumer project.
    let reg = TempDir::new("stdlib-reg");
    for pkg in pkgs {
        let pkg_path = stdlib_dir.join(pkg);
        let pub_out = run_cmd(
            FLOWPKG,
            reg.path(),
            &[
                "publish",
                "--registry",
                reg.path().to_str().unwrap(),
                "--path",
                pkg_path.to_str().unwrap(),
            ],
        );
        assert!(
            pub_out.status.success(),
            "publish stdlib/{pkg} failed: {}",
            String::from_utf8_lossy(&pub_out.stderr)
        );
    }

    let app = TempDir::new("stdlib-consumer");
    let init = run_cmd(FLOWPKG, app.path(), &["init", "stdlib-demo"]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    for pkg in pkgs {
        let add = run_cmd(FLOWPKG, app.path(), &["add", pkg, "^1.0.0"]);
        assert!(
            add.status.success(),
            "add {pkg} failed: {}",
            String::from_utf8_lossy(&add.stderr)
        );
    }
    let inst = run_cmd(
        FLOWPKG,
        app.path(),
        &["install", "--registry", reg.path().to_str().unwrap()],
    );
    assert!(
        inst.status.success(),
        "install stdlib failed: {}",
        String::from_utf8_lossy(&inst.stderr)
    );

    let verify = run_cmd(FLOWPKG, app.path(), &["verify"]);
    assert!(
        verify.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&verify.stderr)
    );

    app.write(
        "src/main.flow",
        r#"Use "math" as m
Use "strings" as s
Use "json" as j
Use "crypto" as c
Use "http" as h
Use "fs" as f
Use "time" as t

# --- math ---
Say result of m's abs with (-42)
Say result of m's min with (9, 3)
Say result of m's max with (9, 3)
Say result of m's clamp with (15, 0, 10)
Say result of m's pow with (2, 10)
Say result of m's gcd with (48, 18)
Say result of m's lcm with (12, 18)
Say result of m's even check with (42)
Say result of m's odd check with (43)

# --- strings ---
Say result of s's empty check with ("")
Say result of s's starts prefix code with ("Flow", 70)
Say result of s's dup str with ("ab", 3)
Say result of s's pad left with ("42", 5, "0")
Set nums to list of whole number (10, 20, 30)
Say result of s's join ints with (nums, ",")
Say result of s's tally code with ("banana", 97)

# --- json ---
Say result of j's escape str with ("a\"b\\c\nd")
Set k1 to result of j's encode pair with ("ok", result of j's encode flag with (true))
Set k2 to result of j's encode pair with ("n", result of j's encode int with (7))
Set arr items to list of text (result of j's encode int with (1), result of j's encode null)
Set k3 to result of j's encode pair with ("xs", result of j's encode array with (arr items))
Set pairs to list of text (k1, k2, k3)
Set doc to result of j's encode object with (pairs)
Say doc
Say result of j's valid json with (doc)
Say result of j's valid json with ("{bad}")

# --- crypto ---
Say result of c's hex u32 with (result of c's adler32 with ("Wikipedia"))
Say result of c's hex u32 with (result of c's fnv1a with ("foobar"))
Say result of c's hex u32 with (result of c's crc32 with ("123456789"))
Say result of c's hex encode with ("Hi")
Say result of c's const time eq with ("secret", "secret")
Say result of c's const time eq with ("secret", "secreT")

# --- http ---
Say result of h's status phrase with (404)
Say result of h's url encode with ("hello world&x=1")
Say result of h's url decode with ("hello%20world%26x%3D1")
Say result of h's query lookup with ("?lang=flow&ver=2%2E0", "ver")
Set req to result of h's format request with ("POST", "/api", "example.com", "hi")
Say length of req
Say req is "POST /api HTTP/1.1\r\nHost: example.com\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi"
Set resp to result of h's format response with (200, "text/plain", "ok")
Say length of resp
Say resp is "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nok"

# --- fs ---
Say result of f's path join with ("/usr/local/", "bin/flow")
Say result of f's basename with ("/usr/local/bin/flow.exe")
Say result of f's dirname with ("/usr/local/bin/flow.exe")
Say result of f's extension with ("/usr/local/bin/flow.exe")
Say result of f's safe rel path with ("src/lib.flow")
Say result of f's safe rel path with ("../etc/passwd")
Say result of f's safe rel path with ("/abs/path")

# --- time ---
Say result of t's ms secs with (12500)
Say result of t's secs hms with (3661)
Say result of t's leap year with (2024)
Say result of t's leap year with (2100)
Say result of t's month days with (2024, 2)
Say result of t's month days with (2025, 2)
Say result of t's format iso date with (2026, 12, 5)
"#,
    );

    let run = run_cmd(
        FLOW,
        app.path(),
        &["run", "src/main.flow", "--modules", "--collections"],
    );
    assert!(
        run.status.success(),
        "flow run consumer failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );

    let expected = [
        // math
        "42",
        "3",
        "9",
        "10",
        "1024",
        "6",
        "36",
        "true",
        "true",
        // strings
        "true",
        "true",
        "ababab",
        "00042",
        "10,20,30",
        "3",
        // json
        r#"a\"b\\c\nd"#,
        r#"{"ok":true,"n":7,"xs":[1,null]}"#,
        "true",
        "false",
        // crypto (RFC/NIST exact hex digests)
        "11e60398",
        "bf9cf968",
        "cbf43926",
        "4869",
        "true",
        "false",
        // http
        "Not Found",
        "hello%20world%26x%3D1",
        "hello world&x=1",
        "2.0",
        "81",
        "true",
        "66",
        "true",
        // fs
        "/usr/local/bin/flow",
        "flow.exe",
        "/usr/local/bin",
        "exe",
        "true",
        "false",
        "false",
        // time
        "12",
        "01:01:01",
        "true",
        "false",
        "29",
        "28",
        "2026-12-05",
    ]
    .join("\n")
        + "\n";

    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
}

#[test]
fn flowpkg_full_registry_lifecycle_and_tamper_rejection() {
    let reg = TempDir::new("lifecycle-reg");
    let ws = TempDir::new("lifecycle-ws");

    // 1. Create and publish multiple versions of greeter (1.0.0, 1.1.0, 2.0.0).
    let versions = [
        ("1.0.0", "Hello v1.0.0"),
        ("1.1.0", "Hello v1.1.0"),
        ("2.0.0", "Hello v2.0.0"),
    ];
    for (ver, msg) in versions {
        let pkg_dir = ws.path().join(format!("greeter-{ver}"));
        fs::create_dir_all(pkg_dir.join("src")).unwrap();
        fs::write(
            pkg_dir.join("Flow.pkg"),
            format!(
                "# name: greeter\n# version: {ver}\n# description: Friendly greeting library\n"
            ),
        )
        .unwrap();
        fs::write(
            pkg_dir.join("src/lib.flow"),
            format!(
                "Export greet\nDefine greet returning text\n    Return \"{msg}\"\nEnd definition\n"
            ),
        )
        .unwrap();
        let pub_out = run_cmd(
            FLOWPKG,
            &pkg_dir,
            &["publish", "--registry", reg.path().to_str().unwrap()],
        );
        assert!(
            pub_out.status.success(),
            "publish {ver} failed: {}",
            String::from_utf8_lossy(&pub_out.stderr)
        );
    }

    // Verify deterministic index file exists with all 3 versions sorted.
    let idx_text = fs::read_to_string(reg.path().join("index/greeter.tsv")).unwrap();
    let idx_lines: Vec<_> = idx_text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    assert_eq!(idx_lines.len(), 3);
    assert!(idx_lines[0].starts_with("1.0.0\t"));
    assert!(idx_lines[1].starts_with("1.1.0\t"));
    assert!(idx_lines[2].starts_with("2.0.0\t"));

    // 2. Test flowpkg search --registry.
    let search_all = run_cmd(
        FLOWPKG,
        ws.path(),
        &["search", "--registry", reg.path().to_str().unwrap()],
    );
    assert!(search_all.status.success());
    let search_stdout = String::from_utf8_lossy(&search_all.stdout);
    assert!(
        search_stdout.contains("greeter 2.0.0 - Friendly greeting library"),
        "unexpected search output: {search_stdout}"
    );

    let search_filtered = run_cmd(
        FLOWPKG,
        ws.path(),
        &[
            "search",
            "--registry",
            reg.path().to_str().unwrap(),
            "friendly",
        ],
    );
    assert!(search_filtered.status.success());
    assert!(String::from_utf8_lossy(&search_filtered.stdout).contains("greeter 2.0.0"));

    let search_miss = run_cmd(
        FLOWPKG,
        ws.path(),
        &[
            "search",
            "--registry",
            reg.path().to_str().unwrap(),
            "nonexistent",
        ],
    );
    assert!(search_miss.status.success());
    assert!(String::from_utf8_lossy(&search_miss.stdout).contains("No packages found"));

    // 3. Init a consumer app, add greeter ^1.0.0 (resolves to 1.1.0, not 2.0.0) + stdlib math.
    let app = TempDir::new("lifecycle-app");
    let init = run_cmd(FLOWPKG, app.path(), &["init", "my-app"]);
    assert!(init.status.success());
    assert!(app.path().join("Flow.pkg").is_file());
    assert!(app.path().join("src/main.flow").is_file());

    let add_g = run_cmd(FLOWPKG, app.path(), &["add", "greeter", "^1.0.0"]);
    assert!(add_g.status.success());
    let add_m = run_cmd(FLOWPKG, app.path(), &["add", "math", "^1.0.0"]);
    assert!(add_m.status.success());

    let inst = run_cmd(
        FLOWPKG,
        app.path(),
        &[
            "install",
            "--registry",
            reg.path().to_str().unwrap(),
            "--stdlib",
            repo_stdlib_dir().to_str().unwrap(),
        ],
    );
    assert!(
        inst.status.success(),
        "install failed: {}",
        String::from_utf8_lossy(&inst.stderr)
    );
    let inst_out = String::from_utf8_lossy(&inst.stdout);
    assert!(inst_out.contains("Installed greeter 1.1.0"), "{inst_out}");
    assert!(inst_out.contains("Installed math 1.0.0"), "{inst_out}");

    // Verify canonical Flow.lock and flow-vendor/
    let lock_text = fs::read_to_string(app.path().join("Flow.lock")).unwrap();
    assert!(lock_text.starts_with("FlowLock 1\ngreeter 1.1.0\nmath 1.0.0\n"));
    assert!(app.path().join("flow-vendor/greeter/main.flow").is_file());
    assert!(app.path().join("flow-vendor/math/main.flow").is_file());

    let verify = run_cmd(FLOWPKG, app.path(), &["verify"]);
    assert!(verify.status.success());

    // Execute the installed packages via flow run --modules --collections
    app.write(
        "src/main.flow",
        r#"Use "greeter" as g
Use "math" as m
Say result of g's greet
Say result of m's gcd with (54, 24)
"#,
    );
    let run = run_cmd(
        FLOW,
        app.path(),
        &["run", "src/main.flow", "--modules", "--collections"],
    );
    assert!(
        run.status.success(),
        "flow run failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello v1.1.0\n6\n");

    // 4. Tamper with greeter-1.1.0 in the registry and confirm SHA-256 verification rejects it!
    let tampered_file = reg.path().join("packages/greeter-1.1.0/main.flow");
    fs::write(
        &tampered_file,
        "Export greet\nDefine greet returning text\n    Return \"PWNED\"\nEnd definition\n",
    )
    .unwrap();

    let victim = TempDir::new("tamper-victim");
    assert!(run_cmd(FLOWPKG, victim.path(), &["init", "victim"])
        .status
        .success());
    assert!(
        run_cmd(FLOWPKG, victim.path(), &["add", "greeter", "^1.0.0"])
            .status
            .success()
    );
    let bad_inst = run_cmd(
        FLOWPKG,
        victim.path(),
        &["install", "--registry", reg.path().to_str().unwrap()],
    );
    assert!(
        !bad_inst.status.success(),
        "install should have rejected tampered package!"
    );
    let err = String::from_utf8_lossy(&bad_inst.stderr);
    assert!(
        err.contains("SHA-256 mismatch"),
        "expected SHA-256 mismatch error, got: {err}"
    );
    assert!(!victim.path().join("flow-vendor").exists());
    assert!(!victim.path().join("Flow.lock").exists());
}
