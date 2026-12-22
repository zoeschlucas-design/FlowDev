# Flow 0.1.0-dev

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
