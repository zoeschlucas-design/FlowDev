# Flow for Visual Studio Code

Open a `.flow` file, choose **Flow: Run Flow** and interact with your program in the integrated terminal. The extension runs offline in desktop VS Code 1.85 or newer. It sends no source to a remote service.

## Install locally

1. In Extensions, open the **…** menu, choose **Install from VSIX…** and select `flow-language-1.0.0.vsix`. Alternatively run `code --install-extension flow-language-1.0.0.vsix`.
2. Install the matching SDK and restart VS Code. On Windows, use the per-user installer or extract the portable ZIP. If discovery fails, press **Ctrl+Shift+P**, choose **Flow: Select Flow Compiler** and select `%LOCALAPPDATA%\Programs\FlowSDK\bin\flow.exe` or the portable `Flow\bin\flow.exe`. No separate Rust, Cargo or Node.js installation is needed. On macOS select `bin/flow` from the SDK. The Linux x86-64 development VSIX also includes its own compiler.
3. Choose **Flow: New Flow Project**, select a parent directory and enter a new folder name. The extension creates and opens `main.flow` without overwriting an existing directory. You can also open a single local file.

The user setting `flow.compilerPath` accepts an absolute executable path. Discovery checks that setting first, then the bundled Linux compiler, then PATH. An incorrect explicit setting disables automatic fallback. If another extension claims the .flow suffix, use **Change Language Mode** and choose **Flow**.

## Try it

```flow
Ask "Your name?" and save the answer as person
Repeat three times
    Say "Hello, " followed by person
End repeat
```

Use the play button to save and run. Type `repeat` or `define` and choose a snippet. Use **Format Document** for canonical vocabulary and block indentation, F12 for definition, Shift+F12 for references and F2 for rename. The compiler checks unsaved text after a short pause. It reports the first error without running the file. Navigation is document-local and uses the first occurrence of a variable in its scope. Rename checks the proposed program and rejects conflicts. Formatting and rename require a clean check.

Open a saved Flow file and press **F5** with **Launch Flow**. Set a breakpoint on an executable statement or set `"stopOnEntry": true` in the launch configuration. Use Step Into, Step Over, Step Out and Continue. Inspect the Call Stack and Locals views. Program output appears in the Debug Console. Answer Ask prompts in the input box. Run Without Debugging uses the terminal.

Use a matching SDK with `flow debug` support. Breakpoints take effect on resume. Breakpoints start pending. The compiler identifies executable statements in the loaded source, including function bodies and nested branches. Blank lines, comments, block terminators and unsupported conditions remain unverified. A verified line stops only if execution reaches it. For repeated stops inside a loop, mark a statement in its body. Inspection shows up to 128 sorted locals per frame, text previews of 160 characters and item counts for lists. Live pause, editing variables, conditional breakpoints and debugging compiled files are unavailable.

## Build and verify

From the repository root, build the matching compiler first. Node 24 and npm are used for packaging. Dependency installation requires a populated npm cache or network access. Installed extensions need neither npm nor a network connection.

```sh
cargo build --release --locked
cd editors/vscode
npm ci
npm test
npm run package
```

The language server is a separate Node process. To use it with another LSP client run `node dist/server.js --stdio` and set FLOW_COMPILER or pass an absolute compiler path as initializationOptions.compiler. The server also supports Node IPC. It reads the compiler's --vocabulary registry and calls --editor with UTF-8 byte length and a source buffer on stdin. The compiler emits tab-separated line, name and error records. This internal protocol may change. Full-document analysis has a five-second process timeout. Syntax highlighting, snippets and vocabulary help remain available without a compiler.

Before Marketplace publication, verify publisher ownership, distribution rights, platform packages and desktop smoke tests. This development package is unsigned and unpublished.

Enable the experimental list profile with the **Flow: Collections** setting. It is off by default and applies to both compiler diagnostics and terminal runs.
