// Flow Web App & Browser Game Runtime (zero dependencies)
// Bridges Flow Wasm modules (or Flow stdout JSON-lines streams) to real DOM
// elements, click/keyboard event listeners, HTML5 Canvas 2D, WebGL, and
// requestAnimationFrame render loops.

export class FlowWebRuntime {
  constructor(options = {}) {
    this.document = options.document ?? globalThis.document;
    this.root = options.root ?? this.document?.getElementById?.("app") ?? null;
    this.raf =
      options.requestAnimationFrame ??
      globalThis.requestAnimationFrame?.bind(globalThis) ??
      ((cb) => setTimeout(() => cb(Date.now()), 16));
    this.cancelRaf =
      options.cancelAnimationFrame ??
      globalThis.cancelAnimationFrame?.bind(globalThis) ??
      ((id) => clearTimeout(id));
    this.onAction = options.onAction ?? (() => {});

    this.elements = new Map();
    if (this.root && this.root.id) {
      this.elements.set(this.root.id, this.root);
    }
    this.listeners = [];
    this.events = [];
    this.rafId = null;
    this.rafFramesRun = 0;
    this.commandCount = 0;
  }

  getElement(id) {
    if (this.elements.has(id)) {
      return this.elements.get(id);
    }
    const found = this.document?.getElementById?.(id) ?? null;
    if (found) {
      this.elements.set(id, found);
    }
    return found;
  }

  getCanvas2D(id) {
    const el = this.getElement(id);
    if (!el || typeof el.getContext !== "function") {
      throw new Error(`Canvas element '${id}' not found`);
    }
    const ctx = el.getContext("2d");
    if (!ctx) {
      throw new Error(`2D context unavailable for '${id}'`);
    }
    return { el, ctx };
  }

  getWebGL(id) {
    const el = this.getElement(id);
    if (!el || typeof el.getContext !== "function") {
      throw new Error(`WebGL canvas element '${id}' not found`);
    }
    const gl = el.getContext("webgl2") ?? el.getContext("webgl");
    if (!gl) {
      throw new Error(`WebGL context unavailable for '${id}'`);
    }
    return { el, gl };
  }

