# Local module proposal

Status: held for review. These statements are not valid Flow syntax. No compiler, package or editor behavior depends on this document.

A future opt-in profile could let a root program import a pinned local package with `Use "prices" as shop`. A library would list public functions and procedures with `Export calculate total`. A call such as `result of shop's calculate total with (3)` would resolve within that namespace. Unexported helpers would stay private. New words and possessive punctuation must remain outside the default grammar.

A proposed implementation would validate the installed graph against Flow.lock, reject cycles and unresolved names, forbid top-level program actions in imported libraries and collect signatures before checking bodies. A dependency would receive no new host capabilities. Preserve a source-file identity with each span for diagnostics, navigation and debugging. Review naming, re-exports, version conflict policy, source maps and binary compatibility before any implementation.
