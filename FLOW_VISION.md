# Flow's long-term vision

**One language. Unlimited possibilities.**

**One meaning. Many expressions. Predictable results.**

This document defines Flow's founding objectives. [FLOW_SPEC.md](FLOW_SPEC.md) governs current source semantics. [FLOW_CAPABILITIES.md](FLOW_CAPABILITIES.md) records what works. An ambition here grants neither a language feature nor a hardware permission.

## Universal programmability

A person should be able to start with `Say "Hello"` and keep using Flow as the work grows into a browser, a robot controller or a compiler. Flow should support any class of software that its target, execution environment and permissions can sustain. A small microcontroller should be able to omit a heap and graphics stack. A hosted application should be able to use managed values without learning an allocator. Both should share a language.

The intended range includes desktop and mobile applications, websites and browsers, cloud services, distributed systems, enterprise and financial software, storage engines, games and rendering, multimedia production, scientific simulation, machine learning, networking infrastructure, robotics and industrial automation. It extends to compilers, virtual machines, hypervisors, emulators, firmware, drivers, bootloaders and kernels. These are eventual application domains. This repository builds a language. It does not implement FlowOS or a particular application.

## Design commitments

1. **Readable and determinate.** Each accepted phrase has a defined grammatical position and a canonical meaning. Resolve synonyms before execution. Reject ambiguity at its source. Keep diagnostics in the programmer's vocabulary and preserve source spans through lowering.
2. **Independent and offline.** A local toolchain must compile and run ordinary programs without AI, accounts, network access or proprietary services. Rust is the bootstrap. Preserve it as a reference until a reproducible Flow compiler can rebuild itself. Optional native primitives and interoperable protocols should have documented contracts and substitutes.
3. **Many programming styles.** Procedures, values, user types and generics form the foundation for object-oriented and functional programming. Declarative, reactive and event-driven code needs explicit dependencies, event ordering and lifetimes. Async, concurrent, parallel and distributed computation needs defined scheduling guarantees, cancellation, memory ordering and failure models. Model nondeterministic events as explicit inputs. Keep systems programming available without forcing low-level concepts into the first lesson.
4. **Extensible without surprise.** Reflection, metaprogramming, compile-time computation, operator overloads, domain vocabulary and custom structures need deterministic resolution, resource limits and declared scope. An import must never silently reinterpret an older program. Compiler extensions must not inherit host access merely by being installed.
5. **Safety by default.** Keep managed memory, checked arithmetic, type checking and bounded execution available. Require explicit, reviewable boundaries for pointers, manual allocation, inline assembly, foreign calls and processor intrinsics. Separate an unsafe operation from the authority to access a device. Host policy is the final authority.
6. **Performance with evidence.** Track correctness, startup, compile time, execution time, peak memory and artifact size separately. A target may trade code size for throughput or debugging for optimization. Measure comparable workloads and disclose the trade. Real-time guarantees require demonstrated worst-case bounds.

## Architecture contracts

The following are design requirements for future interfaces. Current implementations are identified in the matrix.

| Boundary | Contract for additions |
|---|---|
| Source and vocabulary | Explicit profile and version, reserved words, precedence, normalization, ambiguity checks, examples and migration tests. Share the compiler with language tools. |
| Modules and packages | Namespaced public interfaces, private implementation, explicit imports and exports, deterministic dependency resolution, content verification, lockfiles and offline rebuilds. Refuse cycles unless their semantics are specified. |
| Typed representation | Preserve type, location, effects, ownership and evaluation order. Define validity checks before and after lowering. Keep machine widths and host handles out of portable operations. |
| Optimization passes | Declare prerequisites and preserved invariants. Compare observable effects, numerical results and failure order with the reference interpreter. Keep a way to disable each transformation. |
| Backend and target | A target describes architecture, ABI, endianness, alignment, available instructions, memory model, object format, runtime requirements and supported features. Diagnose unsupported features before execution. |
| Runtime and host | Separate allocation, streams, clocks, scheduling, cancellation and capabilities. Hosted, sandboxed and freestanding implementations may provide different services. Verify bytecode before granting it execution. |
| Interoperability | Specify calling conventions, layout, lifetime, ownership, encoding, errors and thread rules. Use versioned schemas for data interchange. Keep foreign dependencies optional. |
| Libraries and tools | Prefer Flow implementations. Isolate audited native primitives behind small interfaces. Use standard protocols such as LSP and DAP. Keep optional packages out of the minimal runtime. |

Target families include Windows, Linux, macOS, Android, iOS, browsers, servers, cloud environments, embedded and bare-metal devices, and future operating systems including FlowOS. Plan for interpreters, portable bytecode, direct native code, WebAssembly, cross-compilation and freestanding images. Architectures include x86, x86-64, ARM, ARM64, RISC-V, microcontrollers, SIMD units, GPUs, NPUs, FPGAs and other accelerators. Hardware-specific work needs capability discovery, data movement and synchronization rules. An accelerator may accept only a restricted subset.

## Delivery and compatibility

1. Keep the bootstrap compiler, source tests, editor, SDK and portable VM usable while evolving the language.
2. Add approved collections, custom types, structured errors, modules and deterministic local packages. Build core libraries before higher-level services.
3. Establish a native backend beginning with Windows x64, then additional systems and WebAssembly. Test ABI boundaries, standalone linking, optimization and freestanding constraints separately.
4. Port developer tools and compiler components to Flow as prerequisites mature. Compare bootstrap and self-built compilers using the same corpus. Require repeatable stage-two and stage-three builds and retain a recovery path.
5. Continue expanding programming styles, hardware support and domain libraries over multiple releases.

The agreed v1.0 scope must have explicit acceptance tests and verified self-hosting. Universal reach is a continuing objective beyond v1.0. A planned domain library alone cannot block an otherwise qualified release. Record the actual completion date only after all agreed gates pass. Publication requires separate owner approval.
