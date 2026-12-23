# Flow Advanced Execution: Foreign Interfaces & Low-Level Memory

## Capability-Gated C-ABI Foreign Function Interface (`flow ffi`)

```sh
flow ffi PROGRAM.flowffi --allow-ffi math=/path/to/libmath.so
```

- **Denied by default (`F6001`):** Every foreign library alias must be explicitly granted by the host with `--allow-ffi ALIAS=PATH`. Calls without a matching grant fail before loading any library.
- **Strict C-ABI validation (`F6002`):** External functions are declared with `Extern "symbol" from "alias" (params...) -> ret` using `whole` (`i64`), `boolean` (`u8`), and `buffer` (`(*mut u8, usize)`, capped at 1 MiB). Arity and type mismatches are rejected before crossing the ABI boundary.
- **Clean symbol/load diagnostics (`F6003`):** Missing libraries or missing C symbols return structured errors.

## Explicit Low-Level Memory Profile (`--profile low-level`)

```sh
flow --profile low-level PROGRAM.flowmem [--memory-budget 65536]
```

- **Fixed-size regions & zero implicit heap growth (`F6101`):** Regions are declared upfront with `Region "name" size N align A` within an explicit fixed byte budget (default 64 KiB). Resizing or exceeding the budget is rejected.
- **Strict alignment checking (`F6102`):** Typed reads and writes (`u8`, `u16`, `u32`, `u64`, `i64`) require naturally aligned byte offsets.
- **Strict bounds checking (`F6103`):** Every read, write, zero, and copy checks overflow-safe bounds against the fixed region size.
- **Explicit separation from host device authority (`F6104`):** Direct device/MMIO mapping requests are rejected inside the memory profile; hardware access requires a separate host capability boundary.
- **Deterministic execution:** Regions are zero-initialized and produce identical byte layouts and FNV-1a checksums across runs.
