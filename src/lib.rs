// Strictly safe Rust across the compiler/runtime; only ffi.rs isolates the C-ABI boundary.
#![deny(unsafe_code)]
mod bytecode;
mod check;
mod compose;
pub mod concurrency;
mod editor;
pub mod ffi;
pub mod json;
mod lexer;
pub mod lowlevel;
pub mod mobile_ffi;
pub mod net_http;
pub use net_http::Capabilities;
pub use value::{MapKey, Ty, Value};
mod modules;
mod native;
mod parallel;
mod parser;
pub mod pkg;
mod repl;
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
const HELP: &str = "Flow — an English-first programming language

Usage:
  flow [run] FILE [--budget N] [--collections]   Run a .flow source or .flowb image
  flow check FILE [--collections]               Check a program without running it
  flow repl [--budget N] [--collections]        Start an interactive session
  flow format FILE [--collections]              Print a formatted copy of a source
  flow debug FILE [--budget N] [--collections]  Debug a source with breakpoints
  flow build FILE [-o OUT.flowb] [--collections] Compile a source to a FlowB image
  flow disassemble FILE.flowb                   List the instructions of an image
  flow native [--target] windows-x64|linux-x64|embedded|freestanding FILE -o OUT
                                                Build a native, embedded, or freestanding image
  flow ffi FILE [--allow-ffi NAME=PATH]         Run capability-gated C-ABI FFI calls
  flow --profile low-level FILE [--memory-budget N]
                                                Run an explicit low-level memory profile program
  flow wasm FILE -o OUT.wasm [--collections]    Build a WebAssembly module
  flow compose APP.flow LIB.flow [...] -o NEW.flow [--collections]
                                                Combine checked source libraries
  flow specialize FILE.flowtemplate NAME=TYPE [...] -o NEW.flow [--collections]
                                                Specialize a generic template
  flow parallel FILE --jobs N [--budget N] [--collections]
                                                Run independent input records in parallel
  flow tasks PLAN.flowtasks --jobs N [--read NAME=PATH] [--create NAME=PATH]
                                                Run an asynchronous task plan
  flow --version, flow -V                       Print the version
  flow --help, flow -h, flow help               Show this help

Options:
  --budget N       Set the step budget (default 1000000)
  --collections    Enable the opt-in collections profile (typed lists)
  --modules        Enable the opt-in local modules profile (Use/Export)
  --net            Enable capability-gated networking & HTTP/1.1 operations
  --concurrency    Enable capability-gated concurrent tasks & channels

Successful commands exit with zero. Errors go to stderr and program output to stdout.
";
const VM_HELP: &str = "FlowVM — runs compiled FlowB images

Usage:
  flowvm FILE.flowb [--budget N] [--collections]  Run a FlowB image
  flowvm check FILE.flowb                       Verify an image without running it
  flowvm disassemble FILE.flowb                 List the instructions of an image
  flowvm parallel FILE.flowb --jobs N [--budget N]
                                                Run independent input records in parallel
  flowvm tasks PLAN.flowtasks --jobs N [--read NAME=PATH] [--create NAME=PATH]
                                                Run an asynchronous task plan
  flowvm --version, flowvm -V                   Print the version
  flowvm --help, flowvm -h, flowvm help         Show this help

Options:
  --budget N       Set the step budget (default 1000000)

