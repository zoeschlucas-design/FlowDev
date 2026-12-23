# FlowPkg local packages, preview 1

The SDK includes an independent offline resolver. A package is one Flow source program and its dependency manifest. No package code runs during resolution or installation. Source-level modules and imports remain a separate language design decision.

## Example

Create this directory layout. The root Flow.pkg contains the line `greet ^1.0.0`. The leaf Flow.pkg is empty. Put `Say "Hello"` in main.flow.

```text
Flow.pkg
packages/
  greet/
    1.0.0/
      Flow.pkg
      main.flow
```

In the directory containing the root manifest run

```sh
flowpkg lock
flowpkg install --locked
flow build flow-vendor/greet/main.flow -o greet.flowb
flowvm greet.flowb
```

Commit Flow.lock and preserve the local package tree to replay the build. A new compatible version appearing in the local store cannot change an existing locked installation. Commands require a fresh output file or directory. Move previous output aside before explicitly updating a lock or reinstalling. A disk failure may leave partial output. Run in a trusted local tree.

## Resolution and integrity

Each nonblank line gives a lowercase package name and one exact or caret version. A leading # starts a comment line. Names begin with an ASCII letter and contain letters, digits or hyphens. Portable names exclude Windows device names. Versions are canonical unsigned major.minor.patch. A caret requires at least that version and preserves the prefix through the first nonzero component. For example ^0.2.3 accepts 0.2.4 and excludes 0.3.0.

The solver sorts package names, tries compatible versions highest first and backtracks when a transitive dependency conflicts. It selects one version per name and rejects cycles. The lock stores sorted version pins and byte-counted snapshots of the root manifest, selected manifests and source files. Installation with --locked checks exact bytes against the local store, validates the entire graph and only then writes source copies. Keep line endings consistent between machines. Lockfiles are readable snapshots, not signatures. Treat them as source code. No network, registry, scripts, automatic imports or build hooks are involved.

Limits include 64 KiB per manifest, 8 MiB per source, 16 MiB per lock, 128 packages, 256 candidate versions per package and 4,096 search states. The benchmark command from the repository root is `python sdk/benchmark-packages.py` after a release build.

## Restore without the local store

Transfer trusted copies of Flow.pkg and Flow.lock, preserving exact bytes. In a fresh directory run `flowpkg install --from-lock`, then `flowpkg verify`. Restore validates the lock version, ordering, UTF-8 lengths, root manifest bytes, constraints, graph reachability and cycles before creating flow-vendor. No packages directory is needed. This mode trusts the embedded source. Only use lockfiles you trust. For independent comparison to a local source store, retain `install --locked`.

Verify compares each expected main.flow to its pinned bytes without changing any files. It does not authenticate the lock or inspect unrelated files. Neither mode replaces an existing flow-vendor directory.

## Check a candidate set in Flow

Run `flow tools/select-version.flow` from the SDK directory. Answer true for caret compatibility or false for an exact pin. Enter the three required version components separately, then the candidate count and each candidate's three components. Candidates may arrive in any order. The last line reports the highest match or no compatible version. For example, true with 0.2.3 selects 0.2.4 over 0.3.0. Use one integer per line, each in the range 0 through 4294967295, with up to 256 candidates.

This independent Flow implementation answers a single dependency question without filesystem access. FlowPkg still owns manifest parsing, transitive resolution, backtracking and lockfile installation.
