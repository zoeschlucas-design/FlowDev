// Launch-only DAP session. The runtime has no paused execution state yet.
class Adapter {
  constructor(api, launch) {
    this.launch = launch;
    this.events = new api.EventEmitter();
    this.onDidSendMessage = this.events.event;
    this.seq = 0;
    this.listener = api.tasks.onDidEndTaskProcess(({ execution, exitCode }) => {
      if (execution !== this.task) return;
      this.task = null;
      this.event("exited", { exitCode: exitCode ?? 1 });
      this.event("terminated");
    });
  }
  event(event, body) {
    this.events.fire({ seq: ++this.seq, type: "event", event, body });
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
          this.task = await this.launch(args.program);
          respond();
          break;
        case "configurationDone":
          respond();
          break;
        case "setBreakpoints":
          respond({
            breakpoints: (args.breakpoints || []).map(() => ({
              verified: false,
              message: "Flow supports launch only.",
            })),
          });
          break;
        case "threads":
          respond({ threads: [] });
          break;
        case "terminate":
        case "disconnect":
          this.task?.terminate();
          respond();
          if (!this.task) this.event("terminated");
          break;
        default:
          respond(undefined, "Unsupported Flow debugger operation.");
      }
    } catch (e) {
      respond(undefined, e.message);
      this.event("terminated");
    }
  }
  dispose() {
    this.listener.dispose();
    this.events.dispose();
  }
}
module.exports = { Adapter };
