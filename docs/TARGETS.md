# Flow Additional Targets: Embedded and Freestanding

Flow's native x86-64 backend supports two bare-metal compilation profiles in addition to `linux-x64` and `windows-x64`:

## Embedded Target (`--target embedded`)

```sh
flow native embedded PROGRAM.flow -o PROGRAM.elf [--stack-limit 4096] [--static-limit 65536]
flow native --target embedded PROGRAM.flow -o PROGRAM.elf
```

The embedded target enforces a strict **static-storage profile** at compile time:

1. **Zero dynamic heap allocation (`F5002`):** Lists (`--collections`), list indexing/length/append, dynamic text storage, string concatenation, and interactive runtime input (`Ask`) are rejected at compile time.
2. **Bounded static stack (`F5003`):** The compiler analyzes the full static call graph, rejects unbounded recursion/cycles, computes worst-case stack consumption across all frames, and enforces `--stack-limit` (default: 4096 bytes).
3. **Static memory budget (`F5004`):** Total static footprint (emitted image + worst-case stack) must fit within `--static-limit` (default: 65536 bytes).
4. **Deterministic static ELF64 image:** Emits a reproducible static ELF64 image with `_start` and `flow_embedded_entry` symbols, zero dynamic library dependencies, zero OS syscalls, and a `.flow.embedded` metadata section (`FLEM` magic, zero-heap flag, stack/static budgets, code size, step budget).

## Freestanding Target (`--target freestanding`)

```sh
flow native freestanding PROGRAM.flow -o PROGRAM.elf
flow native --target freestanding PROGRAM.flow -o PROGRAM.elf
```

The freestanding target emits a bare-metal x86-64 ELF64 executable (`ET_EXEC`, load address `0x400000`) with:

- Explicit global `_start` entry point (`e_entry == _start`).
- Single `PT_LOAD` read/execute segment, zero `PT_INTERP`, zero `PT_DYNAMIC`, and zero libc/shared-library dependencies.
- Zero OS `syscall` instructions: output uses the explicit COM1/COM2 UART port boundary (`0x3f8` / `0x2f8` via `out dx, al`), and program exit/trap halts cleanly with `cli; hlt; jmp`.
