// Unit & integration tests for web/flow-web-runtime.js (zero dependencies)
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { FlowWebRuntime } from "./flow-web-runtime.js";

class MockCanvas2D {
  constructor() {
    this.ops = [];
    this.fillStyle = "";
    this.strokeStyle = "";
    this.lineWidth = 1;
    this.font = "";
  }
  clearRect(x, y, w, h) { this.ops.push({ op: "clearRect", x, y, w, h }); }
  fillRect(x, y, w, h) { this.ops.push({ op: "fillRect", x, y, w, h, fillStyle: this.fillStyle }); }
  beginPath() { this.ops.push({ op: "beginPath" }); }
  arc(x, y, r, s, e) { this.ops.push({ op: "arc", x, y, r, s, e }); }
  fill() { this.ops.push({ op: "fill", fillStyle: this.fillStyle }); }
  moveTo(x, y) { this.ops.push({ op: "moveTo", x, y }); }
  lineTo(x, y) { this.ops.push({ op: "lineTo", x, y }); }
  stroke() { this.ops.push({ op: "stroke", strokeStyle: this.strokeStyle, lineWidth: this.lineWidth }); }
  fillText(text, x, y) { this.ops.push({ op: "fillText", text, x, y, fillStyle: this.fillStyle, font: this.font }); }
}

class MockWebGL {
  constructor() {
    this.COLOR_BUFFER_BIT = 0x4000;
    this.ops = [];
  }
  clearColor(r, g, b, a) { this.ops.push({ op: "clearColor", r, g, b, a }); }
  clear(mask) { this.ops.push({ op: "clear", mask }); }
}

class MockElement {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.id = "";
    this.textContent = "";
    this.attributes = {};
    this.style = {};
    this.children = [];
    this.listeners = new Map();
    this.width = 320;
    this.height = 180;
    this.ctx2d = new MockCanvas2D();
    this.ctxGl = new MockWebGL();
  }
  setAttribute(k, v) { this.attributes[k] = String(v); }
  appendChild(child) { this.children.push(child); return child; }
  addEventListener(type, fn) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(fn);
  }
  trigger(type, ev = {}) {
    for (const fn of this.listeners.get(type) ?? []) fn(ev);
  }
  getContext(kind) {
    if (kind === "2d") return this.ctx2d;
    if (kind === "webgl" || kind === "webgl2") return this.ctxGl;
    return null;
  }
}

class MockDocument {
  constructor() {
    this.body = new MockElement("body");
    this.app = new MockElement("div");
    this.app.id = "app";
    this.body.appendChild(this.app);
  }
  createElement(tag) { return new MockElement(tag); }
  getElementById(id) {
    if (id === "app") return this.app;
    const walk = (node) => {
      if (node.id === id) return node;
      for (const c of node.children) {
        const hit = walk(c);
        if (hit) return hit;
      }
      return null;
    };
    return walk(this.body);
  }
}

// 1. Test DOM creation, mutation, and click/keydown event listeners
{
  const doc = new MockDocument();
  const actions = [];
  const rt = new FlowWebRuntime({
    document: doc,
    root: doc.app,
    onAction: (ev) => actions.push(ev),
  });

  rt.dispatchOutput([
    '{"op":"dom.create","id":"card","tag":"section","parent":"app"}',
    '{"op":"dom.create","id":"label","tag":"p","parent":"card","text":"Count: 0"}',
    '{"op":"dom.create","id":"btn","tag":"button","parent":"card","text":"+1"}',
    '{"op":"dom.on","id":"btn","event":"click","action":"inc"}',
    '{"op":"dom.on","id":"btn","event":"keydown","action":"key"}',
    '{"op":"dom.text","id":"label","text":"Count: 3"}',
  ].join("\n"));

  assert.equal(doc.getElementById("label").textContent, "Count: 3");
  doc.getElementById("btn").trigger("click");
  doc.getElementById("btn").trigger("keydown", { key: "ArrowUp" });
  assert.equal(actions.length, 2);
  assert.equal(actions[0].action, "inc");
  assert.equal(actions[1].key, "ArrowUp");
}

