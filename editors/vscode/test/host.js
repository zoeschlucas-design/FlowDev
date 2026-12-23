const assert = require("node:assert/strict");
const vscode = require("vscode");
exports.run = async () => {
  const uri = vscode.Uri.joinPath(
    vscode.workspace.workspaceFolders[0].uri,
    "balance.flow",
  );
  const doc = await vscode.workspace.openTextDocument(uri);
  await vscode.window.showTextDocument(doc);
  assert.equal(doc.languageId, "flow");
  const extension = vscode.extensions.getExtension(
    "zoeschlucas-design.flow-language",
  );
  await extension.activate();
  for (let i = 0; i < 30; i++) {
    const entries = await vscode.commands.executeCommand(
      "vscode.executeDefinitionProvider",
      uri,
      new vscode.Position(1, 10),
    );
    if (entries.length) {
      assert.equal(entries[0].range.start.line, 0);
      break;
    }
    if (i === 29) assert.fail("No definition from Flow LSP");
    await new Promise((r) => setTimeout(r, 200));
  }
  const edits = await vscode.commands.executeCommand(
    "vscode.executeFormatDocumentProvider",
    uri,
    { tabSize: 4, insertSpaces: true },
  );
  let formatted = doc.getText();
  for (const edit of edits.sort(
    (a, b) => doc.offsetAt(b.range.start) - doc.offsetAt(a.range.start),
  )) {
    formatted =
      formatted.slice(0, doc.offsetAt(edit.range.start)) +
      edit.newText +
      formatted.slice(doc.offsetAt(edit.range.end));
  }
  assert.equal(formatted.split(/\r?\n/)[1], "Add ten to account balance");
  const exit = new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error("No terminal exit")), 15000);
    const sub = vscode.tasks.onDidEndTaskProcess((e) => {
      if (e.execution.task.definition.type === "flow") {
        clearTimeout(timer);
        sub.dispose();
        resolve(e.exitCode);
      }
    });
  });
  await vscode.commands.executeCommand("flow.run");
  assert.equal(await exit, 0);
  const points = [2, 4].map(
    (row) =>
      new vscode.SourceBreakpoint(
        new vscode.Location(uri, new vscode.Position(row, 0)),
      ),
  );
  vscode.debug.addBreakpoints(points);
  const sessionCheck = new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error("No debugger exit")), 20000);
    let checked = false;
    const verified = new Map();
    const hook = vscode.debug.registerDebugAdapterTrackerFactory("flow", {
      createDebugAdapterTracker(session) {
        return {
          onDidSendMessage: async (msg) => {
            try {
              if (msg.event === "breakpoint") {
                const point = msg.body.breakpoint;
                verified.set(point.line, point.verified);
              }
              if (msg.event === "stopped") {
                assert.equal(msg.body.reason, "breakpoint");
                assert.equal(verified.get(3), false);
                assert.equal(verified.get(5), true);
                const result = await session.customRequest("stackTrace", {
                  threadId: 1,
                });
                assert.equal(result.stackFrames[0].line, 5);
                checked = true;
                await session.customRequest("continue", { threadId: 1 });
              }
              if (msg.event === "exited") {
                clearTimeout(timer);
                hook.dispose();
                assert.equal(msg.body.exitCode, 0);
                assert.ok(checked);
                resolve();
              }
            } catch (error) {
              reject(error);
            }
          },
        };
      },
    });
  });
  assert.ok(
    await vscode.debug.startDebugging(vscode.workspace.workspaceFolders[0], {
      type: "flow",
      request: "launch",
      name: "Flow smoke test",
      program: uri.fsPath,
      stopOnEntry: false,
    }),
  );
  await sessionCheck.finally(() => vscode.debug.removeBreakpoints(points));
  console.log("FLOW HOST PASS");
};
