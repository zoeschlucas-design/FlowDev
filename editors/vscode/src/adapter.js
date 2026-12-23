const path = require("node:path");
const { createInterface } = require("node:readline");
const { spawn } = require("node:child_process");
class Adapter {
  constructor(api, launch, prepare) {
    this.api = api;
    this.launch = launch;
    this.prepare = prepare;
    this.events = new api.EventEmitter();
    this.onDidSendMessage = this.events.event;
    this.seq = 0;
    this.frames = [];
    this.points = new Map();
    this.nextPoint = 1;
    this.listener = api.tasks.onDidEndTaskProcess(({ execution, exitCode }) => {
      if (this.task && execution === this.task) this.finish(exitCode);
    });
  }
  event(event, body) {
    this.events.fire({ seq: ++this.seq, type: "event", event, body });
  }
  finish(code) {
    if (this.ended) return;
    this.ended = true;
    this.event("exited", { exitCode: code ?? 1 });
    this.event("terminated");
  }
  resume(mode) {
    if (!this.paused) throw Error("Flow is not paused.");
    const points = (this.points.get(this.program) || [])
      .filter((x) => this.describe(this.program, x).verified)
      .map((x) => x.line);
    this.paused = false;
    this.frames = [];
    this.proc.stdin.write([mode, ...points].join(" ") + "\n");
  }
  describe(source, point) {
    const { id, line } = point;
    let message;
    if (!point.valid)
      message = "Choose a positive line without a condition or log message.";
    else if (this.program && source !== this.program)
      message = "Only the launched file is available.";
    else if (!this.lines) message = "Waiting for executable lines from Flow.";
    else if (!this.lines.has(line))
      message = "No executable statement starts on this line.";
    return { id, line, verified: !message, message };
  }
  async read(line) {
    const [kind, a, b, c] = line.split("\t");
    if (kind === "@lines") {
      this.lines = new Set(a ? a.split(" ").map(Number) : []);
      for (const [source, points] of this.points)
        for (const point of points)
          this.event("breakpoint", {
            reason: "changed",
            breakpoint: this.describe(source, point),
          });
    } else if (kind === "@frame") {
      this.frames.push({
        name: a,
        line: Number(b),
        column: Number(c),
        id: this.frames.length + 1,
        source: { path: this.program, name: path.basename(this.program) },
        locals: [],
      });
    } else if (kind === "@local" && this.frames.length) {
      this.frames
        .at(-1)
        .locals.push({ name: a, type: b, value: c, variablesReference: 0 });
    } else if (kind === "@stop") {
      this.paused = true;
      let reason = a;
      if (reason === "entry" && !this.stopOnEntry) {
        if (
          !this.points
            .get(this.program)
            ?.some((x) => x.valid && x.line === this.frames[0].line)
        )
          return this.resume("go");
        reason = "breakpoint";
      }
      this.event("stopped", { reason, threadId: 1, allThreadsStopped: true });
    } else if (kind === "@input") {
      const answer = await this.api.window.showInputBox({
        prompt: "Flow input",
        ignoreFocusOut: true,
      });
      if (answer === undefined) this.proc.stdin.end();
      else this.proc.stdin.write(answer + "\n");
    } else this.event("output", { category: "stderr", output: line + "\n" });
  }
  start() {
    if (this.started || !this.ready || !this.configured || this.ended) return;
    this.started = true;
    const { compiler, collections } = this.ready;
    const proc = (this.proc = spawn(
      compiler,
      [...(collections ? ["--collections"] : []), "debug", this.program],
      { cwd: path.dirname(this.program), windowsHide: true },
    ));
    proc.stdout.setEncoding("utf8");
    proc.stdout.on("data", (output) =>
      this.event("output", { category: "stdout", output }),
    );
    const errors = createInterface({ input: proc.stderr, crlfDelay: Infinity });
    errors.on("line", (line) => this.read(line).catch((e) => this.fail(e)));
    proc.on("error", (e) => this.fail(e));
    proc.stdin.on("error", (e) => {
      if (!this.ended && e.code !== "EPIPE") this.fail(e);
    });
    proc.on("close", (code) => this.finish(code));
  }
  fail(error) {
    this.event("output", { category: "stderr", output: error.message + "\n" });
    this.proc?.kill();
    this.finish(1);
  }
  async handleMessage(request) {
    if (request.type !== "request") return;
    const args = request.arguments || {};
    const respond = (body, message) =>
      this.events.fire({
        seq: ++this.seq,
        type: "response",
        request_seq: request.seq,
        command: request.command,
        success: !message,
        body,
        message,
      });
    try {
      switch (request.command) {
        case "initialize":
          respond({
            supportsConfigurationDoneRequest: true,
            supportsTerminateRequest: true,
          });
          this.event("initialized");
          break;
        case "launch":
          if (args.noDebug) {
            this.task = await this.launch(args.program);
            respond();
            break;
          }
          this.program = path.resolve(args.program);
          this.stopOnEntry = !!args.stopOnEntry;
          this.ready = await this.prepare(this.program);
          respond();
          this.start();
          break;
        case "configurationDone":
          this.configured = true;
          respond();
          this.start();
          break;
        case "setBreakpoints": {
          const source = path.resolve(args.source.path);
          const requested = args.breakpoints || [];
          const points = requested.map((x) => ({
            id: this.nextPoint++,
            line: x.line,
            valid:
              Number.isSafeInteger(x.line) &&
              x.line > 0 &&
              !x.condition &&
              !x.hitCondition &&
              !x.logMessage,
          }));
          this.points.set(source, points);
          respond({ breakpoints: points.map((x) => this.describe(source, x)) });
          break;
        }
        case "threads":
          respond({ threads: [{ id: 1, name: "Flow" }] });
          break;
        case "stackTrace": {
          const start = args.startFrame || 0;
          const stackFrames = this.frames
            .slice(start, args.levels ? start + args.levels : undefined)
            .map(({ id, line, column, name, source }) => ({
              id,
              line,
              column,
              name,
              source,
            }));
          respond({ stackFrames, totalFrames: this.frames.length });
          break;
        }
        case "scopes":
          respond({
            scopes: [
              {
                name: "Locals",
                variablesReference: args.frameId,
                expensive: false,
              },
            ],
          });
          break;
        case "variables":
          respond({
            variables: this.frames[args.variablesReference - 1]?.locals || [],
          });
          break;
        case "continue":
        case "next":
        case "stepIn":
        case "stepOut":
          this.resume(
            { continue: "go", next: "next", stepIn: "step", stepOut: "out" }[
              request.command
            ],
          );
          respond(
            request.command === "continue"
              ? { allThreadsContinued: true }
              : undefined,
          );
          break;
        case "terminate":
        case "disconnect":
          this.task?.terminate();
          this.proc?.kill();
          respond();
          this.finish(0);
          break;
        default:
          respond(undefined, "Unsupported Flow debugger operation.");
      }
    } catch (e) {
      respond(undefined, e.message);
      if (request.command === "launch") this.finish(1);
    }
  }
  dispose() {
    this.proc?.kill();
    this.listener.dispose();
    this.events.dispose();
  }
}
module.exports = { Adapter };
