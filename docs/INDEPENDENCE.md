# Flow Toolchain Independence Roadmap & Verification

Flow's long-term objective is **complete independence from Rust, Cargo, Python, Node.js, and any other external programming language toolchain**.

Every replacement is verified through differential regression tests and byte-for-byte reproducible builds before its predecessor is retired. The original Rust 1.0.0 bootstrap compiler, runtime, and packaging scripts remain preserved for historical recovery and reproducibility.

## Preserved Rust Bootstrap Reference

- **Recovery tag:** `bootstrap-rust-v1.0.0` (annotated tag at `b1ac7e7`)
- **Recovery command:** `git checkout bootstrap-rust-v1.0.0 && cargo build --release --locked`
- **Zero third-party Rust crates:** `Cargo.toml` remains dependency-free for deterministic offline bootstrap recovery.

## Layer-by-Layer Migration Matrix

| Layer | Component | Flow Replacement | Predecessor | Verified Status |
|---|---|---|---|---|
| **Layer 1** | Frontend, static checker & FlowB compiler | `compiler/flowc.flow` (`frontend.flow`, `checker.flow`, `compiler.flow`, `driver.flow`) | Rust `flow build` | **Verified self-hosted** — Stage 0 → 1 → 2 → 3 fixed point (`stage1 == stage2 == stage3`, byte-for-byte identical) |
| **Layer 2** | Native x86-64 code generator & ELF64 linker | `compiler/native_x64.flow` & `compiler/flowc_native.flow` | Rust `flow native linux-x64` | **Verified in Stage 1** — emits standalone position-independent Linux x86-64 ELF64 executables directly from Flow with zero `flowvm`, zero libc, and byte-for-byte reproducibility |
| **Layer 3** | Package manifest & lockfile solver/verifier | `tools/flowpkg.flow` | Rust `flowpkg` | **Verified in Stage 1** — differential parity with Rust `flowpkg` across `Flow.pkg` constraint parsing (`=` and `^` including zero-major rules), backtracking resolution, cycle/conflict rejection, canonical `FlowLock 1` emission, and lockfile verification |
| **Layer 4** | Distributed SDK installation & self-verification | `sdk/install.sh` + `sdk/verify.sh` + bundled `compiler/` & `tools/` | `sdk/verify.py` | **Verified in Stage 1** — installs and self-verifies (SHA256SUMS, all examples on `flow` & `flowvm`, and self-hosted `compiler/flowc.flow` compiling `factorial.flow`) in a stripped-`PATH` environment with **zero Rust, Cargo, Python, or Node.js** |
| **Layer 5** | Host runtime/VM binaries & SDK archive builder | Standalone Flow-compiled native `flowc`, `flowvm`, `flowpkg`, and Flow-native SDK packager | Rust bootstrap binaries + `sdk/package.py` | **Planned for Stage 2** — required to rebuild the distributed SDK from source with zero Rust/Cargo/Python/Node |

## What Is Toolchain-Free Today (Verified)

On a target Linux machine with the distributed Flow SDK installed:
- **Zero Rust, Cargo, Python, or Node.js required** to install (`sh install.sh`), self-verify (`sh verify.sh`), run Flow source or `.flowb` bytecode, run the self-hosted compiler (`compiler/flowc.flow`), emit standalone Linux x86-64 ELF64 executables from Flow (`compiler/flowc_native.flow`), or solve/verify `Flow.pkg`/`Flow.lock` dependency graphs in Flow (`tools/flowpkg.flow`).

## What Still Uses the Preserved Bootstrap (Until Stage 2)

- **Rebuilding the host `flow`, `flowvm`, and `flowpkg` binaries from source** still uses the preserved Rust bootstrap (`cargo build --release --locked`).
- **Building release SDK ZIP archives** still uses `sdk/package.py` (Python 3 standard library only) on build machines.
- Neither predecessor will be removed until its standalone Flow-native replacement passes full regression tests and reproducible build verification in Stage 2.
