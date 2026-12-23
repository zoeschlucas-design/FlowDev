# Flow SDK development build

Extract the ZIP and run `bin/flow examples/hello.flow` or `bin/flowvm examples/functions.flow`. Use .exe on Windows. Each executable is self-contained apart from platform system libraries. These unsigned builds do not require a Rust toolchain.

- On Linux and macOS run `sh install.sh` to copy the SDK to ~/.local/share/flow-sdk and add its bin directory to the user shell profile. Start a new shell. To uninstall, remove the matching PATH line and the dedicated SDK directory after saving any edits.
- On Windows the per-user setup installs in LocalAppData under Programs/FlowSDK. Restart terminals and VS Code for PATH changes. For a portable ZIP run path.ps1 if desired. If local policy prevents PowerShell scripts, add the extracted bin directory to the user PATH manually. Use Apps to uninstall the installer version.
- Install editor/flow-language-1.0.0.vsix using VS Code's Install from VSIX command. The extension runs the bundled language server using VS Code's runtime. Set Flow: Select Flow Compiler to the installed executable if needed. No separate Node installation is needed for VS Code. The adjacent JavaScript server copy is for other compatible Node hosts.
- Keep your own projects outside the SDK directory. SDK updates can replace examples. Run only trusted code. Use the host's process limits for untrusted input.

Try `bin/flow build examples/functions.flow -o demo.flowb`, then `bin/flowvm demo.flowb`. See FLOWB.md for the development format. Build refuses to overwrite an existing image.

See PACKAGES.md for local offline resolution with bin/flowpkg and COLLECTIONS.md for the opt-in list profile.

See NATIVE.md for the x86-64 native subset and standalone application commands.

## Zero-Toolchain Self-Verification

After extracting or installing the SDK on Linux/macOS, run:

```sh
sh verify.sh
```

`verify.sh` uses only standard POSIX utilities plus the installed Flow binaries (no Rust, Cargo, Python, or Node.js). It verifies `SHA256SUMS`, checks tool versions, runs all bundled `examples/*.flow` through both `flow` and `flowvm`, and runs the bundled self-hosted compiler (`compiler/flowc.flow`) to compile and execute `examples/factorial.flow` (`120`).

The SDK also bundles the Flow-written native x86-64 ELF64 compiler (`compiler/flowc_native.flow`), the Flow-written package solver/verifier (`tools/flowpkg.flow`), and [INDEPENDENCE.md](INDEPENDENCE.md). Rebuilding the host VM/runtime binaries from source or producing new release ZIP archives still uses the preserved Rust bootstrap (`bootstrap-rust-v1.0.0`) and `sdk/package.py` until Independence Stage 2.
