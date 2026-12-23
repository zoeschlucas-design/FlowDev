# Native x86-64 preview

Generate an independent executable from a checked Flow file. Select the target explicitly. Build creates a new file and refuses to overwrite existing files.

```sh
flow native windows-x64 examples/balance.flow -o balance.exe
flow native linux-x64 examples/balance.flow -o balance
```

Both commands work from any host running the SDK. Execute the resulting program on its target. The compiler emits machine code, resolves local references and writes an executable directly. No external assembler, linker, Rust installation, Flow installation or VM is needed at execution time. This is a development subset.

## Supported input

Whole-number and Boolean variables, checked addition, subtraction and multiplication, signed comparisons, short-circuit logic, if/else, repeat, while, break, continue and halt. Say supports literal values, Whole and Boolean expressions and a literal text prefix of up to 256 UTF-8 bytes followed by a Whole expression. Functions and procedures accept Whole and Boolean arguments by value. Functions may return either type. Forward references, recursion and early returns are supported. Use the interpreter for Ask, lists, Decimal calculations, general text expressions and other unsupported constructs. Unsupported native source is rejected before file creation with F5001. No silent fallback occurs.

Try `flow native linux-x64 examples/factorial.flow -o factorial` on Linux or `flow native windows-x64 examples/factorial.flow -o factorial.exe` on Windows. Running the resulting executable prints `120`.

## Execution model

The frontend and checker are shared with FlowVM. The backend visits typed nodes and emits x86-64 instructions. RAX holds results, RCX holds right operands and nested expressions spill on the stack. R12 counts remaining steps and R13 counts remaining output bytes. Variables and repeat counters use frame slots. Each definition has a separate frame per invocation. Arguments are evaluated left to right and pushed in that order. Calls save live expression registers and restore them after consuming the arguments. R14D counts active calls (maximum 64). R15D carries the caller's evaluation depth so recursive calls respect the interpreter's 256-level limit. This calling convention is internal to Flow. Branch patches are resolved after code generation. Windows uses a PE32+ console image with separate code and import sections. Linux uses a position-independent ELF64 with a non-executable stack.

Pass --budget when compiling to set the generated program's step budget. Defaults match the VM. Frame slots are limited to 192, generated code to 32 MiB. Native runtime errors report Flow codes and a description without a source excerpt. Output failures, including short writes, terminate execution. Only the documented subset is supported. Debug symbols, signatures, full source maps, unwind metadata and general-purpose optimization are outside this preview.

## Verification

Run `cargo test --release --test native` to cross-build both formats and execute host-compatible binaries on x64 Linux or Windows. The suite removes the source before launch and clears PATH. It compares output, exit status and diagnostic codes with the interpreter, including short-circuit and overflow cases. Run `python sdk/benchmark-native.py` after the release build for a process-level comparison including startup and loading. The workloads exercise an integer loop and 10,000 function calls. They measure process startup as well as execution.

## Scalar optimization

By default, the expression allocator keeps up to three live left operands in volatile registers R9, R10 and R11. Further operands spill to stack slots in evaluation order. The allocator never retains a temporary across a host call. Variables and repeat counters still live in the frame.

At program level the constant folder evaluates only literal Whole addition, subtraction and multiplication with checked arithmetic. If any intermediate overflows, the code retains its runtime check. Folded expressions debit the same number of steps as the original subtree, including its literals. Inside definitions the compiler keeps individual operations to preserve depth checks. Use `flow native linux-x64 program.flow -o baseline --no-opt` to disable both passes. Differential tests run both variants against the same interpreter. These are first optimizations for this subset. They give no guarantee of a smaller binary or faster application.
