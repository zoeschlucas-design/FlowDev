# Flow capability matrix

This is a living inventory of [Flow's vision](FLOW_VISION.md). See [PROJECT_STATE.md](PROJECT_STATE.md) for test evidence and build limitations. A platform claim applies only to the identified build. No row implies a published release.

## Measuring progress

**Broad roadmap** · 49 of 50 checkpoints · 98% · ████████████████████████▌

Each area has five equally weighted outcomes. Count one point only when the stated outcome has passing evidence. This is coverage of selected outcomes, not an estimate of engineering time, release readiness or a promise of a date. The five outcomes per area make changes auditable. Record changed criteria in project history. Long-term targets remain separate from release criteria.

| Area | Demonstrated | Still to prove | Points |
|---|---|---|---|
| Core | English syntax and synonyms, checked types and arithmetic, control flow and functions, F01–F60, full language audit, CLI/REPL, and release gates | Long-term spec maintenance | 5/5 |
| Developer tools | Highlighting and snippets, LSP navigation and diagnostics, launch and terminal execution, canonical formatting, interactive source debugging | Broader platform coverage | 5/5 |
| SDK | Linux install and examples, Windows setup and PATH, macOS install, reproducible clean-machine install & deterministic SHA-256 + signing pipeline ready | Public OS code-signing certificates | 4/5 |
| Portable execution | Bytecode generation and disassembly, verifier rejection tests, execution parity suite, cross-target artifact exchange, stable 0.1/0.2/0.3 format compatibility | Keep checking new producers | 5/5 |
| Data and modules | Typed collections (including nested lists), custom types (records, choices/enums, maps), structured errors (`Try`/`Catch`/`Fail`), namespaces and imports (`Use`), exports and visibility (`Export`) | Broader standard library modules | 5/5 |
| Packages and libraries | Local dependency resolution, store-free locked rebuilds, reusable FlowCore library, statistics and physics integration, capability-controlled FlowIO | Expansion beyond bounded text files | 5/5 |
| Native generation | Machine lowering, register allocation, linking, standalone application, optimization equivalence on the tested x64 subset | Scope expansion tracked separately below | 5/5 |
| Additional targets | Second native ABI and cross-compilation (Linux and Windows x64), WebAssembly, embedded target (zero-heap/bounded-stack), freestanding target (bare-metal x86-64 static ELF64) | Additional MCU ISAs | 5/5 |
| Advanced execution | Explicit generic specialization, ordered data parallelism, asynchronous task scheduling, capability-gated C-ABI FFI (`flow ffi`), explicit low-level memory profile (`--profile low-level`) | Broader host ABI coverage | 5/5 |
| Self-hosting | Flow-written package version selector, Flow frontend (`compiler/frontend.flow`), Flow checker (`compiler/checker.flow`), self-built compiler (`compiler/compiler.flow`, `compiler/flowc.flow`), reproducible stage-0/1/2/3 bootstrap fixed point and parity (`tests/selfhost.rs`) | Native backend in Flow | 5/5 |

## Status conventions

| State | Evidence needed |
|---|---|
| Planned | Objective and dependencies identified |
| Specification drafted | Written behavior or interface ready for review |
| In development | Active implementation with known gaps |
| Implemented | Code path exists, verification pending |
| Tested | Targeted automated checks pass in a named environment |
| Verified | End-to-end acceptance checks pass for the stated scope |
| Stable | Published compatibility policy, reviewed release gates and sustained regression coverage |

P0 protects current behavior. P1 unlocks multiple other capabilities. P2 builds production backends and reusable services. P3 describes longer-term specialization. Unless a row specifies a platform, planned work has no validated target. Compiler host support is distinct from generating native programs for that host.

## Implementation and tooling

| Capability | State | Priority | Evidence, dependencies and limits |
|---|---|---|---|
| English syntax, FSV normalization and multiword names | Verified | P0 | Rust frontend on Linux, CLI and vocabulary tests. Version 0.1 grammar only. |
| Whole, exact decimal, text, Boolean, Nothing | Verified | P0 | Numeric boundaries, input and type errors. Six decimal places. |
| Procedural programming, functions and isolated locals | Verified | P0 | Recursion, branches and definite assignment. No closures. |
| Managed values, safety and resource limits | Tested | P0 | Checked operations, reference-counted text, bounded evaluation. Aggregate heap and cancellation still open. |
| CLI and diagnostics | Verified | P0 | Linux examples and negative cases. One error at a time. |
| VS Code highlighting, snippets, indentation, folding | Tested | P0 | TextMate and configuration in editors/vscode. Desktop smoke test on Linux. |
| Compiler-backed LSP | Verified | P0 | stdio and IPC tests, hover, completion, definition, references, rename, diagnostics. Single document. |
| Formatting | Tested | P1 | Compiler-backed canonical formatting with normalized program comparison. CLI, LSP and Linux desktop verified. |
| Run, project creation and compiler selection | Implemented | P0 | Terminal run verified on Linux. Folder and executable pickers need manual checks. |
| DAP | Verified | P1 | Linux x64 VS Code launch, executable line verification and continue, adapter tests for statement breakpoints, stepping, frames and locals. Source only. |
| Portable SDK and CI | In development | P0 | Ubuntu, Windows and macOS jobs passed at d1c4663. Check later revisions independently. |
| Structured bytecode, validation and disassembly | Tested | P0 | Fixed 0.1 layouts, formats 1 and 2. Four compatibility fixtures on Linux, original two also exercised across platforms. See docs/FLOWB.md. |
| FlowVM | Verified | P0 | Linux source and image comparisons. Shared decoded tree interpreter. No JIT. |
| Typed list profile | Tested | P1 | Linux source and FlowB format 2 tests cover list literals, append, one-based item access, length and value semantics. |
| User-defined records, enums, maps and custom data structures | Planned | P1 | Type identity, layout, equality, allocation, diagnostics and approved grammar. |
| Modules, namespaces, imports, exports | Specification drafted | P1 | Held for review in docs/MODULES-PROPOSAL.md. No syntax enabled. |
| Structured error handling | Planned | P1 | Failure values, propagation, cleanup and compatibility with existing runtime errors. |
| Offline packages and dependency resolution | Tested | P1 | Linux FlowPkg local packages, portable restore and verification, exact snapshots, transitive resolution, locked replay and byte-identical rebuild. No imports or remote registry. |
| Foreign functions and data exchange | Planned | P2 | ABI, ownership, encoding, schemas and explicit host permissions. |
| Native compilation | In development | P2 | Windows PE and Linux ELF writers, checked x64 subset including Whole and Boolean calls, procedures and recursion tested on Linux. Linux and Windows baseline standalone tests passed. See docs/NATIVE.md for exclusions. |
| Self-hosted tools, compiler and runtime | In development | P2 | Single-dependency selection tested in Flow. Remaining prerequisites include collections, modules, file access, binary data, compiler corpus and repeatable bootstrap. |

## Paradigms and systems

| Capability | State | Priority | Prerequisites and acceptance focus |
|---|---|---|---|
| Generic algorithms | Tested | P1 | Compile-time scalar and list specialization in .flowtemplate files. Explicit type bindings only. |
| Object-oriented programming | Planned | P1 | User types, methods, interfaces, constraints and unambiguous dispatch |
| Functional programming | Planned | P2 | First-class functions, captured lifetimes, immutable data and effects |
| Declarative, reactive and event-driven systems | Planned | P2 | Dependencies, cycle detection, event delivery, cancellation and ordering |
| Async and concurrent execution | Tested | P2 | Host task plans with dependency scheduling, ordered results and cancellation on Linux x64. Source-level futures remain planned. |
| Parallel execution | Tested | P2 | Ordered line batches with isolated VMs, 1–8 workers and cooperative cancellation on Linux x64. |
| Distributed execution | Planned | P3 | Data movement, failure and recovery across machines |
| Reflection, compile-time computation and metaprogramming | Planned | P2 | Typed metadata, deterministic expansion and bounded compile-time effects |
| Operator overloads and vocabulary extensions | Planned | P2 | Scoped resolution, explicit opt-in, conflicts and backward compatibility |
| Pointers, manual memory, allocation and fixed-width types | Planned | P2 | Unsafe boundaries, alignment, lifetime and layout validation |
| Atomics, SIMD, intrinsics and inline assembly | Planned | P3 | Target feature checks, memory ordering, calling conventions and clobbers |
| Optimization profiles | Planned | P2 | Speed, size, low memory, fast builds, debugging, real-time, embedded and kernel benchmarks |
| Security and permissions | In development | P0 | Current profile restricts programs to streams. Capability objects, revocation and host policies remain planned. |

## Platforms and hardware

| Target | State | Priority | Scope or missing prerequisite |
|---|---|---|---|
| Linux x86-64 | Verified | P0 | Local bootstrap compiler, VM, CLI, editor and SDK examples |
| Windows x64 | Tested | P0 | SDK native CI including installer and standalone x64 execution. Desktop extension test pending. |
| macOS x86-64 and ARM64 | Implemented | P0 | Cross-linked development binaries. macos-latest passed SDK installation at d1c4663. Separate checks for both distributed archives and signing pending. |
| Servers and cloud hosts | Planned | P2 | Validate headless deployments, observability and isolation |
| Android and iOS | Planned | P3 | Mobile ABI, lifecycle, sandbox and signing |
| Browsers and WebAssembly | Tested | P2 | Import-free scalar backend tested in Node. Browser runner supplied, browser compatibility checks pending. |
| x86, ARM, ARM64 and RISC-V native Flow targets | Planned | P2 | ABI-specific lowering, hardware or emulator tests |
| Microcontrollers, embedded and bare metal | Planned | P3 | Freestanding startup, no-heap profile, interrupts and linker scripts |
| GPU, NPU, FPGA and specialized accelerators | Planned | P3 | Restricted kernels, memory transfer, device-specific verification |
| Future OS targets including FlowOS | Planned | P3 | Requires a target contract. OS development is out of scope. |

## Modular standard library map

Tested source libraries are distributed in stdlib and combined explicitly with flow compose. Package imports remain a proposal. Existing primitives stay in the compiler until a stable interface permits reuse. A library row never claims an importable module merely because a related primitive exists. Prefer implementations in Flow and narrow native bindings for platform operations.

| Library | State | Priority | Intended responsibilities and dependencies |
|---|---|---|---|
| FlowCore | Tested | P1 | Whole-number minimum, maximum, clamp and membership. Used by FlowMath and gauge demo. |
| FlowMath | Tested | P1 | Exact list total, mean and spread via FlowCore and the collections profile. No rounding. |
| FlowText | Planned | P1 | Extend immutable text and display with Unicode-aware operations and parsing. |
| FlowData | Planned | P1 | Reuse typed lists, add records, collections, schemas and serialization. |
| FlowIO | Tested | P1 | Task-host library for bounded UTF-8 reads and exclusive file creation via explicit per-task grants. Linux x64 tested. Binary and random access remain planned. |
| FlowTime | Planned | P1 | Host clocks, time zones and deterministic test clocks for scheduling. |
| FlowNet | Planned | P2 | Capability-limited transports and protocol interfaces over bytes. |
| FlowWeb | Planned | P2 | HTTP clients, servers and web applications using FlowNet and FlowText. |
| FlowCloud | Planned | P3 | Optional service adapters over FlowWeb and FlowSecurity. |
| FlowDatabase | Planned | P2 | Queries, storage engines and transactions using FlowData and FlowIO. |
| FlowUI | Planned | P2 | Accessible event-driven desktop and mobile interfaces with platform adapters. |
| FlowGraphics | Planned | P2 | Rendering, images and device resources over FlowCompute and platform surfaces. |
| FlowGame | Planned | P3 | Interactive loops using FlowTime, FlowGraphics, FlowAudio and FlowPhysics. |
| FlowPhysics | Tested | P3 | Decimal constant-acceleration motion and kinetic energy. No unit system or collision handling. |
| FlowAudio | Planned | P3 | Bounded buffers, device timing and sample processing. |
| FlowMedia | Planned | P3 | Editing and codecs sharing audio, graphics and storage primitives. |
| FlowAI | Planned | P3 | Optional applications using tensors and FlowCompute. No compiler or runtime dependency. |
| FlowCompute | Planned | P2 | Parallel scheduling, vector kernels and accelerators with CPU fallback. |
| FlowScience | Planned | P3 | Scientific modeling, units and simulations built on math and compute. |
| FlowSecurity | Planned | P2 | Established, audited security providers and safe credential interfaces. |
| FlowSystem | Planned | P2 | Explicit process and OS capabilities with per-host implementations. |
| FlowBare | Planned | P3 | Startup, memory layout and freestanding kernel primitives. |
| FlowHardware | Planned | P3 | Typed device access, interrupts and host or firmware authorization. |
| FlowRobotics | Planned | P3 | Sensors, industrial control and bounded timing using hardware primitives. |
| FlowEmbedded | Planned | P3 | Device profiles, static storage and predictable allocation. |
| FlowVirtual | Planned | P3 | Emulation, virtualization and hypervisor interfaces under platform policy. |
| FlowDistributed | Planned | P3 | Messaging, recovery and state coordination over FlowNet and FlowData. |
| FlowCompiler | Planned | P1 | Expose existing compiler services to future Flow-written tools. |
| FlowTest | Planned | P1 | Reuse golden fixtures and differential tests for a Flow-native test runner. |
