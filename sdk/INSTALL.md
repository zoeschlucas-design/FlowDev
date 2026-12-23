# Flow SDK 1.0.0 Installation

Extract the ZIP or run the Windows installer, then run `flow examples/hello.flow` or `flowvm examples/functions.flow`. Each executable is self-contained apart from platform system libraries. **End users do not need Rust, Cargo, Python, or Node.js installed to use the distributed Flow SDK.**

## Windows (Windows 10 and Windows 11)

Run `Flow-1.0.0-Setup.exe` for a per-user installation under `%LOCALAPPDATA%\Programs\FlowSDK` (no administrator elevation required).

What the Windows installer sets up:
- **File associations & ProgIDs:** Registers `.flow` (`Flow.SourceFile` — *Flow Source File*) and `.flowb` (`Flow.BytecodeFile` — *Flow Bytecode File*) with multi-resolution Windows icons (`icons\flow-source.ico`, `icons\flow-bytecode.ico`, and `icons\flow-app.ico`), `OpenWithProgids`, and Windows 10/11 Default Apps `Capabilities`.
- **Respects existing defaults:** Existing user-selected default apps (`UserChoice`) and third-party `.flow`/`.flowb` handlers are never overwritten or deleted. You can switch defaults at any time in Windows Settings → Apps → Default apps.
- **Explorer context menu actions:** Adds right-click actions for `.flow` (*Open*, *Run with Flow*, *Check with Flow*, *Compile to Flow Bytecode (.flowb)*) and `.flowb` (*Run with Flow VM*, *Verify Flow Bytecode*, *Disassemble Flow Bytecode*), including via `SystemFileAssociations` so Flow actions remain available even when another editor is your default app.
- **PATH, upgrades & clean uninstall:** Adds `%LOCALAPPDATA%\Programs\FlowSDK\bin` to your user `PATH` without duplicates on upgrade, notifies Explorer and open shells, and cleanly removes Flow's registry keys, `PATH` entry, and SDK files via **Settings → Apps → Flow SDK 1.0.0 → Uninstall** (or `uninstall.exe /S`).

For a portable Windows ZIP, extract it anywhere and optionally run `path.ps1` to add its `bin` directory to your user `PATH` (or `path.ps1 -Remove` to remove it). If local policy prevents PowerShell scripts, add the extracted `bin` directory to your user `PATH` manually. Restart open terminals for `PATH` changes to take effect.

## Linux and macOS

Run `sh install.sh` to copy the SDK to `~/.local/share/flow-sdk` and add its `bin` directory to your shell profile. Start a new shell. To uninstall, run `sh install.sh --uninstall` (or remove the matching `PATH` line and the SDK directory after saving any edits).

## Zero-Toolchain Self-Verification

After extracting or installing the SDK on Linux/macOS, run:

```sh
sh verify.sh
```

`verify.sh` uses only standard POSIX utilities plus the installed Flow binaries (no Rust, Cargo, Python, or Node.js). It verifies `SHA256SUMS`, checks tool versions, runs all bundled `examples/*.flow` through both `flow` and `flowvm`, and runs the bundled self-hosted compiler (`compiler/flowc.flow`) to compile and execute `examples/factorial.flow` (`120`).

The SDK also bundles the Flow-written native x86-64 ELF64 compiler (`compiler/flowc_native.flow`), the Flow-written package solver/verifier (`tools/flowpkg.flow`), and [INDEPENDENCE.md](INDEPENDENCE.md). Rebuilding the host VM/runtime binaries from source or producing new release ZIP archives still uses the preserved Rust bootstrap (`bootstrap-rust-v1.0.0`) and `sdk/package.py` until Independence Stage 2.

## Visual Studio Code

Install `editor/flow-language-1.0.0.vsix` using VS Code's **Extensions: Install from VSIX...** command. The extension runs the bundled language server using VS Code's runtime. Set `Flow: Select Flow Compiler` to the installed executable if needed. No separate Node.js installation is needed for VS Code. The adjacent JavaScript server copy is for other compatible Node hosts.

## Notes & quick examples

- Keep your own projects outside the SDK directory; SDK upgrades can replace bundled examples.
- Run only trusted code and use host process limits for untrusted input.
- Try `flow build examples/functions.flow -o demo.flowb`, then `flowvm demo.flowb`. See `FLOWB.md` for the bytecode format. `flow build` refuses to overwrite an existing image.
- See `PACKAGES.md` for offline resolution with `flowpkg`, `COLLECTIONS.md` for typed lists, `NATIVE.md` for x86-64 native executables, `TARGETS.md` for embedded/freestanding targets, `FFI_AND_MEMORY.md` for C-ABI FFI and low-level memory, `SELF_HOSTING.md` for the self-hosted compiler, and `INDEPENDENCE.md` for the Rust/Cargo independence roadmap.
