# Flow 1.0.0

## Verified milestone

The Rust bootstrap compiler and typed-tree interpreter run the four checked-in examples. The CLI supports run, check, --version and direct filenames. This is a development build. Full v0.1 conformance and a public release remain pending.

## Changes and decisions

- Cargo.toml and Cargo.lock define a standard-library-only executable with overflow checks enabled in release builds.
- src/main.rs defines the CLI. src/diagnostic.rs renders errors with bounded source windows. src/ast.rs defines the shared tree. src/lexer.rs preserves token positions and spelling. src/vocabulary.rs indexes vocabulary/fsv.tsv and generates written numbers from zero through 999. src/parser.rs normalizes synonyms, precedence, blocks and definitions.
- src/check.rs resolves function signatures, checks types, intersects initialized names at branch joins and validates returns and loop control. The annotated tree is wrapped as Typed after validation. No raw source is evaluated by the runtime.
- src/runtime.rs handles control flow, fresh call frames, typed input, output and resource accounting. src/value.rs uses signed 64-bit coefficients and i128 intermediates for exact arithmetic.
- src/tests.rs and tests/cli.rs cover unit checks, F01–F30, additional regressions and example fixtures. README.md and AGENTS.md document the workflow. FLOW_SPEC.md, CODEX_START.md, examples and expected outputs are unchanged.

## Verification on Linux x86-64, Rust 1.100.1

Debug build, release build, formatting and Clippy with warnings denied passed. 5 unit tests and 67 CLI tests passed in both debug and release builds. The separately invoked benchmark passed. All four examples matched their existing fixtures byte for byte, with exit status zero and empty stderr. Check mode emitted no output.

The manual benchmark command in README.md measures medians of 11 samples in one optimized process after vocabulary initialization. Compiling an assignment and 10,000 updates took 14.70 ms. Executing 100,000 increments in a previously compiled loop took 13.71 ms. Linux VmHWM was 15,796 KiB for the entire benchmark process. These are local observations, not throughput guarantees.

## Limitations and next milestones

- See README.md for limits. No aggregate heap quota, host cancellation API or input timeout. The CLI caps source bytes, token count and cumulative runtime text creation. Other allocations depend on host resources. Invalid UTF-8 includes byte offset, line and scalar column. Diagnostics stop at the first error.
- Tests cover mandatory table cases, not every possible syntax combination. Audit diagnostic codes and locations, stress large inputs and test additional platforms before release.
- The typed representation shares tree nodes with the parser. Names remain string keys. Profile symbol slots and a separate lowered instruction representation before optimizing.
- Next, document and test versioned portable bytecode with an artifact verifier and differential tests against the interpreter. Design optional libraries around explicit host capabilities. Native compilation, formatter, debugger and self-hosting remain future milestones.

## Editor milestone

editors/vscode contains the offline extension, separate LSP server, generated TextMate grammar, snippets, configuration, launch-only inline DAP adapter, package scripts and tests. src/editor.rs, src/main.rs and src/parser.rs expose compiler analysis and vocabulary without running programs. src/tests.rs verifies scoped metadata. The source language is unchanged.

73 Rust checks passed in debug. Four Node integration tests passed against the installed VSIX on Linux, covering stdio and IPC, TextMate and snippets, and DAP messages. VS Code 1.151.1 installed the VSIX in an isolated profile. The development extension passed test/host.js in a real extension host with .flow recognition, definition lookup and a terminal task exiting successfully. The package is unpublished. Desktop checks on macOS and Windows, interactive debugging, cross-file modules and formatting beyond indentation remain outstanding.

## SDK packaging milestone, 0.1.0-dev

Cargo.toml and src/lib.rs share the existing compiler and runtime between src/main.rs (flow) and src/bin/flowvm.rs (source execution). sdk/ contains the archive builder, install guide, POSIX installer, Windows PATH helper and per-user NSIS installer. .github/workflows/sdk.yml defines native Windows, Linux and macOS builds, packaging and smoke checks. The VSIX includes the server and uses VS Code's runtime. The standalone server script for external editors requires a compatible Node host.

Local results on Linux x64: release suite 73 passed, formatting and Clippy clean. Median compile 16.10 ms and runtime 14.31 ms, benchmark peak 15,820 KiB (same workload). Both SDK executables matched all four fixtures. Installing twice into a temporary home produced a single PATH entry. Rust 1.100.1 and Zig 0.14.1 cross-linked Windows x64 GNU and Apple arm64/x64 binaries. ZIP integrity and executable formats were checked. NSIS 3.11 produced the Windows installer. No Windows or macOS execution, signing, notarization or installer verification is claimed. Run the CI matrix on native hosts before declaring SDK completion.