";
pub fn cli(runtime_only: bool) -> Result<(), String> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let collections = if let Some(i) = args.iter().position(|s| s == "--collections") {
        args.remove(i);
        true
    } else {
        false
    };
    let use_modules = if let Some(i) = args.iter().position(|s| s == "--modules") {
        args.remove(i);
        true
    } else {
        false
    };
    let allow_net = if let Some(i) = args.iter().position(|s| s == "--net") {
        args.remove(i);
        true
    } else {
        false
    };
    let allow_concurrency = if let Some(i) = args.iter().position(|s| s == "--concurrency") {
        args.remove(i);
        true
    } else {
        false
    };
    let capabilities = Capabilities {
        net: allow_net,
        concurrency: allow_concurrency,
    };
    if !runtime_only && args.first().is_some_and(|s| s == "specialize") {
        return parser::specialize::run(&args[1..], collections);
    }
    if !runtime_only && args.first().is_some_and(|s| s == "compose") {
        return compose::run(&args[1..], collections);
    }
    if !runtime_only && args.first().is_some_and(|s| s == "ffi" || s == "--ffi") {
        return ffi::run_cli(&args[1..]);
    }
    if !runtime_only && args.first().is_some_and(|s| s == "lowlevel") {
        return lowlevel::run_cli(&args[1..]);
    }
    if !runtime_only {
        if let Some(i) = args.iter().position(|s| s == "--profile") {
            let prof = args
                .get(i + 1)
                .ok_or("Expected a profile name after --profile (e.g. low-level)")?
                .clone();
            args.drain(i..=i + 1);
            match prof.as_str() {
                "low-level" => return lowlevel::run_cli(&args),
                other => return Err(format!("Unknown profile '{other}'. Supported: low-level")),
            }
        }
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
        if use_modules {
            for row in include_str!("../vocabulary/modules.tsv").lines().skip(1) {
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
    if args
        .first()
        .is_some_and(|a| matches!(a.as_str(), "--help" | "-h" | "help"))
    {
        print!("{}", if runtime_only { VM_HELP } else { HELP });
        return Ok(());
    }
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!(
            "{} {}",
            if runtime_only { "FlowVM" } else { "Flow" },
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if !runtime_only && args.first().is_some_and(|a| a == "repl") && args.len() == 1 {
        return repl::run(collections, budget);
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
    let mut embedded_limits = native::EmbeddedLimits::default();
    if !runtime_only && args.first().is_some_and(|s| s == "native") {
        if let Some(i) = args.iter().position(|s| s == "--no-opt") {
            args.remove(i);
            optimize = false;
        }
        if let Some(i) = args.iter().position(|s| s == "--stack-limit") {
            embedded_limits.stack_limit = args
                .get(i + 1)
                .and_then(|s| s.parse().ok())
                .ok_or("Expected an unsigned byte count after --stack-limit")?;
            args.drain(i..=i + 1);
        }
        if let Some(i) = args.iter().position(|s| s == "--static-limit") {
            embedded_limits.static_limit = args
                .get(i + 1)
                .and_then(|s| s.parse().ok())
                .ok_or("Expected an unsigned byte count after --static-limit")?;
            args.drain(i..=i + 1);
        }
        if let Some(i) = args.iter().position(|s| s == "--target") {
            if i + 1 >= args.len() {
                return Err("Expected a target after --target".into());
            }
            args.remove(i);
        }
    }
    let native = if !runtime_only && args.first().is_some_and(|s| s == "native") {
        let [_, target, src, flag, dest] = &args[..] else {
            return Err("Usage: flow native [--target] windows-x64|linux-x64|embedded|freestanding FILE -o OUTPUT".into());
        };
        if flag != "-o" || src.ends_with(".flowb") {
            return Err("Native compilation requires a source and -o OUTPUT".into());
        }
        let target = match target.as_str() {
            "windows-x64" => native::Target::Windows,
            "linux-x64" => native::Target::Linux,
            "embedded" => native::Target::Embedded,
            "freestanding" => native::Target::Freestanding,
            _ => return Err("Select windows-x64, linux-x64, embedded, or freestanding".into()),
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
        [_, src, _, _] if jobs.is_some() => (src, false),
        [_, _, src, _, _] if native.is_some() => (src, false),
        [a] if a == "--version" => {
            println!(
                "{} {}",
                if runtime_only { "FlowVM" } else { "Flow" },
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        [_, src, flag, dest] if wasm && flag == "-o" => {
            output = Some(dest);
            (src, false)
        }
        [_, src, flag, dest] if build && flag == "-o" => {
            output = Some(dest);
            (src, false)
        }
        [_, path] if build || list => (path, false),
        [a] if a != "run" && a != "check" => (a, false),
        [_, b] if format || debug => (b, false),
        [a, b] if a == "check" || a == "run" => (b, a == "check"),
        _ if args.is_empty() && !runtime_only => {
            eprint!("{HELP}");
            std::process::exit(1)
        }
        _ => {
            return Err(if runtime_only {
                "Usage: flowvm FILE.flowb [--budget N], flowvm parallel FILE.flowb --jobs N, flowvm tasks PLAN.flowtasks --jobs N, flowvm --help".into()
            } else {
                "Usage: flow [COMMAND] ...; run flow --help for every command and flag".into()
            })
        }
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
        return runtime::run_with_capabilities(
            typed,
            io::stdin().lock(),
            io::stdout().lock(),
            budget,
            capabilities,
        )
        .map_err(|e| e.render(path, ""));
    }
    let source_text = read_source(path)?;
    let source = source_text.as_str();
    if format {
        let bom = source.starts_with('\u{feff}');
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let formatted = if use_modules {
            parser::format::document_modules(path, source, collections, "    ")?
        } else {
            parser::format::document(source, collections, "    ")
                .map_err(|e| e.render(path, source))?
        };
        if bom {
            print!("\u{feff}")
        }
        print!("{formatted}");
        return Ok(());
    }
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (typed, sources) = if use_modules {
        modules::compile_source(path, source, collections)?
    } else {
        let typed = (if collections {
            compile_profile(source, true)
        } else {
            compile(source)
        })
        .map_err(|e| e.render(path, source))?;
        (typed, SourceTable::new(path, source))
    };
    if let Some(workers) = jobs {
        return parallel::run(typed, workers, budget, path, source);
    }
    if debug {
        return runtime::execute(typed, io::stdin().lock(), io::stdout().lock(), budget, true)
            .map_err(|e| e.render_in(&sources));
    }
    if wasm {
        let dest = output.ok_or("Usage: flow wasm FILE -o OUT.wasm")?;
        if !dest.ends_with(".wasm") {
            return Err("Expected a .wasm destination".into());
        }
        let data = wasm::compile(typed, budget).map_err(|e| e.render_in(&sources))?;
        return std::fs::File::create_new(dest)
            .and_then(|mut file| file.write_all(&data))
            .map_err(|e| format!("{dest}: {e}"));
    }
    if let Some((target, dest)) = native {
        let data = native::compile_with_options(
            typed,
            target,
            native::CompileOptions {
                budget,
                optimize,
                embedded: embedded_limits,
            },
        )
        .map_err(|e| e.render_in(&sources))?;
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
        runtime::run_with_capabilities(
            typed,
            io::stdin().lock(),
            io::stdout().lock(),
            budget,
            capabilities,
        )
    })
    .map_err(|error| error.render_in(&sources))
}
/// Compiles and executes Flow source code with explicit runtime capabilities.
pub fn run_source_with_capabilities(
    source: &str,
    collections: bool,
    capabilities: Capabilities,
    input: impl io::BufRead,
    output: impl Write,
    budget: u64,
) -> Result<(), String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let typed = compile_profile(source, collections).map_err(|e| e.render("<memory>", source))?;
    runtime::run_with_capabilities(typed, input, output, budget, capabilities)
        .map_err(|e| e.render("<memory>", source))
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
