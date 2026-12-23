// Standalone LSP over stdio or Node IPC. The compiler owns all analysis.
const {
  createConnection,
  TextDocuments,
  TextDocumentSyncKind,
  ResponseError,
  ErrorCodes,
} = require("vscode-languageserver/node");
const { TextDocument } = require("vscode-languageserver-textdocument");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs"),
  path = require("node:path");
const connection = createConnection();
const documents = new TextDocuments(TextDocument);
const cache = new Map(),
  timers = new Map();
let collections = false;
let compiler,
  phrases = [];
function invoke(args, input = "") {
  if (!compiler) return null;
  if (collections) args = ["--collections", ...args];
  const result = spawnSync(compiler, args, {
    input,
    encoding: "utf8",
    timeout: 5000,
    windowsHide: true,
    maxBuffer: 32 * 1024 * 1024,
  });
  return result.status === 0 ? result.stdout : null;
}
connection.onInitialize((params) => {
  collections = !!params.initializationOptions?.collections;
  compiler =
    params.initializationOptions?.compiler ??
    process.env.FLOW_COMPILER ??
    "flow";
  const registry =
    invoke(["--vocabulary"]) ||
    fs.readFileSync(path.join(__dirname, "fsv.tsv"), "utf8");
  for (const row of registry.trim().split(/\r?\n/).slice(1)) {
    const [op, preferred, aliases, grammar, operands, version] =
      row.split("\t");
    for (const word of [preferred, ...aliases.split("|")].filter(Boolean)) {
      const label = word[0].toUpperCase() + word.slice(1);
      const doc =
        "**" +
        label +
        "** · Flow " +
        version +
        "\n\n`" +
        grammar.replace("_", word) +
        "`\n\nOperands — " +
        operands +
        "\n\nPreferred form — " +
        preferred;
      phrases.push({
        label,
        word,
        doc,
        op,
        pattern: new RegExp(
          "\\b" + word.replaceAll(" ", "[ \\t]+") + "\\b",
          "gi",
        ),
      });
    }
  }
  phrases.sort((a, b) => b.word.length - a.word.length);
  return {
    capabilities: {
      textDocumentSync: TextDocumentSyncKind.Full,
      completionProvider: {},
      hoverProvider: true,
      definitionProvider: true,
      referencesProvider: true,
      renameProvider: { prepareProvider: true },
      documentFormattingProvider: true,
      foldingRangeProvider: true,
    },
  };
});
function inspect(text) {
  const rows = text.split(/\r?\n/),
    names = [],
    ops = new Map(),
    diagnostics = [];
  const output =
    Buffer.byteLength(text) > 8388608
      ? "E\t1\t1\t3008\tSource exceeds 8 MiB"
      : invoke(["--editor", String(Buffer.byteLength(text))], text);
  if (output === null)
    diagnostics.push({
      range: {
        start: { line: 0, character: 0 },
        end: { line: 0, character: 1 },
      },
      severity: 2,
      source: "Flow",
      message: "Select a compatible compiler with Flow: Select Flow Compiler.",
    });
  const positions = new Map();
  function position(line, col) {
    const s = rows[line] || "";
    if (!positions.has(line)) {
      const units = [s.startsWith("\ufeff") && line === 0 ? 1 : 0];
      for (const c of s.slice(units[0])) units.push(units.at(-1) + c.length);
      positions.set(line, units);
    }
    return { line, character: positions.get(line)[col - 1] ?? s.length };
  }
  for (const row of (output || "").split(/\r?\n/)) {
    if (!row) continue;
    const [tag, n, a, b, c, owner, name] = row.split("\t"),
      line = Number(n) - 1;
    if (tag === "L") ops.set(line, a);
    if (tag === "N")
      names.push({
        name,
        kind: c,
        scope: c === "variable" ? "local:" + owner : "function",
        range: { start: position(line, +a), end: position(line, +b) },
      });
    if (tag === "E")
      diagnostics.push({
        severity: 1,
        source: "Flow",
        code: "F" + b,
        message: c,
        range: { start: position(line, +a), end: position(line, +a + 1) },
      });
  }
  return { rows, names, ops, diagnostics };
}
function analyze(uri) {
  const doc = documents.get(uri);
  if (!doc) return null;
  if (cache.get(uri)?.version === doc.version) return cache.get(uri);
  const state = { ...inspect(doc.getText()), version: doc.version };
  cache.set(uri, state);
  connection.sendDiagnostics({
    uri,
    version: doc.version,
    diagnostics: state.diagnostics,
  });
  return state;
}
documents.onDidChangeContent(({ document: { uri } }) => {
  clearTimeout(timers.get(uri));
  timers.set(
    uri,
    setTimeout(() => {
      timers.delete(uri);
      analyze(uri);
    }, 180),
  );
});
documents.onDidClose(({ document: { uri } }) => {
  clearTimeout(timers.get(uri));
  timers.delete(uri);
  cache.delete(uri);
  connection.sendDiagnostics({ uri, diagnostics: [] });
});
const contains = (range, p) =>
  range.start.line === p.line &&
  range.start.character <= p.character &&
  p.character < range.end.character;
