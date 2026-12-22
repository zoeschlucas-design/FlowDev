# Native x86-64 preview

Generate an independent executable from a checked Flow file. Select the target explicitly. Build creates a new file and refuses to overwrite existing files.

```sh
flow native windows-x64 examples/balance.flow -o balance.exe
flow native linux-x64 examples/balance.flow -o balance
```

Both commands work from any host running the SDK. Execute the resulting program on its target. The compiler emits machine code, resolves local references and writes an executable directly. No external assembler, linker, Rust installation, Flow installation or VM is needed at execution time. This is a development subset.

## Supported input

Whole-number and Boolean variables, checked addition, subtraction and multiplication, signed comparisons, short-circuit logic, if/else, repeat, while, break, continue and halt. Say supports literal values, Whole and Boolean expressions and a literal text prefix of up to 256 UTF-8 bytes followed by a Whole expression. Use the interpreter for definitions, calls, Ask, lists, Decimal calculations, general text expressions and other unsupported constructs. Unsupported native source is rejected before file creation with F5001. No silent fallback occurs.

## Execution model

The frontend and checker are shared with FlowVM. The backend visits typed nodes and emits x86-64 instructions. RAX holds results, RCX holds right operands and nested expressions spill on the stack. R12 counts remaining steps and R13 counts remaining output bytes. Variables and repeat counters use frame slots. Branch patches are resolved after code generation. Windows uses a PE32+ console image with separate code and import sections. Linux uses a position-independent ELF64 with a non-executable stack.

Pass --budget when compiling to set the generated program's step budget. Defaults match the VM. Frame slots are limited to 192, generated code to 32 MiB. Native runtime errors report Flow codes and a description without a source excerpt. Output failures, including short writes, terminate execution. Only the documented subset is supported. Debug symbols, signatures, full source maps, unwind metadata and general-purpose optimization are outside this preview.

## Verification

Run `cargo test --release --test native` to cross-build both formats and execute host-compatible binaries on x64 Linux or Windows. The suite removes the source before launch and clears PATH. It compares output, exit status and diagnostic codes with the interpreter, including short-circuit and overflow cases. Run `python sdk/benchmark-native.py` after the release build for a process-level comparison including startup and loading. This single integer loop is not a general performance guarantee.