GitHub description update attempted after the editor milestone. Repository metadata write failed with HTTP 403 Resource not accessible by integration. The current description remains “Flow Programing Language”. Code push succeeded. Desired description: Flow v0.1-dev | Rust compiler and offline VS Code integration verified on Linux. SDK in development. Updating metadata needs repository Administration write access for the GitHub integration. No release or Marketplace publication was authorized. No completion date has been set.

Native SDK CI follow-up: Ubuntu passed. Windows job 158077033389 showed checkout converting the balance.stdout golden newline from 10 to 13,10. .gitattributes now preserves LF for fixtures, registry and shell scripts. The compiler output stayed unchanged. CI rerun pending.

## Portable execution milestone, development format 1

src/bytecode.rs encodes, decodes, validates and disassembles structured prefix instructions. src/lib.rs dispatches build, check, disassemble and execution. The VM interprets decoded nodes using the existing checked runtime. docs/FLOWB.md describes layout and limits. sdk/package.py now verifies artifacts against all fixtures. No source semantics changed.

Linux results: 75 tests passed in debug and release. src/tests.rs checks corrupt structures, truncations, mutations and round trips. tests/cli.rs compares successful compilation and execution across source and bytecode for the shared case suite, including stdout, exit code, first diagnostic and location. Errors omit original source excerpts when only an image is available. Release benchmark medians of 11 (single test thread): source compile 15.48 ms, encoding after compile 1.45 ms, verification and loading 4.92 ms for 10,001 statements. Running 100,000 increments took 14.35 ms from a source-compiled tree and 13.45 ms from a decoded tree. Both use the same execution engine. Treat timing variation as noise.

Open gates: verify native platform matrix and installer, increase verifier stress coverage and assess resource usage. Continue with approval-gated language expansion and independent local package tooling. No native backend or self-hosting is claimed.

## Founding objectives and evidence tracking

FLOW_VISION.md is the long-term authority. FLOW_CAPABILITIES.md separates the current engineering evidence from the wider ambition. It starts at 12/50 equally weighted outcomes, including the native Windows installer and PATH checks (job 158079118073) and Ubuntu SDK job 158079118239 on 56d028f. macOS was queued at inspection. The 50 outcomes measure roadmap coverage, not elapsed effort or v1.0 release gates. AGENTS.md, README.md and SDK documentation now preserve this distinction. Lucas approved an opt-in list profile with typed construction, append, length, one-based indexing, value semantics and bounds errors. Other language extensions still need approval.

## Collections profile 1

The approved opt-in profile spans the Rust parser, checker, runtime, editor analysis, bytecode and vocabulary/collections.tsv. docs/COLLECTIONS.md specifies the supported subset and profiles/collections/names.flow demonstrates it. Default 0.1 names and syntax remain unchanged. Editor execution and analysis select the same profile. Format 2 explicitly signals collection instructions. Shared lists use copy-on-write and charge copies to a separate allocation budget. No nested lists or list-wide I/O.

Linux debug and release each passed 77 tests. Formatting and Clippy passed. Eleven-sample release medians were 6.63 ms for 100,000 appends, 16.56 ms to compile 10,001 statements, 1.47 ms to encode and 4.62 ms to load them. Source and image runs of the 100,000-increment benchmark measured 14.01 and 14.41 ms. Native CI jobs 158082340650 and 158082340943 passed for the preceding bytecode SDK on Ubuntu and Windows. macOS jobs remain queued. Coverage is now 13/50 broad objectives. Next priorities are cross-platform image exchange, package locks and approved module/type design.

The Linux reference images in tests/images exercise both bytecode generations. tests/cli.rs loads each with FlowVM and verifies byte-exact regeneration. Linux passed all 78 debug and release tests and the editor host smoke test. The native CI matrix will run the same interchange checks. GitHub description synchronization is wired to .github/description.txt after successful default-branch native checks if an authorized metadata credential exists. Direct metadata access is still blocked (403).

## FlowPkg preview and artifact interchange

16/50 roadmap outcomes are demonstrated (32%). Windows job 158084945757 and Ubuntu job 158084946283 on 6fac9b5 passed, including byte-for-byte interchange of both Linux reference images, compiler tests and SDK checks. macOS execution remains unverified.