  dispatchCommand(cmd) {
    if (!cmd || typeof cmd !== "object" || typeof cmd.op !== "string") {
      throw new Error("Invalid Flow web command: expected object with string 'op'");
    }
    this.commandCount++;

    switch (cmd.op) {
      case "dom.create": {
        const tag = cmd.tag || "div";
        const el = this.document.createElement(tag);
        if (cmd.id) {
          el.id = cmd.id;
          this.elements.set(cmd.id, el);
        }
        if (cmd.attrs && typeof cmd.attrs === "object") {
          for (const [k, v] of Object.entries(cmd.attrs)) {
            if (typeof el.setAttribute === "function") {
              el.setAttribute(k, String(v));
            }
            if (k === "width" || k === "height") {
              el[k] = Number(v);
            }
          }
        }
        if (cmd.style && typeof cmd.style === "object" && el.style) {
          for (const [k, v] of Object.entries(cmd.style)) {
            el.style[k] = String(v);
          }
        }
        if (typeof cmd.text === "string") {
          el.textContent = cmd.text;
        }
        const parent =
          (cmd.parent ? this.getElement(cmd.parent) : null) ??
          this.root ??
          this.document?.body ??
          null;
        if (parent && typeof parent.appendChild === "function") {
          parent.appendChild(el);
        }
        return el;
      }

      case "dom.text": {
        const el = this.getElement(cmd.id);
        if (!el) {
          throw new Error(`dom.text: element '${cmd.id}' not found`);
        }
        el.textContent = String(cmd.text ?? "");
        return el;
      }

      case "dom.attr": {
        const el = this.getElement(cmd.id);
        if (!el) {
          throw new Error(`dom.attr: element '${cmd.id}' not found`);
        }
        if (typeof el.setAttribute === "function") {
          el.setAttribute(String(cmd.name), String(cmd.value ?? ""));
        }
        return el;
      }

      case "dom.on": {
        const el = this.getElement(cmd.id);
        if (!el || typeof el.addEventListener !== "function") {
          throw new Error(`dom.on: element '${cmd.id}' not found or missing addEventListener`);
        }
        const eventType = String(cmd.event || "click");
        const action = String(cmd.action || eventType);
        const handler = (ev) => {
          const record = {
            id: cmd.id,
            event: eventType,
            action,
            key: ev?.key ?? null,
          };
          this.events.push(record);
          this.onAction(record, this);
        };
        el.addEventListener(eventType, handler);
        this.listeners.push({ id: cmd.id, event: eventType, action, handler });
        return handler;
      }

      case "canvas.clear": {
        const { el, ctx } = this.getCanvas2D(cmd.id);
        const w = Number(cmd.w ?? el.width ?? 320);
        const h = Number(cmd.h ?? el.height ?? 180);
        if (cmd.color) {
          ctx.fillStyle = String(cmd.color);
          ctx.fillRect(0, 0, w, h);
        } else {
          ctx.clearRect(0, 0, w, h);
        }
        return true;
      }

      case "canvas.rect": {
        const { ctx } = this.getCanvas2D(cmd.id);
        ctx.fillStyle = String(cmd.color ?? "#ffffff");
        ctx.fillRect(Number(cmd.x), Number(cmd.y), Number(cmd.w), Number(cmd.h));
        return true;
      }

      case "canvas.circle": {
        const { ctx } = this.getCanvas2D(cmd.id);
        ctx.fillStyle = String(cmd.color ?? "#ffffff");
        ctx.beginPath();
        ctx.arc(Number(cmd.x), Number(cmd.y), Number(cmd.r), 0, Math.PI * 2);
        ctx.fill();
        return true;
      }

      case "canvas.line": {
        const { ctx } = this.getCanvas2D(cmd.id);
        ctx.strokeStyle = String(cmd.color ?? "#ffffff");
        ctx.lineWidth = Number(cmd.width ?? 1);
        ctx.beginPath();
        ctx.moveTo(Number(cmd.x1), Number(cmd.y1));
        ctx.lineTo(Number(cmd.x2), Number(cmd.y2));
        ctx.stroke();
        return true;
      }

      case "canvas.text": {
        const { ctx } = this.getCanvas2D(cmd.id);
        if (cmd.font) {
          ctx.font = String(cmd.font);
        }
        ctx.fillStyle = String(cmd.color ?? "#ffffff");
        ctx.fillText(String(cmd.text ?? ""), Number(cmd.x), Number(cmd.y));
        return true;
      }

      case "webgl.clear": {
        const { gl } = this.getWebGL(cmd.id);
        gl.clearColor(
          Number(cmd.r ?? 0),
          Number(cmd.g ?? 0),
          Number(cmd.b ?? 0),
          Number(cmd.a ?? 1),
        );
        gl.clear(gl.COLOR_BUFFER_BIT ?? 0x4000);
        return true;
      }

      case "loop.raf": {
        this.stopLoop();
        const maxFrames = Number(cmd.frames ?? 0);
        const action = String(cmd.action ?? "tick");
        const step = (ts) => {
          this.rafFramesRun++;
          this.onAction({ event: "raf", action, frame: this.rafFramesRun, timestamp: ts }, this);
          if (maxFrames === 0 || this.rafFramesRun < maxFrames) {
            this.rafId = this.raf(step);
          } else {
            this.rafId = null;
          }
        };
        this.rafId = this.raf(step);
        return this.rafId;
      }

      default:
        throw new Error(`Unknown Flow web command op '${cmd.op}'`);
    }
  }

  dispatchOutput(stdoutText) {
    const dispatched = [];
    for (const rawLine of String(stdoutText).split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line || !line.startsWith("{")) {
        continue;
      }
      const cmd = JSON.parse(line);
      this.dispatchCommand(cmd);
      dispatched.push(cmd);
    }
    return dispatched;
  }

  async runWasmBytes(wasmBytes) {
    const mod = new WebAssembly.Module(wasmBytes);
    const instance = new WebAssembly.Instance(mod);
    const exports = instance.exports;
    const status = exports.run();
    if (status !== 0) {
      throw new Error(`Flow Wasm exited with status F${status}`);
    }
    const len = typeof exports.length === "object" ? exports.length.value : Number(exports.length);
    const bytes = new Uint8Array(exports.memory.buffer, 0, len);
    const stdout = new TextDecoder("utf-8").decode(bytes);
    const commands = this.dispatchOutput(stdout);
    return { status, stdout, commands };
  }

  stopLoop() {
    if (this.rafId !== null) {
      this.cancelRaf(this.rafId);
      this.rafId = null;
    }
  }
}
