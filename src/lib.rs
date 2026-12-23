#![forbid(unsafe_code)]
mod bytecode;
mod check;
mod compose;
mod editor;
mod lexer;
mod native;
mod parallel;
mod parser;
mod runtime;
mod tasks;
mod value;
mod vocabulary;
mod wasm;
use std::collections::HashMap;
use std::io::{self, Write};
use value::*;
mod ast;
mod diagnostic;
use ast::*;
use diagnostic::*;
use std::io::Read;
fn compile(source: &str) -> Res<check::Typed> {
    compile_profile(source, false)
}
fn compile_profile(source: &str, collections: bool) -> Res<check::Typed> {
    let lines = lexer::lex(source)?;
    check::analyze(parser::parse(lines, collections)?)
}
pub fn cli(runtime_only: bool) -> Result<(), String> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let collections = if let Some(i) = args.iter().position(|s| s == "--collections") {
        args.remove(i);
        true
    } else {
        false
    };
    if !runtime_only && args.first().is_some_and(|s| s == "specialize") {
        return parser::specialize::run(&args[1..], collections);
    }
    if !runtime_only && args.first().is_some_and(|s| s == "compose") {
        return compose::run(&args[1..], collections);
    }
    if !runtime_only && args.first().is_some_and(|s| s == "--editor") {
        let size = args
            .get(1)
            .map(|s| s.parse::<u64>())
            .transpose()
            .map_err(|_| "Invalid document length")?
            .unwrap_or(u64::MAX);
        return editor::inspect(
            collections,
            io::stdin().lock().take(size),
            io::stdout().lock(),
        )
        .map_err(|e| e.to_string());
    }
    if !runtime_only && args == ["--vocabulary"] {
        print!("{}", include_str!("../vocabulary/fsv.tsv"));
        if collections {
            for row in include_str!("../vocabulary/collections.tsv")
                .lines()
                .skip(1)
            {
                println!("{row}")
            }
        }
        return Ok(());
    }
    if !runtime_only && args.first().is_some_and(|a| a == "--format-stdin") {
        let [_, len, width] = &args[..] else {
            return Err("Expected length and indentation".into());
        };
        let size = len.parse::<u64>().map_err(|_| "Invalid length")?;
        let width = width.parse::<usize>().map_err(|_| "Invalid width")?;
        if width > 16 || size > 8388608 {
            return Err("Formatting limit exceeded".into());
        }
        let unit = if width == 0 {
            "\t".to_owned()
        } else {
            " ".repeat(width)
        };
        let mut input = String::new();
        io::stdin()
            .lock()
            .take(size)
            .read_to_string(&mut input)
            .map_err(|e| e.to_string())?;
        let text = parser::format::document(&input, collections, &unit)
            .map_err(|e| e.render("<editor>", &input))?;
        print!("{text}");
        return Ok(());
    }
    let format = !runtime_only && args.first().is_some_and(|a| a == "format") && args.len() == 2;
    let mut budget = 1_000_000;
    if let Some(i) = args.iter().position(|x| x == "--budget") {
        budget = args
            .get(i + 1)
            .and_then(|s| s.parse().ok())
            .ok_or("Expected an unsigned step budget")?;
        args.drain(i..=i + 1);
    }
    if args.first().is_some_and(|s| s == "tasks") && args.len() > 1 {
        return tasks::run(&args[1..], collections, budget);
    }
    let jobs = if args.first().is_some_and(|x| x == "parallel") && args.len() > 1 {
        let [_, _, flag, n] = args.as_slice() else {
            return Err(parallel::USAGE.into());
        };
        if flag != "--jobs" {
            return Err(parallel::USAGE.into());
        }
        Some(
            n.parse::<usize>()
                .ok()
                .filter(|v| (1..=8).contains(v))
                .ok_or(parallel::USAGE)?,
        )
    } else {
        None
    };
    let mut optimize = true;
    if args.first().is_some_and(|s| s == "native") && args.last().is_some_and(|s| s == "--no-opt") {
        args.pop();
        optimize = false;
    }
    let native = if !runtime_only && args.first().is_some_and(|s| s == "native") {
        let [_, target, src, flag, dest] = &args[..] else {
            return Err("Usage: flow native windows-x64|linux-x64 FILE -o OUTPUT".into());
        };
        if flag != "-o" || src.ends_with(".flowb") {
            return Err("Native compilation requires a source and -o OUTPUT".into());
        }
        let target = match target.as_str() {
            "windows-x64" => native::Target::Windows,
            "linux-x64" => native::Target::Linux,
            _ => return Err("Select windows-x64 or linux-x64".into()),
        };
        Some((target, dest))
    } else {
        None
    };
    let wasm = !runtime_only && args.first().is_some_and(|s| s == "wasm");
    let debug = !runtime_only && args.len() == 2 && args[0] == "debug";
    let build = !runtime_only && args.first().is_some_and(|x| x == "build");
    let list = args.first().is_some_and(|x| x == "disassemble");
    let mut output = None;
    let (path, check) = match &args[..] {
        [_,src,_,_] if jobs.is_some()=>(src,false),
        [_,_,src,_,_] if native.is_some()=>(src,false),
        [a] if a == "--version" => {
            println!(
                "{} {}",
                if runtime_only { "FlowVM" } else { "Flow" },
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        [_,src,flag,dest] if wasm && flag=="-o"=>{output=Some(dest);(src,false)},
        [_,src,flag,dest] if build && flag=="-o"=>{output=Some(dest);(src,false)},
        [_,path] if build||list => (path,false),
        [a] if a != "run" && a != "check" => (a, false),
        [_,b] if format || debug =>(b,false),
        [a, b] if a == "check" || a == "run" => (b, a == "check"),
        _ => return Err("Usage: flow [run|check|format|debug|disassemble] FILE [--budget N], flow build FILE [-o OUT.flowb], flow wasm FILE -o OUT.wasm, or flow --version".into()),
    };
    if list || path.ends_with(".flowb") {
        if build || format || debug || wasm {
            return Err("This command expects a .flow source file".into());
        }
        let mut image = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(bytecode::MAX as u64 + 1).read_to_end(&mut image))
            .map_err(|e| format!("{path}: {e}"))?;
        let (typed, listing) = bytecode::decode(&image, list)
            .map_err(|e| format!("Flow error F4001 — {e} in {path}"))?;
        if let Some(s) = listing {
            print!("{s}");
            return Ok(());
        }
        if check {
            return Ok(());
        }
        if let Some(workers) = jobs {
            return parallel::run(typed, workers, budget, path, "");
        }
        return runtime::run(typed, io::stdin().lock(), io::stdout().lock(), budget)
            .map_err(|e| e.render(path, ""));
    }
    let source_text = read_source(path)?;
    let source = source_text.as_str();
    if format {
        let bom = source.starts_with('\u{feff}');
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let formatted = parser::format::document(source, collections, "    ")
            .map_err(|e| e.render(path, source))?;
        if bom {
            print!("\u{feff}")
        }
        print!("{formatted}");
        return Ok(());
    }
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let typed = (if collections {
        compile_profile(source, true)
    } else {
        compile(source)
    })
    .map_err(|e| e.render(path, source))?;
    if let Some(workers) = jobs {
        return parallel::run(typed, workers, budget, path, source);
    }
    if debug {
        return runtime::execute(typed, io::stdin().lock(), io::stdout().lock(), budget, true)
            .map_err(|e| e.render(path, source));
    }
    if wasm {
        let dest = output.ok_or("Usage: flow wasm FILE -o OUT.wasm")?;
        if !dest.ends_with(".wasm") {
            return Err("Expected a .wasm destination".into());
        }
        let data = wasm::compile(typed, budget).map_err(|e| e.render(path, source))?;
        return std::fs::File::create_new(dest)
            .and_then(|mut file| file.write_all(&data))
            .map_err(|e| format!("{dest}: {e}"));
    }
    if let Some((target, dest)) = native {
        let data =
            native::compile(typed, target, budget, optimize).map_err(|e| e.render(path, source))?;
        let mut output = std::fs::File::create_new(dest).map_err(|e| format!("{dest}: {e}"))?;
        output.write_all(&data).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if matches!(target, native::Target::Linux) {
            use std::os::unix::fs::PermissionsExt;
            output
                .set_permissions(std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if build {
        let file = output
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(path).with_extension("flowb"));
        if !file.extension().is_some_and(|x| x == "flowb") {
            return Err("Choose a .flowb destination".into());
        }
        let image = bytecode::encode(typed);
        bytecode::decode(&image, false).map_err(|e| format!("Flow error F4001 — {e}"))?;
        return std::fs::File::create_new(&file)
            .and_then(|mut f| f.write_all(&image))
            .map_err(|e| format!("{}: {e}", file.display()));
    }
    (if check {
        Ok(())
    } else {
        runtime::run(typed, io::stdin().lock(), io::stdout().lock(), budget)
    })
    .map_err(|error| error.render(path, source))
}
#[cfg(test)]
mod tests;

const MAX_SOURCE: u64 = 8 * 1024 * 1024;
fn read_source(path: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_SOURCE + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > MAX_SOURCE {
        return Err(format!("Flow error F3008 — Source exceeds 8 MiB in {path}"));
    }
    let source = String::from_utf8(bytes).map_err(|e| {
        let offset = e.utf8_error().valid_up_to();
        let prefix = std::str::from_utf8(&e.as_bytes()[..offset])
            .unwrap()
            .trim_start_matches('\u{feff}');
        let line = prefix.bytes().filter(|&c| c == b'\n').count() + 1;
        let col = prefix.rsplit('\n').next().unwrap().chars().count() + 1;
        format!(
            "Flow error F1001 — Invalid UTF-8 at byte {}\n{path}:{line}:{col}",
            offset
        )
    })?;
    Ok(source)
}
