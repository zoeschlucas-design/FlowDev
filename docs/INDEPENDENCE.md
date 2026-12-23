# Flow Toolchain Independence Roadmap & Verification

Flow's objective is **complete independence from Rust, Cargo, Python, Node.js, and any other external programming language toolchain**.

Every replacement is verified through differential regression tests and byte-for-byte reproducible builds before its predecessor is retired. The original Rust 1.0.0 bootstrap compiler, runtime, and packaging scripts remain preserved for historical recovery and reproducibility.

## Preserved Rust Bootstrap Reference

- **Recovery tag:** `bootstrap-rust-v1.0.0` (annotated tag at `b1ac7e7`)
- **Recovery command:** `git checkout bootstrap-rust-v1.0.0 && cargo build --release --locked`
- **Zero third-party Rust crates:** `Cargo.toml` remains dependency-free for deterministic offline bootstrap recovery.

## Layer-by-Layer Migration Matrix

| Layer | Component | Flow Replacement | Predecessor | Verified Status |
|---|---|---|---|---|
| **Layer 1** | Frontend, static checker & FlowB compiler | `compiler/flowc.flow` (`frontend.flow`, `checker.flow`, `compiler.flow`, `driver.flow`) | Rust `flow build` | **Verified self-hosted** — Stage 0 → 1 → 2 → 3 fixed point (`stage1 == stage2 == stage3`, byte-for-byte identical) |
| **Layer 2** | Native x86-64 code generator, ELF64 linker & Linux syscalls | `compiler/native_x64.flow` & `compiler/flowc_native.flow` | Rust `flow native linux-x64` | **Verified in Stages 1 & 2A** — emits standalone, byte-for-byte reproducible static PIE Linux x86-64 ELF64 binaries with direct Linux syscalls (`openat`, `read`, `write`, `close`, `exit`), `argc`/`argv`, `.bss`, and zero libc/Rust runtime (`tools/flow_check_native.flow` verified in empty `PATH`) |
| **Layer 3** | Package manifest & lockfile solver/verifier | `tools/flowpkg.flow` | Rust `flowpkg` | **Verified in Stage 1** — byte-for-byte `FlowLock 1` parity with Rust `flowpkg` across `=` and `^` (including zero-major rules), cycle/conflict rejection, and lockfile verification |
| **Layer 4** | Bytecode verifier & virtual machine | `runtime/flowvm.flow` | Rust `flowvm` | **Verified in Stage 2A** — pure-Flow FlowB v1/v2 decoder, structural verifier, and deterministic stack VM with byte-identical stdout vs. Rust `flowvm`; self-compiles via `compiler/flowc.flow` into a byte-identical `flowvm.flowb` |
| **Layer 5** | Reproducible SDK packaging, installation & clean-machine verification | `tools/flowsdk.flow` + `sdk/build-sdk.sh` + `sdk/clean-install-test.sh` + `sdk/install.sh` + `sdk/verify.sh` | `sdk/package.py` + `sdk/clean_install_test.py` + `sdk/verify.py` | **Verified in Stage 2B** — pure-Flow SHA-256/CRC-32, canonical `SHA256SUMS`, `SOURCE_DATE_EPOCH`-normalized PKZIP generation, reproducible SDK ZIP builds, and clean-machine install/verify/uninstall all pass in a stripped `PATH` with **zero Rust, Cargo, Python, Node.js, or `zip` CLI** |

## What Is Verified Toolchain-Free Today

With **zero Rust, Cargo, Python, Node.js, or `zip` CLI** on `PATH`:
- **Install & self-verify the distributed SDK:** `sh sdk/install.sh`, `sh sdk/verify.sh`, and `sh sdk/clean-install-test.sh`.
- **Package & verify reproducible SDK ZIP archives:** `sh sdk/build-sdk.sh --verify` (backed by `tools/flowsdk.flow`).
- **Compile, verify, and execute Flow programs:** self-hosted bytecode compilation (`compiler/flowc.flow`), pure-Flow FlowB verification & execution (`runtime/flowvm.flow`), Flow-written dependency resolution (`tools/flowpkg.flow`), and standalone syscall-capable Linux x86-64 ELF64 native binaries (`compiler/flowc_native.flow`, `tools/flow_check_native.flow`).

## What Still Uses the Preserved Bootstrap

- **Rebuilding the host `flow`, `flowvm`, and `flowpkg` host binaries themselves from source** (compiling the full `--collections` VM/compiler directly to native x86-64/Windows PE without the bootstrap host runtime) still retains the preserved Rust bootstrap (`bootstrap-rust-v1.0.0`, `cargo build --release --locked`) and fallback Python scripts (`sdk/package.py`, `sdk/clean_install_test.py`) until a future native-collections/PE codegen stage compiles `compiler/flowc.flow` and `runtime/flowvm.flow` directly into host executables on Linux, Windows, and macOS.
