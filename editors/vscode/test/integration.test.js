const test = require("node:test");
const assert = require("node:assert/strict");
const { spawn, spawnSync } = require("node:child_process");
const path = require("node:path"),
  fs = require("node:fs");
const {
  createMessageConnection,
  StreamMessageReader,
  StreamMessageWriter,
} = require("vscode-jsonrpc/node");
const compiler =
  process.env.FLOW_TEST_COMPILER ||
  path.resolve(
    "../../target/release",
    process.platform === "win32" ? "flow.exe" : "flow",
  );
test(
  "LSP wire protocol with the Rust compiler",
  { timeout: 15000 },
  async (t) => {
    const child = spawn(
      process.execPath,
      [process.env.FLOW_TEST_SERVER || "dist/server.js", "--stdio"],
      {
        stdio: ["pipe", "pipe", "inherit"],
      },
    );
    const conn = createMessageConnection(
      new StreamMessageReader(child.stdout),
      new StreamMessageWriter(child.stdin),
    );
    t.after(() => {
      conn.dispose();
      child.kill();
    });
    conn.listen();
    const uri = "file:///example.flow",
      textDocument = { uri };
    const request = (method, params = {}) =>
      conn.sendRequest("textDocument/" + method, { textDocument, ...params });
    const start = await conn.sendRequest("initialize", {
      processId: process.pid,
      rootUri: null,
      capabilities: {},
      initializationOptions: { compiler },
    });
    assert.equal(start.capabilities.definitionProvider, true);
    await conn.sendNotification("initialized", {});
    let version = 0;
    async function update(text) {
      const promise = new Promise((resolve) => {
        let registration = conn.onNotification(
          "textDocument/publishDiagnostics",
          (msg) => {
            if (msg.version === version) {
              registration.dispose();
              resolve(msg.diagnostics);
            }
          },
        );
      });
      version++;
      if (version === 1)
        await conn.sendNotification("textDocument/didOpen", {
          textDocument: { uri, languageId: "flow", text, version },
        });
      else
        await conn.sendNotification("textDocument/didChange", {
          textDocument: { uri, version },
          contentChanges: [{ text }],
        });
      return promise;
    }
    const source =
      'Set total pay to 12\nDefine greet with total pay as text\nSay total pay\nEnd definition\nRun greet with "Lucas"\nSay "🌿" followed by TOTAL PAY';
    assert.deepEqual(await update(source), []);
    const position = { line: 5, character: 23 };
    assert.equal(
      (await request("definition", { position })).range.start.line,
      0,
    );
    assert.equal(
      (await request("definition", { position: { line: 4, character: 6 } }))
        .range.start.line,
      1,
    );
    const refs = await request("references", {
      position,
      context: { includeDeclaration: true },
    });
    assert.equal(refs.length, 2);
    assert.equal(refs[1].range.start.character, 21);
    assert.equal(
      (await request("prepareRename", { position })).start.character,
      21,
    );
    const edit = await request("rename", { position, newName: "net pay" });
    assert.equal(edit.changes[uri].length, 2);
    await assert.rejects(request("rename", { position, newName: "one" }));
    assert.deepEqual(await request("foldingRange"), [
      { startLine: 1, endLine: 2 },
    ]);
    const fmt = await request("formatting", {
      options: { tabSize: 4, insertSpaces: true },
    });
    assert.equal(fmt.length, 1);
    assert.equal(fmt[0].newText, "    ");
    assert.match(
      (await request("hover", { position: { line: 2, character: 1 } })).contents
        .value,
      /Say/,
    );
    assert.ok(
      (await request("completion", { position })).some(
        (c) => c.label === "Display",
      ),
    );
    assert.equal(
      (await update('Say "🌿" followed by missing'))[0].range.start.character,
      21,
    );
    assert.equal((await update("If true"))[0].code, "F1003");
    assert.equal((await update('Say 1 plus "bad"'))[0].code, "F2001");
    assert.deepEqual(await update("Say 1"), []);
    assert.deepEqual(await update('PRINT "Keep # Print"'), []);
    const rewritten = await request("formatting", {
      options: { tabSize: 2, insertSpaces: true },
    });
    assert.equal(rewritten[0].newText, 'Say "Keep # Print"');
    await conn.sendRequest("shutdown");
    await conn.sendNotification("exit");
  },
);
test("real TextMate tokenization, snippets and .flow contributions", async () => {
  const tm = require("vscode-textmate"),
    onig = require("vscode-oniguruma");
  const pkg = require("../package.json").contributes;
  assert.deepEqual(pkg.languages[0].extensions, [".flow"]);
  await onig.loadWASM(
    fs.readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm"))
      .buffer,
  );
  const registry = new tm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (p) => new onig.OnigScanner(p),
      createOnigString: (s) => new onig.OnigString(s),
    }),
    loadGrammar: async () => require("../flow.tmLanguage.json"),
  });
  const grammar = await registry.loadGrammar("source.flow");
  const scopes = grammar
    .tokenizeLine('DISPLAY "Hi # Flow" followed by ten # note', tm.INITIAL)
    .tokens.flatMap((t) => t.scopes);
  for (const scope of [
    "keyword.control.flow",
    "string.quoted.double.flow",
    "constant.numeric.written.flow",
    "comment.line.number-sign.flow",
  ])
    assert.ok(scopes.includes(scope), scope);
  for (const item of Object.values(require("../snippets.json"))) {
    const vars = {};
    const source = [item.body]
      .flat()
      .join("\n")
      .replace(
        /\$\{(\d+)(?::([^}]+))?\}/g,
        (_, k, v) => (vars[k] = v ?? vars[k]),
      );
    const response = spawnSync(
      compiler,
      ["--editor", String(Buffer.byteLength("Set total to 10\n" + source))],
      { timeout: 3000, input: "Set total to 10\n" + source, encoding: "utf8" },
    );
    assert.equal(response.status, 0);
    assert.doesNotMatch(response.stdout, /^E\t/m);
  }
});
test("DAP no-debug terminal launch and exit", async () => {
  const { Adapter } = require("../src/adapter");
  const msgs = [],
    task = {};
  let end;
  const api = {
    EventEmitter: class {
      fire(m) {
        msgs.push(m);
      }
      dispose() {}
    },
    tasks: {
      onDidEndTaskProcess(cb) {
        end = cb;
        return { dispose() {} };
      },
    },
  };
  const adapter = new Adapter(api, async (file) => {
    assert.equal(file, "test.flow");
    return task;
  });
  for (const [i, command] of ["initialize", "launch"].entries())
    await adapter.handleMessage({
      type: "request",
      seq: i + 1,
      command,
      arguments: { program: "test.flow", noDebug: true },
    });
  assert.equal(msgs.at(-1).success, true);
  end({ execution: task, exitCode: 0 });
  assert.deepEqual(
    msgs.filter((x) => x.event).map((x) => x.event),
    ["initialized", "exited", "terminated"],
  );
  adapter.dispose();
});
test(
  "VS Code IPC transport and missing compiler fallback",
  { timeout: 8000 },
  async (t) => {
    const { fork } = require("node:child_process");
    const {
      IPCMessageReader,
      IPCMessageWriter,
    } = require("vscode-jsonrpc/node");
    const child = fork(process.env.FLOW_TEST_SERVER || "dist/server.js", [
      "--node-ipc",
    ]);
    const conn = createMessageConnection(
      new IPCMessageReader(child),
      new IPCMessageWriter(child),
    );
    t.after(() => {
      conn.dispose();
      child.kill();
    });
    conn.listen();
    await conn.sendRequest("initialize", {
      processId: process.pid,
      capabilities: {},
      rootUri: null,
      initializationOptions: { compiler: "" },
    });
    await conn.sendNotification("initialized", {});
    const doc = {
      uri: "untitled:hello",
      languageId: "flow",
      text: "Say missing",
      version: 1,
    };
    const message = new Promise((resolve) =>
      conn.onNotification("textDocument/publishDiagnostics", resolve),
    );
    await conn.sendNotification("textDocument/didOpen", { textDocument: doc });
    assert.match(
      (await message).diagnostics[0].message,
      /Select Flow Compiler/,
    );
    const items = await conn.sendRequest("textDocument/completion", {
      textDocument: { uri: doc.uri },
      position: { line: 0, character: 0 },
    });
    assert.ok(items.some((x) => x.label === "Say"));
    await conn.sendRequest("shutdown");
    await conn.sendNotification("exit");
  },
);
test(
  "DAP stops at real statements, inspects frames, steps and exits",
  { timeout: 12000 },
  async (t) => {
    const { Adapter } = require("../src/adapter");
    const { EventEmitter, once } = require("node:events");
    const events = new EventEmitter();
    const replies = new Map();
    let output = "";
    const api = {
      EventEmitter: class {
        fire(m) {
          if (m.type === "response") replies.set(m.request_seq, m);
          else if (m.event === "output") output += m.body.output;
          else events.emit(m.event, m.body);
        }
        dispose() {}
      },
      tasks: {
        onDidEndTaskProcess() {
          return { dispose() {} };
        },
      },
    };
    const adapter = new Adapter(api, null, async () => ({
      compiler,
      collections: false,
    }));
    t.after(() => adapter.dispose());
    const program = path.resolve("../../examples/functions.flow");
    let seq = 0;
    async function send(command, args = {}) {
      await adapter.handleMessage({
        type: "request",
        seq: ++seq,
        command,
        arguments: args,
      });
      const reply = replies.get(seq);
      assert.ok(reply.success, reply.message);
      return reply.body;
    }
    async function stop(command, reason, line) {
      const stopped = once(events, "stopped");
      await send(command);
      assert.equal((await stopped)[0].reason, reason);
      const stack = (await send("stackTrace")).stackFrames;
      assert.equal(stack[0].line, line);
      return stack;
    }
    await send("initialize");
    await send("launch", { program, stopOnEntry: true });
    const updates = [];
    events.on("breakpoint", (e) => updates.push(e.breakpoint));
    const pending = await send("setBreakpoints", {
      source: { path: program },
      breakpoints: [
        { line: 6 },
        { line: 3 },
        { line: 4 },
        { line: 6, condition: "false" },
      ],
    });
    assert.ok(pending.breakpoints.every((x) => !x.verified));
    await stop("configurationDone", "entry", 9);
    assert.deepEqual(
      updates.map((x) => x.id),
      pending.breakpoints.map((x) => x.id),
    );
    assert.deepEqual(
      updates.map((x) => x.verified),
      [true, false, false, false],
    );
    assert.match(updates[1].message, /No executable/);
    const active = await send("setBreakpoints", {
      source: { path: program },
      breakpoints: [{ line: 6 }, { line: 99 }],
    });
    assert.deepEqual(
      active.breakpoints.map((x) => x.verified),
      [true, false],
    );
    const stack = await stop("stepIn", "step", 2);
    assert.deepEqual(
      stack.map((x) => x.name),
      ["greet", "program"],
    );
    const scope = (await send("scopes", { frameId: 1 })).scopes[0];
    const locals = (await send("variables", scope)).variables;
    assert.deepEqual(
      locals.map((x) => x.value),
      ['"Lucas"'],
    );
    await stop("stepOut", "step", 10);
    await stop("continue", "breakpoint", 6);
    await stop("next", "step", 11);
    const exit = once(events, "exited");
    await send("continue");
    assert.equal((await exit)[0].exitCode, 0);
    assert.equal(output, "Hello, Lucas\n59.97\n");
  },
);