// 2. Test Canvas 2D, WebGL, and deterministic requestAnimationFrame loop
{
  const doc = new MockDocument();
  const rafQueue = [];
  const rafActions = [];
  const rt = new FlowWebRuntime({
    document: doc,
    root: doc.app,
    requestAnimationFrame: (cb) => {
      rafQueue.push(cb);
      return rafQueue.length;
    },
    cancelAnimationFrame: () => {},
    onAction: (ev) => rafActions.push(ev),
  });

  rt.dispatchCommand({ op: "dom.create", id: "game", tag: "canvas", parent: "app", attrs: { width: 320, height: 180 } });
  rt.dispatchCommand({ op: "canvas.clear", id: "game", color: "#090d16" });
  rt.dispatchCommand({ op: "canvas.rect", id: "game", x: 16, y: 64, w: 8, h: 48, color: "#38bdf8" });
  rt.dispatchCommand({ op: "canvas.circle", id: "game", x: 160, y: 90, r: 6, color: "#f8fafc" });
  rt.dispatchCommand({ op: "canvas.line", id: "game", x1: 160, y1: 0, x2: 160, y2: 180, color: "#334155", width: 2 });
  rt.dispatchCommand({ op: "canvas.text", id: "game", x: 12, y: 20, text: "Score: 1", color: "#e2e8f0", font: "14px monospace" });
  rt.dispatchCommand({ op: "webgl.clear", id: "game", r: 0.05, g: 0.1, b: 0.2, a: 1.0 });
  rt.dispatchCommand({ op: "loop.raf", fps: 60, frames: 3, action: "tick" });

  while (rafQueue.length > 0) {
    const fn = rafQueue.shift();
    fn(16);
  }

  const canvas = doc.getElementById("game");
  const ops2d = canvas.ctx2d.ops.map((o) => o.op);
  assert.ok(ops2d.includes("fillRect"));
  assert.ok(ops2d.includes("arc"));
  assert.ok(ops2d.includes("stroke"));
  assert.ok(ops2d.includes("fillText"));
  assert.equal(canvas.ctxGl.ops.length, 2);
  assert.equal(canvas.ctxGl.ops[0].op, "clearColor");
  assert.equal(rafActions.length, 3);
  assert.equal(rafActions[2].frame, 3);
}

// 3. End-to-end: if compiled Flow binary exists, compile examples/web_counter.flow
//    and examples/web_pong.flow to real WebAssembly and run them inside FlowWebRuntime!
const candidates = [
  resolve("target/debug", process.platform === "win32" ? "flow.exe" : "flow"),
  resolve("target/release", process.platform === "win32" ? "flow.exe" : "flow"),
];
const flowBin = candidates.find((p) => existsSync(p));
if (flowBin) {
  const dir = mkdtempSync(join(tmpdir(), "flow-web-wasm-"));
  try {
    for (const example of ["examples/web_counter.flow", "examples/web_pong.flow"]) {
      const wasmPath = join(dir, example.replace(/[/.]/g, "_") + ".wasm");
      const build = spawnSync(flowBin, ["wasm", example, "-o", wasmPath], { encoding: "utf8" });
      assert.equal(build.status, 0, build.stderr);

      const doc = new MockDocument();
      const rafQueue = [];
      const rt = new FlowWebRuntime({
        document: doc,
        root: doc.app,
        requestAnimationFrame: (cb) => { rafQueue.push(cb); return rafQueue.length; },
        cancelAnimationFrame: () => {},
      });
      const res = await rt.runWasmBytes(readFileSync(wasmPath));
      assert.equal(res.status, 0);
      assert.ok(res.commands.length >= 5, `expected >=5 commands from ${example}`);
      if (example.includes("counter")) {
        assert.equal(doc.getElementById("counter-value").textContent, "Count: 3");
      } else {
        const canvas = doc.getElementById("pong-canvas");
        assert.ok(canvas.ctx2d.ops.filter((o) => o.op === "fillRect").length >= 8);
        assert.ok(canvas.ctx2d.ops.filter((o) => o.op === "arc").length >= 4);
      }
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

console.log("Flow web runtime tests passed (DOM, events, Canvas2D, WebGL, rAF, Wasm).");
