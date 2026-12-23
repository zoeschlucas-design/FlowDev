# Flow

**One language. Unlimited possibilities.**

**One meaning. Many expressions. Predictable results.**

Flow is an independently specified programming language designed to read like structured English.

See [the founding vision](FLOW_VISION.md), [capability matrix and progress](FLOW_CAPABILITIES.md) and [verified project history](PROJECT_STATE.md). The long-term roadmap extends beyond v1.0.

```flow
Say "Welcome to Flow!"
Set account balance to 100
Increase account balance by ten
Say "Your balance is " followed by account balance
```

## Run Flow

The compiler uses stable Rust and the standard library. Build from the repository root with Cargo. No third-party crates are required.

```sh
cargo build --release --locked
./target/release/flow --version
./target/release/flow --help
./target/release/flow repl
./target/release/flow check examples/functions.flow
./target/release/flow run examples/hello.flow
./target/release/flow examples/balance.flow
```

Use `cargo install --path . --locked` to install the command in Cargo's bin directory. Check validates the entire program without running it. Successful commands exit with zero. Errors go to stderr. Program output goes to stdout. `flow --help`, `-h` or `help` lists every command and flag, including `format`, `debug`, `build`, `disassemble`, `native`, `wasm`, `compose`, `specialize`, `parallel`, `tasks` and `repl`. `flow --version` or `-V` prints the version.

### Interactive REPL

`flow repl` reads statements from the terminal or a pipe and keeps definitions and variables between entries. Blocks such as `If`, `Repeat`, `While` and `Define` can span several lines and run once their closing marker arrives. A failed entry reports its diagnostic and changes nothing. `:help` lists commands, `:vars` (or `:state`) shows variables, `:clear` starts over, and `:quit`, `:exit` or end of input leaves. Add `--collections` for typed lists and `--budget N` for a step budget shared by the whole session. Prompts appear only when input is a terminal.

## How compilation works

The lexer tracks original spelling and Unicode scalar columns. The parser indexes the [standard vocabulary](vocabulary/fsv.tsv) by initial word and uses grammar context to choose phrases. In the registry, tabs separate fields, pipes separate synonyms, and an underscore stands for a phrase in its grammar. The full grammar in [FLOW_SPEC.md](FLOW_SPEC.md) is authoritative.

The checker collects signatures, resolves types and checks initialization and return paths. It annotates the canonical tree in place. Only the resulting typed program can enter the interpreter. The runtime uses isolated frames, reference-counted immutable text and checked fixed-point operations. Flow programs have access to host text streams only.

## Limits

