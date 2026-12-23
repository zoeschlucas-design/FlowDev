# Flow WebAssembly preview

From the SDK directory run `bin/flow wasm examples/balance.flow -o balance.wasm` (Windows uses `bin\flow.exe`). From a source checkout use the compiler in target/release. Open wasm-runner.html in a modern browser, choose the generated file and click **Run program**. The expected output is `Your balance is 110`. The runner uses a local Web Worker with a 10 second timeout. Use trusted modules only. The file picker does not establish provenance.

The compiler emits WebAssembly directly from checked Flow instructions. No network, Node, WASI, host functions or external linker are required. A host with bulk memory support calls the exported `run()` and reads the first `length.value` bytes of exported `memory.buffer` as UTF-8. Each invocation resets its output and budget. Hosts should leave module memory and globals untouched. On failure the buffer includes only complete lines emitted before the error. Return codes are 0 for success, 3001 for overflow, 3005 for negative counts and 3008 for exhausted steps or output. Set a compile-time budget with `--budget N`.

Supported operations include Whole and Boolean locals, checked addition, subtraction and multiplication, comparisons, short-circuit logic, branches, repeat, while, break, continue and halt. Say accepts literal values, supported scalar expressions and a literal prefix followed by a Whole expression. Definitions, input, lists, general text and decimal calculations remain outside this subset. Unsupported programs report F5002 before file creation. Existing files are never replaced.

The module reserves 4 MiB for output, 32 scratch bytes and a literal pool rounded up to 64 KiB pages. Memory cannot grow. The emitter limits additional locals to 40,000 and statement code plus data to 32 MiB. This development ABI can change.

For verification run `cargo build --release --locked` and `node tests/wasm.mjs`. The test uses the built-in WebAssembly engine and compares source and module output and error codes. Its warm median excludes compilation and instantiation.
