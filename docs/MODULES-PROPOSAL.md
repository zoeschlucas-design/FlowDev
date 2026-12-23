# Local modules (--modules profile)

Status: approved and implemented under the opt-in `--modules` profile (Phase 2A). Default Flow v0.1 grammar and names remain unchanged when `--modules` is not enabled.

## Syntax

- **Import:** `Use "<package>" as <alias>` (top-level only; `<package>` must be pinned in `Flow.lock` and installed in `flow-vendor/<package>/main.flow`).
- **Export:** `Export <definition-name>` (top-level only; must name a function or procedure defined in the same file). Definitions not listed in an `Export` statement remain private to their module.
- **Qualified function calls:** `result of <alias>'s <function> with (<args>)` or `result of <alias>'s <function>`.
- **Qualified procedure calls:** `Run <alias>'s <procedure> with <args>` or `Run <alias>'s <procedure>`.

## Validation and semantics

- When a program contains `Use` statements, the compiler verifies `Flow.pkg`, `Flow.lock` (`FlowLock 1`), and `flow-vendor/<pkg>/main.flow` byte-for-byte before loading any library. Missing, unpinned, corrupted, or tampered lockfiles or installed sources are rejected (`F2005`).
- Circular imports (direct or transitive) are rejected (`F2005`) with the exact `Use` file, line, and column.
- Imported libraries may contain definitions, `Use` statements, and `Export` statements only. Top-level imperative actions in an imported library are rejected (`F2004`) at the offending library line.
- Every span preserves its source-file identity (`Pos.file` indexed into `SourceTable`) so compile-time and runtime diagnostics report the exact `file:line:col` and source excerpt for both root and library files.
- Imported dependencies receive no additional host capabilities.
- `flow format FILE --modules` canonicalizes `Use`, `Export`, and possessive `<alias>'s <name>` calls while verifying normalized bytecode equivalence.
- Linked multi-module programs lower into collision-free FlowB 0.1 symbols (`mod0 ...`), so `flow build --modules` produces standard `.flowb` images runnable on `flowvm` without breaking FlowB 0.1 compatibility.
