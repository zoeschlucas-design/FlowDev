use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const FLOW: &str = env!("CARGO_BIN_EXE_flow");
const FLOWVM: &str = env!("CARGO_BIN_EXE_flowvm");
const FLOWPKG: &str = env!("CARGO_BIN_EXE_flowpkg");

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("flow-modules-{name}-{}-{id}", std::process::id()));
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

    fn add_package(&self, name: &str, version: &str, manifest: &str, source: &str) {
        self.write(&format!("packages/{name}/{version}/Flow.pkg"), manifest);
        self.write(&format!("packages/{name}/{version}/main.flow"), source);
    }

    fn lock_and_install(&self) {
        let lock = Command::new(FLOWPKG)
            .arg("lock")
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            lock.status.success(),
            "flowpkg lock failed: {}",
            String::from_utf8_lossy(&lock.stderr)
        );
        let install = Command::new(FLOWPKG)
            .args(["install", "--locked"])
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            install.status.success(),
            "flowpkg install failed: {}",
            String::from_utf8_lossy(&install.stderr)
        );
    }

    fn flow(&self, args: &[&str]) -> Output {
        Command::new(FLOW)
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn valid_modules_check_run_and_bytecode_parity() {
    let p = Project::new("valid");
    p.write(
        "Flow.pkg",
        "prices ^1.0.0
",
    );
    p.add_package(
        "tax",
        "1.0.0",
        "",
        r#"Export apply tax
Define apply tax with amount as decimal returning decimal
    Return amount times 1.1
End definition
"#,
    );
    p.add_package(
        "prices",
        "1.0.0",
        "tax ^1.0.0
",
        r#"Use "tax" as local tax
Export calculate total
Export currency label
Export emit receipt
Export emit banner
Define unit price returning decimal
    Return 12.5
End definition
Define calculate total with count as whole number returning decimal
    Set subtotal to count times result of unit price
    Return result of local tax's apply tax with (subtotal)
End definition
Define currency label returning text
    Return "USD"
End definition
Define emit receipt with count as whole number
    Say "Total (" followed by result of currency label followed by "): " followed by result of calculate total with (count)
End definition
Define emit banner
    Say "=== Receipt ==="
End definition
"#,
    );
    p.lock_and_install();

    p.write(
        "app.flow",
        r#"Use "prices" as shop
Run shop's emit banner
Say result of shop's calculate total with (4)
Say result of shop's currency label
Run shop's emit receipt with 4
"#,
    );

    let check = p.flow(&["check", "app.flow", "--modules"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(check.stdout.is_empty() && check.stderr.is_empty());

    let expected = "=== Receipt ===
55
USD
Total (USD): 55
";
    let run = p.flow(&["run", "app.flow", "--modules"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
    assert!(run.stderr.is_empty());

    let build = p.flow(&["build", "app.flow", "-o", "app.flowb", "--modules"]);
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let vm = Command::new(FLOWVM)
        .arg("app.flowb")
        .current_dir(p.path())
        .output()
        .unwrap();
    assert!(
        vm.status.success(),
        "{}",
        String::from_utf8_lossy(&vm.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&vm.stdout), expected);
    assert!(vm.stderr.is_empty());
}

#[test]
fn modules_combine_with_collections_profile() {
    let p = Project::new("collections");
    p.write(
        "Flow.pkg",
        "stats ^1.0.0
",
    );
    p.add_package(
        "stats",
        "1.0.0",
        "",
        r#"Export first value
Define first value with xs as list of whole number returning whole number
    Return item 1 of xs
End definition
"#,
    );
    p.lock_and_install();
    p.write(
        "app.flow",
        r#"Use "stats" as stats
Set nums to list of whole number (42, 7)
Say result of stats's first value with (nums)
"#,
    );
    let run = p.flow(&["run", "app.flow", "--modules", "--collections"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "42
"
    );
}

#[test]
fn private_and_unknown_symbols_rejected_with_locations() {
    let p = Project::new("private");
    p.write(
        "Flow.pkg",
        "prices ^1.0.0
",
    );
    p.add_package(
        "prices",
        "1.0.0",
        "",
        r#"Export public price
Define secret rate returning whole number
    Return 9
End definition
Define public price returning whole number
    Return result of secret rate
End definition
"#,
    );
    p.lock_and_install();

    p.write(
        "private.flow",
        r#"Use "prices" as shop
Say result of shop's secret rate
"#,
    );
    let r = p.flow(&["check", "private.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2003"), "{err}");
    assert!(err.contains("private to module 'prices'"), "{err}");
    assert!(err.contains("private.flow:2:5"), "{err}");

    p.write(
        "missing_sym.flow",
        r#"Use "prices" as shop
Say result of shop's nonexistent
"#,
    );
    let r = p.flow(&["check", "missing_sym.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2003"), "{err}");
    assert!(
        err.contains("Unknown definition 'nonexistent' in module 'prices'"),
        "{err}"
    );
    assert!(err.contains("missing_sym.flow:2:5"), "{err}");

    p.write(
        "missing_alias.flow",
        r#"Use "prices" as shop
Say result of ghost's public price
"#,
    );
    let r = p.flow(&["check", "missing_alias.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2003"), "{err}");
    assert!(err.contains("Unknown module alias 'ghost'"), "{err}");
    assert!(err.contains("missing_alias.flow:2:5"), "{err}");

    p.write(
        "bad_export.flow",
        "Export missing fn
",
    );
    let r = p.flow(&["check", "bad_export.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2003"), "{err}");
    assert!(
        err.contains("Unknown exported definition 'missing fn'"),
        "{err}"
    );
    assert!(err.contains("bad_export.flow:1:1"), "{err}");
}

#[test]
fn circular_imports_rejected_cleanly() {
    let p = Project::new("cycle");
    p.write(
        "Flow.pkg",
        "alpha ^1.0.0
beta ^1.0.0
",
    );
    p.add_package(
        "alpha",
        "1.0.0",
        "",
        r#"Use "beta" as b
Export ping
Define ping returning whole number
    Return result of b's pong
End definition
"#,
    );
    p.add_package(
        "beta",
        "1.0.0",
        "",
        r#"Use "alpha" as alpha modlpha mod
Export pong
Define pong returning whole number
    Return result of alpha mod's ping
End definition
"#,
    );
    p.lock_and_install();

    p.write(
        "app.flow",
        r#"Use "alpha" as alpha mod
Say result of alpha mod's ping
"#,
    );
    let r = p.flow(&["check", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2005"), "{err}");
    assert!(
        err.contains("Circular module import: alpha -> beta -> alpha"),
        "{err}"
    );
    assert!(err.contains("flow-vendor/beta/main.flow:1:1"), "{err}");
}

#[test]
fn missing_or_tampered_lock_and_vendor_rejected() {
    let p_nolock = Project::new("nolock");
    p_nolock.write(
        "app.flow",
        r#"Use "prices" as shop
Say 1
"#,
    );
    let r = p_nolock.flow(&["check", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2005"), "{err}");

    let p = Project::new("tampered");
    p.write(
        "Flow.pkg",
        "prices ^1.0.0
",
    );
    p.add_package(
        "prices",
        "1.0.0",
        "",
        r#"Export price
Define price returning whole number
    Return 10
End definition
"#,
    );
    p.lock_and_install();
    p.write(
        "app.flow",
        r#"Use "prices" as shop
Say result of shop's price
"#,
    );

    p.write(
        "unpinned.flow",
        r#"Use "other" as other
Say 1
"#,
    );
    let r = p.flow(&["check", "unpinned.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2005"), "{err}");
    assert!(err.contains("not pinned in Flow.lock"), "{err}");

    p.write(
        "flow-vendor/prices/main.flow",
        r#"Export price
Define price returning whole number
    Return 999
End definition
"#,
    );
    let r = p.flow(&["run", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2005"), "{err}");
    assert!(
        err.contains("Installed source differs from Flow.lock for 'prices'"),
        "{err}"
    );

    p.write(
        "Flow.lock",
        "FlowLock 999
",
    );
    let r = p.flow(&["check", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2005"), "{err}");
    assert!(err.contains("Unsupported Flow.lock format"), "{err}");
}

#[test]
fn top_level_actions_in_imported_library_rejected() {
    let p = Project::new("toplevel");
    p.write(
        "Flow.pkg",
        "badlib ^1.0.0
",
    );
    p.add_package(
        "badlib",
        "1.0.0",
        "",
        r#"Export greet
Define greet returning text
    Return "hi"
End definition
Say "side effect"
"#,
    );
    p.lock_and_install();
    p.write(
        "app.flow",
        r#"Use "badlib" as bad
Say result of bad's greet
"#,
    );
    let r = p.flow(&["check", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2004"), "{err}");
    assert!(err.contains("cannot contain top-level actions"), "{err}");
    assert!(err.contains("flow-vendor/badlib/main.flow:5:1"), "{err}");
}

#[test]
fn multi_file_compile_and_runtime_diagnostics_report_library_location() {
    let p_type = Project::new("diag-compile");
    p_type.write(
        "Flow.pkg",
        "broken ^1.0.0
",
    );
    p_type.add_package(
        "broken",
        "1.0.0",
        "",
        r#"Export bad
Define bad returning whole number
    Set x to 1
    Return "not a number"
End definition
"#,
    );
    p_type.lock_and_install();
    p_type.write(
        "app.flow",
        r#"Use "broken" as b
Say result of b's bad
"#,
    );
    let r = p_type.flow(&["check", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F2001"), "{err}");
    assert!(err.contains("flow-vendor/broken/main.flow:4:12"), "{err}");
    assert!(err.contains(r#"Return "not a number""#), "{err}");

    let p_rt = Project::new("diag-runtime");
    p_rt.write(
        "Flow.pkg",
        "calc ^1.0.0
",
    );
    p_rt.add_package(
        "calc",
        "1.0.0",
        "",
        r#"Export ratio
Define ratio with numerator as whole number and denominator as whole number returning decimal
    Set top to numerator
    Return top divided by denominator
End definition
"#,
    );
    p_rt.lock_and_install();
    p_rt.write(
        "app.flow",
        r#"Use "calc" as calc
Say result of calc's ratio with (10, 0)
"#,
    );
    let r = p_rt.flow(&["run", "app.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F3002"), "{err}");
    assert!(err.contains("flow-vendor/calc/main.flow:4:16"), "{err}");
    assert!(err.contains("Return top divided by denominator"), "{err}");
}

#[test]
fn format_round_trips_use_export_and_qualified_calls() {
    let p = Project::new("format");
    p.write(
        "Flow.pkg",
        "prices ^1.0.0
",
    );
    let lib_src = r#"  export   calculate total
define calculate total with n as whole number returning whole number
let total be n times 5
return total
end definition
"#;
    p.add_package("prices", "1.0.0", "", lib_src);
    p.lock_and_install();

    let fmt_lib = p.flow(&["format", "flow-vendor/prices/main.flow", "--modules"]);
    assert!(
        fmt_lib.status.success(),
        "{}",
        String::from_utf8_lossy(&fmt_lib.stderr)
    );
    let lib_out = String::from_utf8_lossy(&fmt_lib.stdout);
    assert_eq!(
        lib_out,
        "Export calculate total
Define calculate total with n as whole number returning whole number
    Set total to n multiplied by 5
    Return total
End definition
"
    );

    p.write(
        "app.flow",
        r#"  use "prices" as shop  # import prices
let cost be result of shop's calculate total with (3)
say cost
"#,
    );
    let fmt_app = p.flow(&["format", "app.flow", "--modules"]);
    assert!(
        fmt_app.status.success(),
        "{}",
        String::from_utf8_lossy(&fmt_app.stderr)
    );
    let app_out = String::from_utf8_lossy(&fmt_app.stdout);
    assert_eq!(
        app_out,
        r#"Use "prices" as shop # import prices
Set cost to result of shop's calculate total with (3)
Say cost
"#
    );

    p.write("formatted.flow", &app_out);
    let run = p.flow(&["run", "formatted.flow", "--modules"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "15
"
    );
}

#[test]
fn default_grammar_stays_clean_without_modules_flag() {
    let p = Project::new("default-grammar");
    p.write(
        "plain.flow",
        "Set use to 4
Set export to 6
Say use plus export
",
    );
    let r = p.flow(&["run", "plain.flow"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "10
"
    );

    p.write(
        "possessive.flow",
        "Say result of shop's price
",
    );
    let r = p.flow(&["check", "possessive.flow"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F1001"), "{err}");

    p.write(
        "nested.flow",
        r#"If true
    Use "prices" as shop
End if
"#,
    );
    let r = p.flow(&["check", "nested.flow", "--modules"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("F1003"), "{err}");
}