src/bin/flowpkg.rs implements independent offline resolution, version constraints, backtracking and exact snapshot locks. tests/packages.rs exercises conflict and cycle rejection, changed files, replay after adding a newer version and byte-identical recompilation from a clean installation. Linux passed 79 tests in both debug and release, formatting and Clippy. sdk/benchmark-packages.py measured 3.20 ms median lock and 8.29 ms median install over eleven new chains of 25 packages including process startup. sdk packaging, Windows setup, CI, README.md, docs/PACKAGES.md and the matrix include the preview.

Stopping point: single-file local packages only. No automatic imports. Next specify module visibility, imports, namespaces and user-defined types for approval before implementing them. Verify final Windows and macOS package builds, continue verifier stress testing and address remaining v0.1 audit gaps. Broad libraries, native code generation, interactive debugger and self-hosting remain open. GitHub metadata update still requires Administration write permission. No publication.

## Store-free lock replay and clean SDK checks

The previous native SDK run 51184431324 passed on Windows and Ubuntu. macOS was still queued. In this milestone src/bin/flowpkg.rs restores from a trusted Flow.lock and matching Flow.pkg without the package store. It also verifies installed source bytes. Existing --locked still checks the store. tests/packages.rs covers Unicode, changed files, malformed snapshots, cycles and invalid paths. sdk/verify.py exercises an extracted archive in a fresh temporary home, checks hashes, repeats Unix installation and runs all three tools using only SDK binaries on PATH. docs/MODULES-PROPOSAL.md records the held design. No module syntax or imports were added.

Linux release suite: 81 tests passed. ZIP verification and all examples passed. Eleven-run medians on the 25-package chain were 2.92 ms lock, 6.38 ms store-checked install, 4.94 ms portable restore and 2.75 ms verification. No new roadmap point is counted for these additional package checks.

## Native preview 1

src/native/mod.rs lowers a checked integer and Boolean subset to x86-64 instructions. src/native/image.rs resolves references and emits PE32+ and ELF64 binaries. src/lib.rs adds the explicit native command. docs/NATIVE.md defines limits. tests/native.rs compares Linux standalone programs with VM results, including failure isolation, budget exhaustion, branches and signed boundaries. The compiler rejects unsupported programs instead of embedding a fallback interpreter. Linux verified the first standalone subset, including machine lowering and linking. Windows execution is pending CI. This is 19 of 50 broad outcomes. No full native parity is claimed.

Linux release medians from sdk/benchmark-native.py (11 launches including process startup, 100,000 increments) were 14.042 ms source, 20.170 ms bytecode, 0.593 ms native. The Linux image was 1,052 bytes. This small loop is not representative of all software. Explicit register allocation, optimization equivalence, input, functions, decimal operations, lists, general text operations and source maps remain open.

## Native scalar optimization and target evidence

The Windows runner passed the standalone execution suite on c7741e7 (job 158099114534), including launch with empty PATH after source removal. Ubuntu passed job 158099115180. Both compilers also cross-build the other executable format. src/native/optimize.rs adds a three-register expression allocator with spill fallback and checked constant folding. src/lib.rs supports a trailing --no-opt. tests/native.rs compares both variants with interpreted execution, including deep expressions, arithmetic overflow and step limits. Scope is limited to docs/NATIVE.md. Windows testing of the optimization patch is pending.

Local x64 Linux medians from sdk/benchmark-native.py were source 14.386 ms, FlowB 20.522 ms, unoptimized standalone 0.772 ms and optimized 0.612 ms (11 launches, 100,000 increments). The optimized image grew from 1,052 to 1,056 bytes. Four additional scoped checkpoints (register allocation, optimization equivalence on the test corpus, second native ABI and cross-compilation) bring the coverage tally to 23/50, not a claim of complete native support.

## Canonical formatting

src/parser/format.rs uses the compiler's vocabulary and token boundaries. src/bytecode.rs provides a position-independent comparison for the typed instructions before and after formatting. src/lib.rs supplies CLI and stdin entry points. The VS Code server uses the same implementation. Tests cover idempotence, Unicode, comments, aliases, lists, BOM and CRLF, and confirm that source files remain untouched.

Linux debug and release runs each passed 86 Rust tests. Four editor integration tests passed. The real VS Code host returned minimal edits, so the smoke test reconstructs the document before asserting its final contents. Formatting, navigation and terminal execution passed in that host. The roadmap now counts 24/50 checkpoints. Interactive debugging remains open.

## 0.1-dev · Interactive source debugger · 25/50 roadmap checkpoints

Added statement hooks and a private debug channel in src/runtime.rs, src/runtime/debug.rs and src/lib.rs. The VS Code manifest, extension and adapter now connect F5 to the same interpreter. Tests in tests/cli.rs and editors/vscode/test cover input isolation, stepping through calls, inspecting frames and locals, continuing and normal exit. Updated both READMEs, the capability matrix and the pending repository description. No syntax changes. Direct GitHub description updates remain blocked by the integration's HTTP 403.

