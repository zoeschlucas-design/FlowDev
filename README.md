# Flow

**One meaning. Many expressions. Predictable results.**

Flow is an independently specified programming language designed to read like structured English.

```flow
Say "Welcome to Flow!"
Set account balance to 100
Increase account balance by ten
Say "Your balance is " followed by account balance
```

## Project status

The first language specification is complete; implementation has not begun. This starter kit contains the language standard and instructions for Codex, examples, and test fixtures. It does not contain a runnable compiler.

- [FLOW_SPEC.md](FLOW_SPEC.md): authoritative language design baseline.
- [AGENTS.md](AGENTS.md): standing instructions for development agents.
- [PROJECT_STATE.md](PROJECT_STATE.md): persistent implementation status.
- [CODEX_START.md](CODEX_START.md): initial development assignment.
- `examples/`: proposed valid Flow programs.
- `tests/fixtures/`: manually specified golden outputs.

## First milestone

Build a dependency-light Rust bootstrap CLI capable of checking and executing Flow programs, following the formal specification. Start by running hello.flow end to end and testing the result, then implement the remaining v0.1 profile.

Planned CLI:

```text
flow run examples/hello.flow
flow check examples/hello.flow
flow --version
```

These commands are not available until the CLI is implemented.

Scope: Flow programming language, not FlowOS. Distribution licensing is left to Lucas; do not assume an open-source license or publish the repository publicly.
