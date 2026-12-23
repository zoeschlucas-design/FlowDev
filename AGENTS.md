# Flow development instructions

## Scope and authority

Flow is an independent, English-first general-purpose programming language, not FlowOS. Read FLOW_SPEC.md and PROJECT_STATE.md at the start of each task. FLOW_SPEC.md is the authoritative v0.1 language standard. Its mandatory profile is distinct from proposed extensions. Resolve substantive contradictions or changes to language semantics with Lucas before implementing them; do not silently change the specification.

## Implementation

- Bootstrap using Rust and its standard library. Keep mandatory external dependencies to a minimum.
- Preserve source spans from lexing onward. Normalize documented sentence patterns using grammar-aware parsing, never blind word substitution or AI interpretation.
- Maintain a deterministic parser, semantic checker, typed representation and runtime.
- Keep the language core independent of optional libraries and host functionality.
- Prefer readable, modular implementations with checked arithmetic, bounded execution and useful diagnostics.
- Do not introduce unsupported syntax or execute host file/network/hardware operations in the v0.1 standard profile.
- No OS, jailbreak, mobile app, device drivers or graphical environment in this repository.
- Preserve the FlowB 0.1 compatibility contract in docs/FLOWB.md. Keep existing image fixtures and vocabulary/flowb-0.1.txt immutable. Add versioned readers and new fixtures for incompatible changes.

## Quality gates

- Tests must cover mandatory positive, negative, and synonym-equivalence cases in FLOW_SPEC.md §15 plus boundary tests.
- Add regression tests for every bug and new behavior. Check exact stdout, stderr diagnostics, status, source spans, and failure isolation.
- Run formatting, linting, tests, compilation, and example execution as appropriate.
- Benchmark meaningful performance changes using reproducible configuration. Never claim performance or implementation status without evidence.
- Do not mark proposed features as operational before verification.

## Workflow

1. Read FLOW_SPEC.md, AGENTS.md and PROJECT_STATE.md.
2. Identify a bounded milestone and implement it, without inventing language semantics.
3. Run relevant tests and fix regressions.
4. Update PROJECT_STATE.md with scope, verification, limitations, and next steps.
5. Commit changes with descriptive messages when the environment permits; do not push secrets or make a repository public.
6. Stop for user review before making incompatible changes to the language standard.

If a necessary tool, environment, or permission is unavailable, state the blocker and exact verification still needed. Do not fabricate test output.

## Rust bootstrap verification

Run the commands in README.md from the repository root. Keep the TSV registry and parser aligned and preserve independent golden fixtures. Record benchmark conditions and separate compiler timing from interpreter timing. Keep language changes subject to the approval rule above.

## Permanent design requirements

Read FLOW_VISION.md, FLOW_CAPABILITIES.md and the relevant architecture documents alongside FLOW_SPEC.md and PROJECT_STATE.md before editing. Universal programmability, offline independence, extensibility, safe defaults and architectural flexibility are founding objectives. Keep portable semantics separate from target and host policy. Preserve the Rust bootstrap until a repeatable self-hosted compiler passes the same tests. Avoid coupling ordinary compilation to external services or a single application domain.

Keep the capability matrix and its evidence current at every milestone. Recount demonstrated outcomes, distinguish host binaries from native Flow backends and label untested platforms. Long-term objectives alone must not delay a qualified release. Preserve existing language semantics unless Lucas approves a change. Record repository-description permission failures. Never mark v1.0 complete without agreed verification, and never publish without explicit approval.

After each verified milestone, update .github/description.txt with the tested scope. The SDK workflow syncs it after the complete native matrix passes on a trusted default-branch push when the owner has provisioned FLOW_METADATA_TOKEN with repository Administration write access. Keep credentials out of commits and logs. If metadata access is unavailable, record the blocker in PROJECT_STATE.md.