function selection({ textDocument: { uri }, position }) {
  const state = analyze(uri);
  const symbol = state?.names.find((x) => contains(x.range, position));
  const group = symbol
    ? state.names.filter(
        (x) => x.name === symbol.name && x.scope === symbol.scope,
      )
    : [];
  const def = group.find((x) => x.kind !== "call");
  return { uri, state, symbol, group, def };
}
connection.onCompletion(() =>
  phrases.map((x) => ({
    label: x.label,
    kind: 14,
    detail: x.op,
    documentation: { kind: "markdown", value: x.doc },
  })),
);
connection.onHover((p) => {
  const { state, symbol } = selection(p);
  if (symbol)
    return {
      contents: {
        kind: "plaintext",
        value:
          (symbol.scope === "function" ? "Function or procedure" : "Variable") +
          " · " +
          symbol.name,
      },
      range: symbol.range,
    };
  const line = state?.rows[p.position.line] || "";
  const i = p.position.character;
  const code = line.replace(/"(?:\\.|[^"\\])*"?|#.*/g, (s) =>
    " ".repeat(s.length),
  );
  for (const x of phrases) {
    for (const m of code.matchAll(x.pattern)) {
      if (m.index <= i && i < m.index + m[0].length)
        return { contents: { kind: "markdown", value: x.doc } };
    }
  }
  return null;
});
connection.onDefinition((p) => {
  const { uri, def } = selection(p);
  return def ? { uri, range: def.range } : null;
});
connection.onReferences((p) => {
  const { uri, def, group } = selection(p);
  return group
    .filter((x) => p.context.includeDeclaration || x !== def)
    .map((x) => ({ uri, range: x.range }));
});
connection.onPrepareRename((p) => selection(p).symbol?.range || null);
connection.onRenameRequest((p) => {
  const { uri, state, group, symbol } = selection(p);
  const fail = (message) => {
    throw new ResponseError(ErrorCodes.InvalidParams, message);
  };
  if (!symbol || state.diagnostics.length)
    fail("Resolve compiler errors before renaming.");
  if (!/^[a-z][a-z0-9]*(?: [a-z][a-z0-9]*)*$/i.test(p.newName))
    fail("Use ASCII words separated by spaces.");
  const name = p.newName.toLowerCase();
  if (
    state.names.some(
      (x) =>
        x.scope === symbol.scope && x.name === name && x.name !== symbol.name,
    )
  )
    fail("That name is already in use.");
  const edits = group.map((x) => ({ range: x.range, newText: p.newName }));
  const selected = new Set(group);
  const after = inspect(TextDocument.applyEdits(documents.get(uri), edits));
  if (
    after.diagnostics.length ||
    after.names.length !== state.names.length ||
    after.names.some(
      (x, i) =>
        x.name !== (selected.has(state.names[i]) ? name : state.names[i].name),
    )
  )
    fail("The compiler rejected this name.");
  return { changes: { [uri]: edits } };
});
const opens = new Set(["define", "if", "repeat", "while"]),
  closes = new Set(["enddef", "endif", "endrepeat", "endwhile"]);
connection.onFoldingRanges(({ textDocument: { uri } }) => {
  const stack = [],
    folds = [];
  for (const [line, op] of analyze(uri).ops) {
    if (opens.has(op)) stack.push(line);
    if (closes.has(op) && stack.length) {
      const startLine = stack.pop();
      if (line > startLine + 1) folds.push({ startLine, endLine: line - 1 });
    }
  }
  return folds;
});
connection.onDocumentFormatting(({ textDocument: { uri }, options }) => {
  const { rows, diagnostics } = analyze(uri);
  if (diagnostics.length) return [];
  const text = documents.get(uri).getText();
  const width = options.insertSpaces
    ? Math.max(1, Math.min(options.tabSize, 16))
    : 0;
  const output = invoke(
    ["--format-stdin", String(Buffer.byteLength(text)), String(width)],
    text,
  );
  if (output === null) return [];
  const formatted = output.split(/\r?\n/);
  if (formatted.length !== rows.length) return [];
  const edits = [];
  rows.forEach((row, line) => {
    const replacement = formatted[line];
    if (replacement === row) return;
    const indentationOnly = row.trimStart() === replacement.trimStart();
    const end = indentationOnly
      ? row.length - row.trimStart().length
      : row.length;
    const newText = indentationOnly
      ? replacement.slice(
          0,
          replacement.length - replacement.trimStart().length,
        )
      : replacement;
    edits.push({
      range: { start: { line, character: 0 }, end: { line, character: end } },
      newText,
    });
  });
  return edits;
});
documents.listen(connection);
connection.listen();
