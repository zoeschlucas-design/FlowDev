// Offline, single-version dependency resolution and registry CLI for Flow packages.
#![forbid(unsafe_code)]

use flow::pkg;
use std::{fs, path::Path};

const USAGE: &str = "Usage:
  flowpkg init <name>
  flowpkg add <name> <constraint>
  flowpkg publish --registry <dir> [--path <pkg_dir>]
  flowpkg install --registry <dir> [--stdlib <dir>]
  flowpkg search --registry <dir> [query]
  flowpkg lock
  flowpkg install --locked
  flowpkg install --from-lock
  flowpkg verify
  flowpkg --version";

fn flag_value(args: &[String], flag: &str) -> Result<Option<String>, String> {
    let Some(pos) = args.iter().position(|a| a == flag) else {
        return Ok(None);
    };
    let val = args
        .get(pos + 1)
        .ok_or_else(|| format!("Missing value after {flag}"))?;
    Ok(Some(val.clone()))
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] || args == ["-h"] || args == ["help"] {
        println!("{USAGE}");
        return Ok(());
    }
    if args == ["--version"] || args == ["-V"] {
        println!("FlowPkg {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    match args[0].as_str() {
        "init" => {
            if args.len() != 2 {
                return Err("Usage: flowpkg init <name>".into());
            }
            return pkg::cmd_init(&args[1], Path::new("."));
        }
        "add" => {
            if args.len() != 3 {
                return Err("Usage: flowpkg add <name> <constraint>".into());
            }
            return pkg::cmd_add(Path::new("."), &args[1], &args[2]);
        }
        "publish" => {
            let reg = flag_value(&args, "--registry")?
                .ok_or("Usage: flowpkg publish --registry <dir> [--path <pkg_dir>]")?;
            let path = flag_value(&args, "--path")?.unwrap_or_else(|| {
                // Allow positional package path before --registry if provided.
                if args.len() >= 2 && !args[1].starts_with("--") {
                    args[1].clone()
                } else {
                    ".".to_string()
                }
            });
            pkg::cmd_publish(Path::new(&path), Path::new(&reg))?;
            return Ok(());
        }
        "search" => {
            let reg = flag_value(&args, "--registry")?
                .ok_or("Usage: flowpkg search --registry <dir> [query]")?;
            let mut query: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--registry" {
                    i += 2;
                    continue;
                }
                if query.is_some() {
                    return Err("Usage: flowpkg search --registry <dir> [query]".into());
                }
                query = Some(args[i].clone());
                i += 1;
            }
            pkg::cmd_search(Path::new(&reg), query.as_deref())?;
            return Ok(());
        }
        "install" if args.iter().any(|a| a == "--registry") => {
            let reg = flag_value(&args, "--registry")?
                .ok_or("Usage: flowpkg install --registry <dir> [--stdlib <dir>]")?;
            let stdlib = flag_value(&args, "--stdlib")?;
            return pkg::cmd_install_registry(
                Path::new("."),
                Path::new(&reg),
                stdlib.as_deref().map(Path::new),
            );
        }
        _ => {}
    }

    let compare_store = args == ["install", "--locked"];
    if args != ["lock"]
        && !compare_store
        && args != ["install", "--from-lock"]
        && args != ["verify"]
    {
        return Err("Use flowpkg init, add, publish, search, lock, install --registry, install --locked, install --from-lock or verify".into());
    }
    let text = pkg::read_file_bounded(Path::new("Flow.pkg"), pkg::MAX_MANIFEST)?;
    let root = pkg::parse_manifest(&text)?;
    if args == ["lock"] {
        return pkg::cmd_lock(&text, &root);
    }
    let (chosen, sources) = pkg::load_lock(
        &pkg::read_file_bounded(Path::new("Flow.lock"), pkg::MAX_LOCK)?,
        &text,
        &root,
        compare_store,
    )?;
    let out = Path::new("flow-vendor");
    if args == ["verify"] {
        return pkg::cmd_verify(out, &sources);
    }
    fs::create_dir(out).map_err(|e| format!("Create flow-vendor: {e}"))?;
    for (n, src) in sources {
        let dir = out.join(&n);
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        pkg::put_new(&dir.join("main.flow"), &src)?;
        println!("Installed {n} {}", pkg::label(chosen[&n]));
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("FlowPkg: {e}");
        std::process::exit(1)
    }
}