Use `flow run program.flow --budget 2000000` to change the default one million steps. Statements, evaluated expressions and loop iterations each consume a step. Calls are limited to 64 active invocations and the evaluation stack to 256 levels. Source is limited to 8 MiB and 250,000 tokens. The parser allows 64 block levels, 64 recursive expression levels and 256 tokens per line. Text values and answers are bounded to 1 MiB each and total output to 4 MiB. Each run can create up to 64 MiB of cumulative text from input and concatenation. Use host process limits for untrusted programs. See [project state](PROJECT_STATE.md) for remaining work.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo test --release --lib benchmark -- --ignored --nocapture
```

See [AGENTS.md](AGENTS.md) and [CODEX_START.md](CODEX_START.md) for project instructions. Licensed under the [MIT License](LICENSE).

## Visual Studio Code

[Build and install Flow for VS Code](editors/vscode/README.md) for offline editing, compiler diagnostics, navigation and terminal execution. The language server uses VS Code's bundled runtime.

## SDK development builds

The compiler and FlowVM share the Rust library in src/lib.rs. See [installation](sdk/INSTALL.md). For a native build run `cargo build --release --locked`, build and package the VSIX as described above, then run `python sdk/package.py --verify`. The SDK workflow builds CI artifacts without publishing releases. Initial Windows and Ubuntu CI passed. See project state for revision-specific results. [Project state](PROJECT_STATE.md) tracks verified milestones.

## Portable bytecode preview

```sh
flow build examples/functions.flow -o demo.flowb
flow check demo.flowb
flow disassemble demo.flowb
flowvm demo.flowb
```

Build creates a new file and refuses to overwrite an existing path. With no output option it uses the source basename plus .flowb. The versioned [binary instruction format](docs/FLOWB.md) uses a verified structured interpreter shared with source execution.

## Opt-in lists

Run `flow --collections profiles/collections/names.flow` from the repository. The [collections profile](docs/COLLECTIONS.md) includes typed construction, value semantics, append, length and one-based indexing. Existing files use the unchanged 0.1 language by default.

## Offline packages

[FlowPkg](docs/PACKAGES.md) resolves local package versions, records exact source snapshots and installs a locked graph into a fresh flow-vendor directory. This preview handles single-file packages. The compiler does not import them automatically.

To transport a locked project without its package store, copy Flow.pkg and Flow.lock into a fresh directory and run `flowpkg install --from-lock`, then `flowpkg verify`. This trusts the source snapshots inside the lockfile.

## Native executable preview

```sh
flow native windows-x64 examples/balance.flow -o balance.exe
flow native linux-x64 examples/balance.flow -o balance
flow native linux-x64 examples/factorial.flow -o factorial
```

The [native backend](docs/NATIVE.md) emits standalone applications for a checked subset of Flow. Unsupported features are diagnosed before writing the executable.

## Canonical formatting

Run `flow format examples/balance.flow` to print a formatted copy without executing or overwriting the source. For list programs add `--collections`. VS Code's Format Document uses the same formatter with the editor's indentation settings. It preserves comments, original names and string contents. Before returning any changes, the compiler checks both programs and compares their typed instructions with source positions removed. Invalid input or an expansion exceeding compiler limits produces no rewrite.

### Source debugging

Open a saved program in [VS Code](editors/vscode/README.md), set a breakpoint on a statement and press F5. The adapter uses `flow debug FILE`. For a terminal session try `flow debug examples/hello.flow`. The runtime pauses before the first statement. Enter `step`, `next`, `out`, `go` or `quit`. Resume commands replace the current breakpoint list, so use e.g. `go 5 9` to stop at lines 5 and 9. The private debug records go to stderr and program output goes to stdout.

## WebAssembly preview

Run `flow wasm examples/balance.flow -o balance.wasm`. Open [the offline runner](sdk/wasm-runner.html) in a browser and select the file. The [WebAssembly guide](docs/WASM.md) describes the supported subset, resource limits and host interface.

The SDK includes a [package version selector written in Flow](docs/PACKAGES.md#check-a-candidate-set-in-flow). Run `flow tools/select-version.flow` to check candidates offline.

## Reusable Flow libraries

Try `flow compose stdlib/demos/trajectory.flow stdlib/FlowPhysics.flow -o trajectory.flow`, then `flow trajectory.flow`. See the [source library guide](stdlib/README.md) for bounds checking, statistics and motion calculations.

## Generic algorithms and parallel records

Use `flow specialize` to create checked, reusable Flow code from a typed template. Run independent input records across CPU threads with `flow parallel` or `flowvm parallel`. See [examples and limits](stdlib/README.md#generic-algorithms).

## Asynchronous task scheduling

Run `flow tasks stdlib/tasks/invoice.flowtasks --jobs 2` to compute parts and labor independently and pass the results to an invoice calculation. See the [task plan guide](stdlib/README.md#asynchronous-task-plans) for input ordering, cancellation and limits.

### Create a report from a text file

The [FlowIO example](stdlib/README.md#flowio-host-library) reads two amounts, calculates a closing balance, and saves it to an explicitly authorized new file. File access is restricted to grants supplied to the task runner.

## Flow 1.0.0 highlights

- **Modules (`--modules`):** `Use "<pkg>" as <alias>`, `Export <name>`, offline `Flow.lock`/`flow-vendor` verification, and multi-file diagnostics.
- **Custom types & structured errors:** Records, choices/enums with exhaustive `Match`, maps, nested lists, and `Try`/`Catch`/`Fail` error handling.
- **Embedded, freestanding, FFI & low-level memory:** `flow native --target embedded|freestanding`, capability-gated `flow ffi`, and `--profile low-level` fixed byte regions (`docs/TARGETS.md`, `docs/FFI_AND_MEMORY.md`).
- **Self-hosted compiler:** `compiler/flowc.flow` compiles Flow — including itself — to a byte-for-byte reproducible Stage 0 → 1 → 2 → 3 FlowB fixed point (`docs/SELF_HOSTING.md`).

## Toolchain Independence (Stage 1 Verified)

Flow is progressively migrating off Rust, Cargo, Python, and Node.js while keeping the Rust 1.0.0 bootstrap preserved (`bootstrap-rust-v1.0.0`) for recovery and reproducibility. See [docs/INDEPENDENCE.md](docs/INDEPENDENCE.md) for the full layer-by-layer matrix.

- **Verified toolchain-free on target machines (zero Rust, Cargo, Python, or Node.js):**
  - Distributed SDK installation (`sh install.sh`) and pure POSIX self-verification (`sh verify.sh`).
  - Self-hosted FlowB compilation (`compiler/flowc.flow`, Stage 1 == Stage 2 == Stage 3 fixed point).
  - Flow-written native Linux x86-64 ELF64 code generation & linking (`compiler/native_x64.flow` / `compiler/flowc_native.flow`).
  - Flow-written `Flow.pkg` / `FlowLock 1` package solver and lockfile verifier (`tools/flowpkg.flow`).
- **Still uses the preserved bootstrap until Stage 2:**
  - Rebuilding host `flow` / `flowvm` / `flowpkg` binaries from source (`cargo build --release --locked`) and packaging release ZIP archives (`sdk/package.py`).
