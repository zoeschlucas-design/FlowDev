# Flow project state

## Current status

- Language design: Flow Language Specification v0.1, initial design baseline.
- Implementation: not yet started; this is a repository bootstrap kit.
- Compiler version: none.
- Bootstrap implementation: Rust (proposed in specification).
- Runtime target: independent interpreter/typed IR first.
- Build and test status: no compiler exists; no language conformance tests have been run.
- GitHub repository: zoeschlucas-design/Flow (public visibility approved by Lucas).
- Repository is for Flow, the programming language only.

## Milestones

- [x] Define and preserve the official language specification.
- [x] Establish persistent development instructions and state tracking.
- [x] Seed example source files and golden output fixtures.
- [ ] Initialize Cargo project and CLI.
- [ ] Represent standard vocabulary and tokenize source with spans.
- [ ] Parse the canonical AST and validate equivalent phrases.
- [ ] Implement semantic checks and typed IR.
- [ ] Execute text output, variables, numbers, and expressions.
- [ ] Execute control flow, input, and typed functions.
- [ ] Implement diagnostics and resource bounds.
- [ ] Pass all mandatory conformance and boundary tests.
- [ ] Build and verify the first usable release.
- [ ] Propose portable bytecode and later extension profiles.

## Next assignment

Follow FLOW_SPEC.md §14–16. Build a small vertical slice: tokenize, parse, validate, and execute `Say "Hello, world!"` end to end with real Rust tests. Then incrementally implement the remaining mandatory profile. Do not claim full v0.1 compatibility until every required behavior is tested.

## Design decisions

The specification defines the language, not operating-system functionality. Source format is .flow; the initial execution architecture is typed IR with an interpreter. English sentence patterns and synonyms must normalize before execution.

## Known limitations

No executable, compiler, parser, interpreter, installer, bytecode encoding, native backend or operating system has been built. The examples and fixtures describe expected behavior, not verified runtime results.