Linux x64 evidence: fmt and strict Clippy passed, 87 Rust tests passed per profile (debug and release), three separate release benchmarks passed, five editor tests passed with the installed VSIX binaries. Isolated VS Code host passed entry pause, stack inspection and continuation. Linux SDK verification and repeated installation passed. Rebuilt Windows x64 installer and ZIP and both macOS archives by cross-compilation. Local runtime checks do not establish behavior on these other systems.

Release medians on this runner were 16.295 ms to compile 10,001 statements, 13.498 ms for 100,000 increments, 1.797/4.021/14.095 ms for FlowB encode/load/run and 7.010 ms for 100,000 list appends. Process high-water mark at the source benchmark was 16,312 KiB. These measure ordinary execution.

Only source statements stop. Breakpoint updates apply at resume and non-executable lines can be marked without stopping. No asynchronous pause or mutation. Next verify actual breakpoint locations against executable statement positions, test platform builds and extend native parity. Keep module syntax proposal-only. Full self-hosting remains outstanding.

## 0.1-dev · macOS SDK install evidence · 26/50

[Actions run 51230552255](https://github.com/zoeschlucas-design/Flow/actions/runs/51230552255) passed all three SDK jobs at d1c4663. The macOS runner extracted the ZIP, checked hashes, installed twice in a temporary home, verified a single PATH entry and invoked Flow through the shell profile. FLOW_CAPABILITIES.md now counts the macOS installation checkpoint. This evidence covers the runner-built SDK. Retain separate checks for Intel and Apple Silicon downloads. See [run 51231293862](https://github.com/zoeschlucas-design/Flow/actions/runs/51231293862) for the subsequent debugger revision.

## 0.1-dev · Compiler-verified source breakpoints · 26/50

The runtime now reports sorted statement locations from the checked program once per debug launch in src/runtime.rs and src/runtime/debug.rs. The VS Code adapter associates pending requests with IDs and emits DAP changes after loading. Replacing breakpoints while paused uses the same locations. No grammar changes. Use matching compiler and extension versions. A verified breakpoint is executable if reached. Updates during execution still apply at resume. Unreachable branches can have valid locations.

Linux x64 results: formatting and strict Clippy passed. 88 Rust tests passed in each of debug and release. tests/cli.rs checks the exact location map across three examples. All five editor integration tests passed, including duplicate lines with unsupported conditions. The isolated VS Code host test in editors/vscode/test/host.js confirmed balance.flow line 3 stayed unverified and line 5 stopped with the expected stack before a clean exit. Updated the extension README, capability matrix and pending metadata. GitHub description writes remain blocked by HTTP 403.

Three release benchmarks passed. Medians were 14.071 ms for 10,001 statements compiled, 11.709 ms for 100,000 increments, 1.819/4.276/13.830 ms for FlowB encode/load/run and 4.825 ms for 100,000 appends. Process high-water mark was 16,320 KiB at the source measurement. No debugger performance claim.

Previous fa02669 passed Windows and Linux CI. Confirm macOS independently. Next expand standalone native coverage with differential tests, keeping modules proposal-only. This fix improves an existing checkpoint without adding a point.

## 0.1-dev · Native x64 functions and procedures · 26/50

src/native/calls.rs and mod.rs implement direct call fixups, per-invocation locals, parameter copies, early returns, recursive calls and call/depth checks. src/native/optimize.rs documents live register preservation. The calling convention is private. No new Flow syntax. Whole and Boolean parameters and results work in the native subset. Decimal, Text and list signatures remain unsupported. Keep using source or FlowVM for general text, Ask, collections and decimal calculations. Native support expands an existing checkpoint.

tests/native.rs compares optimized and unoptimized standalone binaries against source with the source removed before executable launch and PATH cleared. Coverage includes nested calls across register spills, recursion, isolated parameters, Boolean short-circuiting, overflow, resource limits and tight step budgets. Added examples/factorial.flow and its expected stdout fixture, updated README, docs/NATIVE.md, FLOW_CAPABILITIES.md and the pending repository description. GitHub metadata access remains blocked by the previously observed 403.

Linux x64 release process medians from sdk/benchmark-native.py (11 runs per mode, includes startup) for 10,000 calls were 7.025 ms source, 5.031 ms FlowB, 0.376 ms unoptimized and 0.362 ms optimized native. The 100,000 iteration integer loop measured 13.324, 16.900, 0.633 and 0.535 ms respectively. Measurements cover these two small workloads only. Prior 12dba2d passed Ubuntu and Windows CI with macOS still queued at inspection.

Verification passed for formatting, strict Clippy and 90 Rust tests per profile (debug and release, three separate benchmark tests excluded). All five SDK examples matched source and bytecode fixtures on Linux. Linux SDK install and repeat install passed. Rebuilt the VSIX, Windows installer, Windows x64 and both macOS development ZIPs. Cross-build success does not establish runtime parity on those platforms. Next verify the Windows call ABI through CI and add native text argument handling with bounded allocation. Modules remain proposal-only.

## 0.1-dev · WebAssembly scalar preview · 27/50 (54%)

src/wasm.rs and src/lib.rs add direct WebAssembly binary emission via flow wasm FILE -o OUT.wasm. No additional compiler dependencies or language changes. Fixed linear memory, checked integer arithmetic, branching, short-circuit logic, loops and statement budgets work in the documented subset. The import-free host interface returns a status and exposes committed UTF-8 output. See docs/WASM.md and README.md. Updated FLOW_CAPABILITIES.md, sdk/package.py, sdk/setup.nsi, the offline sdk/wasm-runner.html, tests/wasm.mjs, CI and pending GitHub description. The integration's previous HTTP 403 still blocks direct metadata updates.

Linux x64 verification passed formatting, strict Clippy and 90 Rust tests per profile (debug and release, three separate benchmarks excluded). All five SDK examples matched source and FlowB fixtures. Node's WebAssembly engine passed 33 differential cases against source and bytecode including budget edges, arithmetic overflow, nested control flow, output exhaustion and repeated calls. The warm 100,000-increment loop median was 0.172 ms across 11 timed runs, excluding compilation, instantiation and output decoding. Linear memory was 4,259,840 bytes. This is a different measurement from native process startup benchmarks.

The HTML worker logic returned the expected balance result in isolation. Managed Chromium blocked file navigation with ERR_BLOCKED_BY_ADMINISTRATOR. Verify the file picker and worker in permitted browser environments. Windows and macOS archives are cross-builds awaiting platform testing. Remaining Wasm work includes definitions, general text, input, decimals and collections. Next extend calls using the existing typed function signatures and differential tests. Keep modules proposal-only, signed distribution and self-hosting open. No releases published.

## 0.1-dev · First developer tool written in Flow · 28/50

tools/select-version.flow implements bounded single-package version selection using exact and caret constraints, including the zero-major rules. tests/packages.rs compares both source and FlowB execution with real FlowPkg lock results across seven scenarios plus three invalid inputs. The Rust resolver retains graph search and all filesystem duties. The compiler remains Rust-hosted. The SDK packaging, verification and uninstall scripts include the tool. Updated README, docs/PACKAGES.md, capability matrix and pending metadata. Existing GitHub Administration permission blocker remains.

Linux x64 debug selector test, four release package tests, strict Clippy and isolated SDK verification passed. Median release process time was 6.429 ms including startup and source compilation over 11 trials with caret 1.0.0 and 256 ascending 1.n.0 candidates, verifying selection of 1.255.0. Next protect portable image compatibility against future compiler changes.

## 0.1-dev · FlowB 0.1 compatibility · 29/50

Pinned the existing layouts for 0.1 formats 1 and 2 in docs/FLOWB.md and AGENTS.md. The loader now uses vocabulary/flowb-0.1.txt independently of future vocabulary updates. No header, encoding or source language changes. Added scalar and list vectors captured with the preceding compiler to tests/images. tests/cli.rs executes and rebuilds all four images byte for byte. src/tests.rs checks symbol compatibility, all 256 format tags on each of two samples, corrupt headers and every truncated prefix. Updated README, capability matrix and pending description. The integration lacks direct repository metadata permission.

Linux x64 strict Clippy, 93 tests per debug and release profile and one separate release bytecode benchmark passed. Median encode 1.445 ms, verify/load 8.078 ms, execution 15.177 ms. Timings vary across builds. Verify the additional vectors on other CI hosts. This checkpoint covers the documented 0.1 image compatibility boundary only. Keep source modules on hold.

## 0.1-dev · Reusable core and domain libraries · 31/50

Two demonstrated outcomes. FlowCore is reused by the gauge application and by FlowMath. Domain integration is demonstrated by the statistics and falling-object programs, including FlowPhysics. See stdlib/README.md for commands and numeric assumptions. The three libraries and demos are written entirely in existing Flow syntax. src/compose.rs and src/lib.rs provide explicit offline source composition with syntax checking per input, definitions-only libraries, aggregate type checking, the 8 MiB limit and exclusive output creation. All names share one scope. The module proposal remains on hold. No runtime host access was added. Semantic diagnostics refer to the combined output. Collection applications still require --collections.

Linux x64 verification passed fmt, strict Clippy, 95 Rust tests per debug and release profile including tests/libraries.rs, 33 Wasm parity cases, five editor integration tests, all five example fixtures and the extracted SDK test for all three library applications. Updated sdk/package.py, sdk/verify.py, sdk/setup.nsi, README, capability matrix and pending metadata. Direct GitHub description changes remain blocked by HTTP 403.

Release benchmark medians were 5.966 ms for 11 statistics composition processes including startup and file creation with outputs checked separately, 17.228 ms to compile 10,001 statements, 13.169 ms for 100,000 increments, 1.361/5.561/10.628 ms for FlowB encode/load/run and 5.502 ms for 100,000 list appends. High-water mark at the source benchmark was 16,320 KiB. Windows and macOS builds need platform verification. Next work includes isolated clean-host SDK checks, explicit capability design and WebAssembly calls. Self-hosting still requires a Flow frontend, checker, compiler and reproducible bootstrap.

## 0.1-dev · Generic algorithms and parallel execution · 33/50

Two new advanced outcomes. src/parser/specialize.rs, src/parser.rs and src/lib.rs provide explicit build-time parameter binding for .flowtemplate inputs. Actual type spans come from the parser. After type checking a concrete instantiation, the compiler rechecks emitted source and compares normalized typed instructions. stdlib/FlowSequence.flowtemplate and demos/reverse.flow demonstrate reusable list reversal and scalar selection. Binding supports five scalar types, including list element positions. No implicit inference, runtime polymorphism, ordinary grammar changes or module system.

src/parallel.rs, runtime.rs and value.rs share checked instructions across scoped workers with atomic references. Each input line gets a fresh VM, private output and budget. Channels bound pending results. The earliest failing record in input order suppresses its output and later records and signals cancellation. See stdlib/README.md and demos/squares.flow for limits. This is local batch processing. Async scheduling and shared-memory language features remain separate. No new FlowB tags or host permissions.

Linux x64 verification passed formatting, strict Clippy, 100 tests per debug and release profile including tests/advanced.rs, three release benchmarks, five VS Code integration tests and 33 Wasm comparisons. The extracted SDK verified template specialization, composition and parallel bytecode execution plus previous library, package and example checks. Updated sdk/verify.py, sdk/setup.nsi, the CI workflow, README, editor setup guidance, capability matrix and pending description. Windows and macOS cross-builds succeeded. Confirm execution on native hosts. Prior bdf7f92 passed Windows and Ubuntu SDK jobs. Direct GitHub metadata updates remain blocked by HTTP 403.

sdk/benchmark-advanced.py measured seven Linux process runs per configuration with checked output. Median specialization was 2.756 ms. Processing 32 records of 10,000 additions took 81.466 ms with one worker and 77.588 ms with four including process startup. Ordinary release medians were 15.813 ms for 10,001 statements compiled, 14.243 ms for 100,000 increments, 1.533/6.130/14.566 ms for FlowB encode/load/run and 7.088 ms for 100,000 list appends. Process high-water mark was 16,324 KiB at the source measurement. Next verify native SDK installation on clean hosts and extend scheduling with explicit task lifetimes. Keep module syntax on hold.

## 0.1-dev · Asynchronous scheduling · 34/50

src/tasks.rs and src/lib.rs add the host-level tasks command for the compiler and FlowVM. Each task declares its predecessors explicitly. All programs validate before scheduling. Completion notifications release waiting tasks, with at most eight workers. Independent VMs communicate via bounded ordered output buffers. Failure cancels later work cooperatively and preserves deterministic error ordering. No source-level async syntax, shared memory, new FlowB operations or module support. See README and stdlib/README.md. Added stdlib/tasks invoice demo, tests/advanced.rs coverage, SDK verification and uninstall entries and sdk/benchmark-advanced.py workload. Updated capability matrix and pending description. The GitHub Administration permission blocker remains.

Linux x64 passed strict Clippy, formatting, 104 tests per debug and release build, three release benchmarks and extracted SDK checks including the invoice in flow and flowvm. Seven release invoice processes with two workers had a median of 4.648 ms including startup. Previous generic and parallel revision 938e2a4 passed Windows and Ubuntu CI. Current platform jobs require separate verification. Next implement capability-controlled host streams while preserving standard source permissions.

## 0.1-dev · Capability-controlled FlowIO · 35/50

src/tasks/flow_io.rs and src/tasks.rs implement two host actions. FlowIO.read and FlowIO.create require matching per-invocation grants. The plan chooses neither data paths nor permission levels. Each UTF-8 stream is limited to 4 MiB. One new output file is permitted, created exclusively after all tasks and output limits succeed. The standard language retains stream-only permissions. This host preview assumes a trusted directory tree. Concurrent filesystem replacement is outside its protection and a disk failure during writing can leave a partial new file.

Added the report plan, sample amounts and report program in stdlib/tasks. Updated both READMEs, advanced integration tests, benchmark, SDK verification, NSIS cleanup, capability matrix and pending repository description. Linux x64 passed strict Clippy, formatting, 106 tests per debug and release profile, 33 Wasm parity cases, five editor tests and extracted SDK checks including successful report creation, refusal of missing grants and overwrite rejection. Seven checked release report runs took a median of 4.782 ms including process startup and file creation. The invoice plan took 4.237 ms. Core benchmark medians were 18.759 ms compilation of 10,001 statements and 15.300 ms for 100,000 increments, with a process high-water mark of 16,336 KiB. FlowB encode/load/run measured 1.498/8.143/14.758 ms and 100,000 list appends took 7.725 ms.

Verify Windows and macOS host behavior independently. The GitHub integration previously returned HTTP 403 for description writes. No releases published. Next prioritize cross-host SDK installation and interoperability, preserving the module hold and FlowB 0.1 layouts.

## v0.1.0 release · CLI help, REPL, diagnostic audit and stress tests

The compiler version is 0.1.0 in Cargo.toml and Cargo.lock, and the SDK archive is named Flow-0.1.0-<target>.zip. `flow --help`, `-h` and `help` print every command (`run`, `check`, `repl`, `format`, `debug`, `build`, `disassemble`, `native`, `wasm`, `compose`, `specialize`, `parallel`, `tasks`) and the `--budget`, `--collections`, `--version`, `-V` and help flags, then exit zero. `-V` prints the version. FlowVM accepts the same help and version flags. Running `flow` with no arguments prints the help on stderr and exits 1. Previously these words were opened as file names.

src/repl.rs adds `flow repl`. Each entry is appended to the session source and checked by the ordinary lexer, parser and checker, so results match file execution. Only the new top-level statements run, using the saved frame in src/runtime.rs. Definitions and variables persist. A failed entry is discarded and its frame restored. An entry whose missing closing marker is at the end of input continues on the next line. `:help`, `:vars`, `:state`, `:clear`, `:quit` and `:exit` are supported, and end of input leaves with status zero. `--collections` and `--budget` apply; the step, text, list and output allowances accumulate across the session. Prompts go to stderr only for terminal input.

tests/release.rs adds four release-gate tests: help and version flags; REPL state, definitions, multi-line blocks, Ask, errors, Halt, clear, collections and the shared budget; exact diagnostic codes and line/column locations for F1001–F1004, F2001–F2004, F3001, F3002, F3004–F3007 and F4001; and stress cases covering a 60,000-statement program, more than 250,000 tokens, source over 8 MiB, 200 nested blocks, 500 nested parentheses, overlong lines, endless loops, recursion past 64 calls, text doubling, list growth, output over 4 MiB and a 2,000-entry REPL session. Each stress case ends in success or a bounded F3008/limit diagnostic without a panic.

Licensing: README.md records that distribution licensing remains with Lucas, so no LICENSE file was added.

CI: the cancelled macOS jobs on recent runs never started. GitHub reported "The job was not acquired by Runner of type hosted even after multiple attempts" with a macOS arm64 capacity notice, so no workflow timeout or cache change would fix it. The workflow is unchanged.

Linux x64, Rust 1.100.1: formatting, strict Clippy, debug and release tests, 33 Wasm parity cases, five editor tests, SDK verification and all five examples passed. See the release commit for counts. Modules remain held for Lucas's review of docs/MODULES-PROPOSAL.md.

## Phase 2A · MIT license and opt-in local modules (`--modules`)

Added the MIT `LICENSE` (`Copyright (c) 2026 Lucas John Zoesch`) at the repository root and updated `Cargo.toml` (`license="MIT"`) and `README.md`.

Implemented Flow's approved opt-in local module profile (`--modules`, `vocabulary/modules.tsv`, `src/modules.rs`) while keeping the default v0.1 grammar and FlowB 0.1 binary format completely unchanged:
- Lexer (`src/lexer.rs`) and parser (`src/parser.rs`) support `Use "<pkg>" as <alias>`, `Export <name>`, and possessive qualified calls (`result of <alias>'s <fn> [with (...)]`, `Run <alias>'s <proc> [with ...]`) only when `--modules` is active.
- `src/modules.rs` validates `Flow.pkg`, `Flow.lock` (`FlowLock 1`), and `flow-vendor/<pkg>/main.flow` byte-for-byte, rejects circular imports (`F2005`), forbids top-level imperative statements in imported libraries (`F2004`), enforces private vs. exported visibility (`F2003`), and lowers linked modules into collision-free FlowB 0.1 symbols so `flow check`, `flow run`, `flow build`/`flowvm`, `flow format`, and `--collections --modules` all work end-to-end.
- `src/diagnostic.rs` extends `Pos` with a source-file index and `SourceTable` so both compile-time and runtime diagnostics report exact imported library `file:line:col` locations and excerpts.
- Added `tests/modules.rs` (9 integration tests covering valid transitive imports, `--collections --modules`, bytecode parity on `flowvm`, private/unknown symbol rejection, circular imports, missing/tampered `Flow.lock` and `flow-vendor`, library top-level action rejection, multi-file compile/runtime diagnostics, `flow format --modules`, and default grammar preservation).

## v1.0.0 release · Full language, targets, self-hosting, and reproducible SDK

Flow 1.0.0 unifies all roadmap phases on `main` under the MIT license (`LICENSE`), reaching **49 of 50 capability checkpoints (98%)** — with only public OS code-signing certificates remaining for signed public distribution:
- **Modules (`--modules`):** `Use "<pkg>" as <alias>`, `Export <name>`, possessive qualified calls, offline `Flow.lock`/`flow-vendor` verification, cycle and visibility checks, and multi-file `file:line:col` diagnostics.
- **Custom types & structured errors (`FLOWB` v3):** Records (`Define record`), choices/enums (`Define choice`, exhaustive `Match`), ordered maps, nested lists, and structured `Try`/`Catch`/`Fail` error handling with full `flowvm` bytecode parity.
- **Embedded, freestanding, FFI & low-level memory:** `flow native --target embedded` (zero-heap, bounded-stack, static footprint), `flow native --target freestanding` (bare-metal x86-64 static ELF64 with `_start` and UART output), capability-gated C-ABI FFI (`flow ffi --allow-ffi`), and `--profile low-level` fixed byte regions.
- **Self-hosting (`compiler/`):** Flow-written frontend (`frontend.flow`), static checker (`checker.flow`), FlowB emitter (`compiler.flow`), and driver (`driver.flow` / `flowc.flow`), achieving a byte-for-byte Stage 0 → 1 → 2 → 3 bootstrap fixed point (`stage1.flowb == stage2.flowb == stage3.flowb`) and full corpus/diagnostic parity with the Rust compiler (`tests/selfhost.rs`, `docs/SELF_HOSTING.md`).
- **Reproducible SDK:** Deterministic `Flow-1.0.0-<target>.zip` packaging, `SHA256SUMS` + `sdk/sign.py` signing pipeline, and stripped-`PATH` clean-machine install/uninstall verification (`sdk/clean_install_test.py`).

## Independence Stage 1 milestone

Preserved the Rust 1.0.0 bootstrap reference as local annotated tag `bootstrap-rust-v1.0.0` (`b1ac7e7`) and verified the first four layers of toolchain independence in `tests/independence.rs`:

- **Layer 2 (`compiler/native_x64.flow` / `compiler/flowc_native.flow`):** Flow-written native x86-64 code generator and position-independent Linux ELF64 linker emitting standalone executables (zero `flowvm`, zero libc) with stdout/exit parity against Rust `flow run` and `flow native linux-x64` and byte-for-byte reproducibility.
- **Layer 3 (`tools/flowpkg.flow`):** Flow-written `Flow.pkg` constraint parser, backtracking solver (`=` and `^` including zero-major rules, cycle and conflict rejection), canonical `FlowLock 1` emitter, and lockfile verifier differentially tested against Rust `flowpkg`.
- **Layer 4 (`sdk/install.sh` + `sdk/verify.sh`):** Pure POSIX-shell SDK installation and self-verification (SHA256SUMS, examples on `flow` & `flowvm`, and self-hosted `compiler/flowc.flow` compiling `factorial.flow`) verified inside a stripped-`PATH` environment excluding `rustc`, `cargo`, `python3`, `python`, and `node`.
- **Honest scope:** Rebuilding host VM/runtime binaries from source and packaging release ZIP archives remain on the preserved Rust bootstrap and `sdk/package.py` until Independence Stage 2. See `docs/INDEPENDENCE.md`.
