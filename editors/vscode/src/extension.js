const vscode = require("vscode");
const { LanguageClient, TransportKind } = require("vscode-languageclient/node");
const path = require("node:path"),
  fs = require("node:fs");
const { Adapter } = require("./adapter");
let client;
const collections = () =>
  vscode.workspace.getConfiguration("flow").get("collections", false);
function discover() {
  const custom = vscode.workspace
    .getConfiguration("flow")
    .get("compilerPath", "");
  const candidates = custom
    ? [custom]
    : [
        ...(process.platform === "linux" && process.arch === "x64"
          ? [path.join(__dirname, "flow-linux-x64")]
          : []),
        ...(process.env.PATH || "")
          .split(path.delimiter)
          .filter((x) => path.isAbsolute(x))
          .map((x) =>
            path.join(x, process.platform === "win32" ? "flow.exe" : "flow"),
          ),
      ];
  for (const file of candidates) {
    try {
      if (!path.isAbsolute(file) || !fs.statSync(file).isFile()) continue;
      fs.accessSync(file, fs.constants.X_OK);
      return file;
    } catch {}
  }
  return "";
}
async function prepare(file) {
  const compiler = discover();
  if (!compiler)
    throw new Error(
      "Use Flow: Select Flow Compiler to choose a local Flow executable.",
    );
  const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
  if (
    doc.languageId !== "flow" ||
    doc.isUntitled ||
    (!(await doc.save()) && doc.isDirty)
  )
    throw new Error("Save a .flow program before running.");
  return { compiler, collections: collections() };
}
async function launch(file) {
  const { compiler } = await prepare(file);
  const task = new vscode.Task(
    { type: "flow", program: file },
    vscode.TaskScope.Workspace,
    "Run " + path.basename(file),
    "Flow",
    new vscode.ProcessExecution(
      compiler,
      [...(collections() ? ["--collections"] : []), "run", file],
      {
        cwd: path.dirname(file),
      },
    ),
  );
  task.presentationOptions = {
    reveal: vscode.TaskRevealKind.Always,
    focus: true,
    panel: vscode.TaskPanelKind.Dedicated,
  };
  return vscode.tasks.executeTask(task);
}
async function newProject() {
  const folder = (
    await vscode.window.showOpenDialog({
      canSelectFiles: false,
      canSelectFolders: true,
      canSelectMany: false,
      openLabel: "Choose parent folder",
    })
  )?.[0];
  if (!folder) return;
  const name = await vscode.window.showInputBox({
    prompt: "New Flow project folder",
    value: "HelloFlow",
    validateInput: (n) =>
      /^[a-zA-Z0-9][a-zA-Z0-9 _-]*$/.test(n)
        ? null
        : "Enter a folder name starting with a letter or digit.",
  });
  if (!name) return;
  const dir = path.join(folder.fsPath, name);
  await fs.promises.mkdir(dir);
  const file = path.join(dir, "main.flow");
  await fs.promises.writeFile(file, 'Say "Hello, Flow!"\n', { flag: "wx" });
  await vscode.window.showTextDocument(vscode.Uri.file(file));
}
async function start() {
  if (client) await client.stop();
  client = new LanguageClient(
    "flow",
    "Flow Language Server",
    { module: path.join(__dirname, "server.js"), transport: TransportKind.ipc },
    {
      documentSelector: [
        { language: "flow", scheme: "file" },
        { language: "flow", scheme: "untitled" },
      ],
      initializationOptions: {
        compiler: discover(),
        collections: collections(),
      },
    },
  );
  await client.start();
}
async function activate(context) {
  const register = (id, fn) =>
    context.subscriptions.push(
      vscode.commands.registerCommand("flow." + id, async () => {
        try {
          await fn();
        } catch (e) {
          vscode.window.showErrorMessage(e.message);
        }
      }),
    );
  register("run", async () => {
    let doc = vscode.window.activeTextEditor?.document;
    if (doc?.languageId !== "flow")
      throw new Error("Open a Flow program first.");
    if (doc.isUntitled) {
      if (!(await doc.save())) return;
      doc = vscode.window.activeTextEditor.document;
    }
    if (doc.uri.scheme !== "file")
      throw new Error("Save the program to a local file first.");
    await launch(doc.uri.fsPath);
  });
  register("newProject", newProject);
  register("compiler", async () => {
    const picked = await vscode.window.showOpenDialog({
      canSelectMany: false,
      openLabel: "Select Flow Compiler",
    });
    if (picked)
      await vscode.workspace
        .getConfiguration("flow")
        .update(
          "compilerPath",
          picked[0].fsPath,
          vscode.ConfigurationTarget.Global,
        );
  });
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (
        e.affectsConfiguration("flow.compilerPath") ||
        e.affectsConfiguration("flow.collections")
      )
        start().catch((e) => vscode.window.showErrorMessage(e.message));
    }),
    vscode.debug.registerDebugAdapterDescriptorFactory("flow", {
      createDebugAdapterDescriptor: () =>
        new vscode.DebugAdapterInlineImplementation(
          new Adapter(vscode, launch, prepare),
        ),
    }),
    vscode.debug.registerDebugConfigurationProvider("flow", {
      resolveDebugConfiguration(_, config) {
        if (
          !config.type &&
          vscode.window.activeTextEditor?.document.languageId === "flow"
        )
          return {
            type: "flow",
            request: "launch",
            name: "Launch Flow",
            program: "${file}",
          };
        return config;
      },
    }),
  );
  await start();
}
module.exports = { activate, deactivate: () => client?.stop() };
