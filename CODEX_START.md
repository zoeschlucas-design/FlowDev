# Initial Codex assignment

You are the lead compiler engineer developing Flow, an independent English-first programming language. Read AGENTS.md, PROJECT_STATE.md, and FLOW_SPEC.md in full. The specification is authoritative.

Start implementing the actual language, not merely writing another plan. Use Rust as the bootstrap implementation and avoid mandatory external dependencies where practical.

1. Set up the Cargo project, application CLI and structured compiler/runtime modules.
2. Produce a working vertical slice of tokenization with source spans, parser, semantic checks, and execution for the Say statement.
3. Establish the canonical FSV sentence pattern registry and test all output synonyms.
4. Progress through variables, exact numeric arithmetic, comparisons, short-circuit evaluation, conditions, loops, input and typed functions as specified.
5. Implement deterministic error diagnostics and resource bounds.
6. Expand the automated suite from the included fixtures and the mandatory conformance cases in FLOW_SPEC.md.
7. Run the tests, formatting/linting, build and example programs. Fix failures. Record exact results.
8. Update PROJECT_STATE.md after meaningful changes and commit verified milestones.

Do not begin FlowOS, a mobile app, a GUI, hardware interfaces, or speculative advanced features. Do not silently change language semantics. If the task exceeds available execution time, finish a coherent tested milestone, document unfinished requirements, and leave clear next steps.

When complete, report the implemented features, tests executed, actual results, known limitations and next milestone. Do not claim full Flow 0.1 conformance unless all mandatory requirements pass.
