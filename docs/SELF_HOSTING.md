# Flow Self-Hosting Compiler & Reproducible Bootstrap

Flow's compiler is written in Flow itself and reproduces its own FlowB bytecode image byte for byte across stages 0, 1, 2, and 3.

## Compiler Architecture

The self-hosted compiler is structured as four modular Flow source files under `compiler/`, composed with `flow compose` into a single runnable program `compiler/flowc.flow`:

| File | Role |
|---|---|
| `compiler/frontend.flow` | Lexer and recursive-descent parser written in Flow. Tokenizes Flow 0.1 + collections source with exact 1-based line and UTF-8 scalar column coordinates, normalizes FSV synonyms and written English numbers, lowers into a canonical preorder IR stream, and reports `F1001`–`F1004` diagnostics. |
| `compiler/checker.flow` | Static semantic and type checker written in Flow. Validates definition signatures, variable types (`whole number`, `decimal`, `text`, `boolean`, `nothing`, `list of <scalar>`), widening, definite assignment across `If`/`Otherwise if`/`Otherwise` branches, return paths, and loop controls, reporting `F2001`–`F2004` diagnostics. |
| `compiler/compiler.flow` | Single-pass linear FlowB bytecode emitter written in Flow. Lowers checked preorder IR directly into FlowB 0.1 / 0.2 hex bytes (including exact little-endian `u32` counts, signed two's-complement `i64` scalars, and UTF-8 strings). |
| `compiler/driver.flow` | Entry-point driver supporting `frontend` (canonical IR), `check` (static validation), and `compile` (FlowB hex output) modes over stdin/stdout. |
| `compiler/flowc.flow` | Composed self-hosted compiler generated via `flow compose compiler/driver.flow compiler/frontend.flow compiler/checker.flow compiler/compiler.flow -o compiler/flowc.flow --collections`. |

## Text Byte Inspection (`--collections`)

To allow pure Flow code to lex, parse, and emit UTF-8 strings without host FFI or external dependencies, the opt-in `--collections` profile (FlowB Format 2) supports two minimal operations on `text`:

- `length of <text>` — returns the UTF-8 byte length as `whole number` (Format 2 opcode `11`, `LENGTH`).
- `byte <index> of <text>` — returns the 1-based UTF-8 byte value (`0..=255`) as `whole number` (Format 2 opcode `12`, `BYTE`), reporting `F3009` on out-of-bounds access.

Flow 0.1 Format 1 (`FLOWB\x01\x00\x01`) and the frozen `vocabulary/flowb-0.1.txt` symbol table remain completely unchanged.

## Reproducible Stage 0 → 1 → 2 → 3 Bootstrap

Automated verification lives in `tests/selfhost.rs`:

1. **Stage 0 (Rust Bootstrap):** `flow build compiler/flowc.flow --collections -o stage1.flowb` compiles the Flow compiler using the Rust bootstrap compiler.
2. **Stage 1 (Self-Compilation):** `flowvm stage1.flowb --budget 500000000` compiles the Flow test corpus (13 programs including `examples/*.flow`, `profiles/collections/names.flow`, `tools/select-version.flow`, `tests/images/*.flow`, and `stdlib/*.flow`) and compiles `compiler/flowc.flow` into `stage2.flowb`.
3. **Stage 2 (Second Self-Compilation):** `flowvm stage2.flowb --budget 500000000` compiles `compiler/flowc.flow` into `stage3.flowb`.
4. **Stage 3 (Fixed-Point & Differential Parity):**
   - Asserts `stage2.flowb == stage3.flowb` **byte for byte** (fixed point).
   - Asserts `stage1.flowb == stage2.flowb` **byte for byte** (exact bit-for-bit parity with the Rust bootstrap compiler).
   - Verifies `flowvm check` acceptance, execution stdout parity, and `F1001`–`F1004` / `F2001`–`F2004` diagnostic code and `line:col` parity against Rust.

## Rebuilding `compiler/flowc.flow`

```bash
rm -f compiler/flowc.flow
flow compose compiler/driver.flow compiler/frontend.flow compiler/checker.flow compiler/compiler.flow -o compiler/flowc.flow --collections
cargo test --locked --release --test selfhost
```
