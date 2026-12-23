mod debug;
use super::*;
use std::collections::BTreeMap;
use std::io::{BufRead, Read};
use std::net::TcpStream;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(super) type Frame = HashMap<String, Value>;

enum Signal {
    Next,
    Break,
    Continue,
    Return(Value),
}

pub(super) enum Stop {
    Halt,
    Fault(Error),
    Raised {
        pos: Pos,
        code: Arc<str>,
        message: Arc<str>,
    },
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Fault(e)
    }
}

impl Stop {
    fn into_error(self) -> Option<Error> {
        match self {
            Stop::Halt => None,
            Stop::Fault(e) => Some(e),
            Stop::Raised { pos, code, message } => {
                Some(pos.err(3011, format!("[{code}] {message}")))
            }
        }
    }
}

type Run<T> = Result<T, Stop>;

struct SharedProgram {
    defs: HashMap<String, Def>,
    records: HashMap<String, RecordDef>,
}

struct RuntimeState {
    capabilities: net_http::Capabilities,
    next_id: AtomicI64,
    channels: Mutex<HashMap<i64, concurrency::Channel<String>>>,
    http_servers: Mutex<HashMap<i64, Arc<net_http::HttpServer>>>,
    http_requests: Mutex<HashMap<i64, (net_http::HttpRequest, TcpStream)>>,
    tasks: Mutex<HashMap<i64, concurrency::TaskHandle<Result<String, String>>>>,
}

impl RuntimeState {
    fn new(capabilities: net_http::Capabilities) -> Self {
        Self {
            capabilities,
            next_id: AtomicI64::new(1),
            channels: Mutex::new(HashMap::new()),
            http_servers: Mutex::new(HashMap::new()),
            http_requests: Mutex::new(HashMap::new()),
            tasks: Mutex::new(HashMap::new()),
        }
    }
    fn alloc_id(&self) -> i64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }
}

pub(super) struct Vm<'a> {
    defs: &'a HashMap<String, Def>,
    records: &'a HashMap<String, RecordDef>,
    state: Arc<RuntimeState>,
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
    debug: Option<debug::Debugger>,
    cancelled: Option<&'a std::sync::atomic::AtomicBool>,
    steps: u64,
    calls: usize,
    depth: usize,
    output_left: usize,
    text_left: usize,
    elements_left: usize,
}

impl Vm<'_> {
    fn charge_items(&mut self, p: Pos, n: usize) -> Run<()> {
        self.elements_left = self
            .elements_left
            .checked_sub(n)
            .ok_or_else(|| p.err(3008, "List allocation budget exhausted"))?;
        Ok(())
    }
    fn tick(&mut self, p: Pos) -> Run<()> {
        if self.steps & 255 == 0
            && self
                .cancelled
                .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(Stop::Halt);
        }
        self.steps = self
            .steps
            .checked_sub(1)
            .ok_or_else(|| p.err(3008, "Step budget exhausted"))?;
        if self.depth >= 256 {
            return Err(p.err(3008, "Evaluation stack limit reached").into());
        }
        Ok(())
    }
    fn charge_text(&mut self, p: Pos, len: usize) -> Run<()> {
        self.text_left = self
            .text_left
            .checked_sub(len)
            .ok_or_else(|| p.err(3008, "Cumulative text allocation exceeds 64 MiB"))?;
        Ok(())
    }
    fn write(&mut self, p: Pos, s: &str) -> Run<()> {
        self.output_left = self
            .output_left
            .checked_sub(s.len() + 1)
            .ok_or_else(|| p.err(3008, "Output exceeds 4 MiB"))?;
        writeln!(self.output, "{s}")
            .and_then(|_| self.output.flush())
            .map_err(|_| p.err(3008, "Output unavailable"))?;
        Ok(())
    }
    fn ask(&mut self, p: Pos, prompt: &str, t: &Ty) -> Run<Value> {
        self.write(p, prompt)?;
        if self.debug.is_some() {
            eprintln!("@input")
        }
        let mut line = String::new();
        let n = (&mut *self.input)
            .take(1048579)
            .read_line(&mut line)
            .map_err(|_| p.err(3006, "Cannot read a UTF-8 answer"))?;
        if n == 0 {
            return Err(p.err(3007, "Input ended before the answer").into());
        }
        if line.ends_with('\n') {
            line.pop();
            if line.ends_with('\r') {
                line.pop();
            }
        }
        if line.len() > 1048576 {
            return Err(p.err(3008, "Input exceeds 1 MiB").into());
        }
        if *t == Ty::Text {
            self.charge_text(p, line.len())?;
            return Ok(Value::Text(line.into()));
        }
        let s = line.trim_matches([' ', '\t']);
        if *t == Ty::Boolean {
            if s.eq_ignore_ascii_case("true") {
                return Ok(Value::Boolean(true));
            }
            if s.eq_ignore_ascii_case("false") {
                return Ok(Value::Boolean(false));
            }
        } else if let Ok(v) = number(s, p).and_then(|x| x.widen(t, p)) {
            if v.ty() == *t {
                return Ok(v);
            }
        }
        Err(p.err(3006, format!("Expected a valid {t:?} answer")).into())
    }
    fn call(&mut self, p: Pos, n: &str, args: &[Expr], env: &Frame) -> Run<Value> {
        if self.calls >= 64 {
            return Err(p.err(3008, "Call limit of 64 reached").into());
        }
        if !self.defs.contains_key(n) {
            return self.call_builtin(p, n, args, env);
        }
        let d = &self.defs[n];
        let mut local = Frame::new();
        for ((name, ty), arg) in d.params.iter().zip(args) {
            local.insert(name.clone(), self.eval(arg, env)?.widen(ty, arg.p)?);
        }
        if let Some(debug) = &mut self.debug {
            debug.enter(n, p, env)
        }
        self.calls += 1;
        let res = self.block(&d.body, &mut local);
        self.calls -= 1;
        if let Some(debug) = &mut self.debug {
            debug.leave()
        }
        let signal = res?;
        match (signal, &d.result) {
            (Signal::Return(v), Some(t)) => Ok(v.widen(t, p)?),
            _ => Ok(Value::Nothing),
        }
    }
    fn raise_err(p: Pos, code: &str, message: impl Into<String>) -> Stop {
        Stop::Raised {
            pos: p,
            code: Arc::from(code),
            message: Arc::from(message.into()),
        }
    }
    fn require_net_cap(&self, p: Pos) -> Run<()> {
        if self.state.capabilities.net {
            Ok(())
        } else {
            Err(p
                .err(5001, "Network capability denied (pass --net to enable)")
                .into())
        }
    }
    fn require_concurrency_cap(&self, p: Pos) -> Run<()> {
        if self.state.capabilities.concurrency {
            Ok(())
        } else {
            Err(p
                .err(
                    5002,
                    "Concurrency capability denied (pass --concurrency to enable)",
                )
                .into())
        }
    }
    fn eval_text_arg(&mut self, arg: &Expr, env: &Frame) -> Run<String> {
        match self.eval(arg, env)? {
            Value::Text(s) => Ok(s.to_string()),
            other => Ok(other.display()),
        }
    }
    fn eval_whole_arg(&mut self, arg: &Expr, env: &Frame) -> Run<i64> {
        match self.eval(arg, env)? {
            Value::Whole(n) => Ok(n),
            _ => unreachable!(),
        }
    }
    fn response_to_json(resp: &net_http::HttpResponse) -> String {
        let mut hdrs = BTreeMap::new();
        for (k, v) in &resp.headers {
            hdrs.insert(k.clone(), json::JsonValue::String(v.clone()));
        }
        let mut obj = BTreeMap::new();
        obj.insert(
            "status".to_string(),
            json::JsonValue::Number(resp.status as f64),
        );
        obj.insert("headers".to_string(), json::JsonValue::Object(hdrs));
        obj.insert(
            "body".to_string(),
            json::JsonValue::String(resp.body_text()),
        );
        json::format_json(&json::JsonValue::Object(obj))
    }
    fn request_to_json(req: &net_http::HttpRequest) -> String {
        let mut hdrs = BTreeMap::new();
        for (k, v) in &req.headers {
            hdrs.insert(k.clone(), json::JsonValue::String(v.clone()));
        }
        let mut obj = BTreeMap::new();
        obj.insert(
            "method".to_string(),
            json::JsonValue::String(req.method.clone()),
        );
        obj.insert(
            "path".to_string(),
            json::JsonValue::String(req.path.clone()),
        );
        obj.insert(
            "query".to_string(),
            json::JsonValue::String(req.query.clone()),
        );
        obj.insert("headers".to_string(), json::JsonValue::Object(hdrs));
        obj.insert("body".to_string(), json::JsonValue::String(req.body_text()));
        json::format_json(&json::JsonValue::Object(obj))
    }
    fn call_builtin(&mut self, p: Pos, n: &str, args: &[Expr], env: &Frame) -> Run<Value> {
        match n {
            "json parse" => {
                let raw = self.eval_text_arg(&args[0], env)?;
                let parsed = json::parse_json(&raw)
                    .map_err(|e| Self::raise_err(p, "JSON_ERROR", e.to_string()))?;
                let out = json::format_json(&parsed);
                self.charge_text(p, out.len())?;
                Ok(Value::Text(Arc::from(out)))
            }
            "json format" => {
                let val = self.eval(&args[0], env)?;
                let jv =
                    json::value_to_json(&val).map_err(|e| Self::raise_err(p, "JSON_ERROR", e))?;
                let out = json::format_json(&jv);
                self.charge_text(p, out.len())?;
                Ok(Value::Text(Arc::from(out)))
            }
            "json get" => {
                let raw = self.eval_text_arg(&args[0], env)?;
                let path = self.eval_text_arg(&args[1], env)?;
                let out = json::json_get_str(&raw, &path)
                    .map_err(|e| Self::raise_err(p, "JSON_ERROR", e.to_string()))?;
                self.charge_text(p, out.len())?;
                Ok(Value::Text(Arc::from(out)))
            }
            "json valid" => {
                let raw = self.eval_text_arg(&args[0], env)?;
                Ok(Value::Boolean(json::parse_json(&raw).is_ok()))
            }
            "http get" => {
                self.require_net_cap(p)?;
                let url = self.eval_text_arg(&args[0], env)?;
                let client = net_http::HttpClient::new(self.state.capabilities)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let resp = client
                    .get(&url)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let body = resp.body_text();
                self.charge_text(p, body.len())?;
                Ok(Value::Text(Arc::from(body)))
            }
            "http get status" => {
                self.require_net_cap(p)?;
                let url = self.eval_text_arg(&args[0], env)?;
                let client = net_http::HttpClient::new(self.state.capabilities)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let resp = client
                    .get(&url)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                Ok(Value::Whole(resp.status as i64))
            }
            "http post" => {
                self.require_net_cap(p)?;
                let url = self.eval_text_arg(&args[0], env)?;
                let body = self.eval_text_arg(&args[1], env)?;
                let trimmed = body.trim_start();
                let ct = if trimmed.starts_with('{') || trimmed.starts_with('[') {
                    "application/json; charset=utf-8"
                } else {
                    "text/plain; charset=utf-8"
                };
                let client = net_http::HttpClient::new(self.state.capabilities)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let resp = client
                    .post(&url, body.as_bytes(), ct)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let out = Self::response_to_json(&resp);
                self.charge_text(p, out.len())?;
                Ok(Value::Text(Arc::from(out)))
            }
            "http request" => {
                self.require_net_cap(p)?;
                let method = self.eval_text_arg(&args[0], env)?;
                let url = self.eval_text_arg(&args[1], env)?;
                let body = self.eval_text_arg(&args[2], env)?;
                let mut headers = BTreeMap::new();
                if !body.is_empty() {
                    let trimmed = body.trim_start();
                    let ct = if trimmed.starts_with('{') || trimmed.starts_with('[') {
                        "application/json; charset=utf-8"
                    } else {
                        "text/plain; charset=utf-8"
                    };
                    headers.insert("content-type".to_string(), ct.to_string());
                }
                let client = net_http::HttpClient::new(self.state.capabilities)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let resp = client
                    .request(&method, &url, &headers, body.as_bytes())
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let out = Self::response_to_json(&resp);
                self.charge_text(p, out.len())?;
                Ok(Value::Text(Arc::from(out)))
            }
            "http listen" => {
                self.require_net_cap(p)?;
                let addr = self.eval_text_arg(&args[0], env)?;
                let server = net_http::HttpServer::bind(&addr, self.state.capabilities)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let id = self.state.alloc_id();
                self.state
                    .http_servers
                    .lock()
                    .unwrap()
                    .insert(id, Arc::new(server));
                Ok(Value::Whole(id))
            }
            "http server port" => {
                self.require_net_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                let server = self
                    .state
                    .http_servers
                    .lock()
                    .unwrap()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        Self::raise_err(p, "NET_ERROR", format!("Unknown HTTP server handle {id}"))
                    })?;
                let port = server
                    .port()
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                Ok(Value::Whole(port as i64))
            }
            "http accept" => {
                self.require_net_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                let timeout_ms = self.eval_whole_arg(&args[1], env)?;
                let server = self
                    .state
                    .http_servers
                    .lock()
                    .unwrap()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        Self::raise_err(p, "NET_ERROR", format!("Unknown HTTP server handle {id}"))
                    })?;
                let timeout = if timeout_ms > 0 {
                    Some(Duration::from_millis(timeout_ms as u64))
                } else {
                    Some(Duration::from_secs(5))
                };
                let (req, stream) = server
                    .accept_raw(timeout)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                let req_id = self.state.alloc_id();
                self.state
                    .http_requests
                    .lock()
                    .unwrap()
                    .insert(req_id, (req, stream));
                Ok(Value::Whole(req_id))
            }
            "http request info" => {
                self.require_net_cap(p)?;
                let req_id = self.eval_whole_arg(&args[0], env)?;
                let guard = self.state.http_requests.lock().unwrap();
                let (req, _) = guard.get(&req_id).ok_or_else(|| {
                    Self::raise_err(
                        p,
                        "NET_ERROR",
                        format!("Unknown HTTP request handle {req_id}"),
                    )
                })?;
                let out = Self::request_to_json(req);
                drop(guard);
                self.charge_text(p, out.len())?;
                Ok(Value::Text(Arc::from(out)))
            }
            "http respond" => {
                self.require_net_cap(p)?;
                let req_id = self.eval_whole_arg(&args[0], env)?;
                let status = self.eval_whole_arg(&args[1], env)?;
                let content_type = self.eval_text_arg(&args[2], env)?;
                let body = self.eval_text_arg(&args[3], env)?;
                let (_, mut stream) = self
                    .state
                    .http_requests
                    .lock()
                    .unwrap()
                    .remove(&req_id)
                    .ok_or_else(|| {
                        Self::raise_err(
                            p,
                            "NET_ERROR",
                            format!("Unknown HTTP request handle {req_id}"),
                        )
                    })?;
                let code = u16::try_from(status).unwrap_or(500);
                let resp = net_http::HttpResponse::new(code, &content_type, body.into_bytes());
                net_http::HttpServer::write_response(&mut stream, &resp)
                    .map_err(|e| Self::raise_err(p, "NET_ERROR", e.to_string()))?;
                Ok(Value::Nothing)
            }
            "http close" => {
                self.require_net_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                self.state.http_servers.lock().unwrap().remove(&id);
                Ok(Value::Nothing)
            }
            "channel new" => {
                self.require_concurrency_cap(p)?;
                let ch = concurrency::Channel::new(self.state.capabilities)
                    .map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e.to_string()))?;
                let id = self.state.alloc_id();
                self.state.channels.lock().unwrap().insert(id, ch);
                Ok(Value::Whole(id))
            }
            "channel send" => {
                self.require_concurrency_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                let msg = self.eval_text_arg(&args[1], env)?;
                let ch = self
                    .state
                    .channels
                    .lock()
                    .unwrap()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        Self::raise_err(
                            p,
                            "CONCURRENCY_ERROR",
                            format!("Unknown channel handle {id}"),
                        )
                    })?;
                ch.send(msg)
                    .map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e.to_string()))?;
                Ok(Value::Nothing)
            }
            "channel recv" => {
                self.require_concurrency_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                let timeout_ms = self.eval_whole_arg(&args[1], env)?;
                let ch = self
                    .state
                    .channels
                    .lock()
                    .unwrap()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        Self::raise_err(
                            p,
                            "CONCURRENCY_ERROR",
                            format!("Unknown channel handle {id}"),
                        )
                    })?;
                let timeout = Duration::from_millis(timeout_ms.max(1) as u64);
                let msg = ch
                    .recv(timeout)
                    .map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e.to_string()))?;
                self.charge_text(p, msg.len())?;
                Ok(Value::Text(Arc::from(msg)))
            }
            "channel try recv" => {
                self.require_concurrency_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                let ch = self
                    .state
                    .channels
                    .lock()
                    .unwrap()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        Self::raise_err(
                            p,
                            "CONCURRENCY_ERROR",
                            format!("Unknown channel handle {id}"),
                        )
                    })?;
                let msg = ch
                    .try_recv()
                    .map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e.to_string()))?
                    .unwrap_or_default();
                self.charge_text(p, msg.len())?;
                Ok(Value::Text(Arc::from(msg)))
            }
            "task spawn" => {
                self.require_concurrency_cap(p)?;
                let fn_name = self.eval_text_arg(&args[0], env)?;
                let arg_text = self.eval_text_arg(&args[1], env)?;
                let key = fn_name.to_ascii_lowercase();
                if !self.defs.contains_key(&key) {
                    return Err(Self::raise_err(
                        p,
                        "CONCURRENCY_ERROR",
                        format!("Unknown Flow task definition '{fn_name}'"),
                    ));
                }
                let shared = Arc::new(SharedProgram {
                    defs: self.defs.clone(),
                    records: self.records.clone(),
                });
                let state = Arc::clone(&self.state);
                let budget = self.steps.max(100_000);
                let handle = concurrency::spawn_task(self.state.capabilities, move || {
                    let mut empty_in = std::io::empty();
                    let mut sink_out = Vec::<u8>::new();
                    let mut child_vm = Vm {
                        defs: &shared.defs,
                        records: &shared.records,
                        state,
                        input: &mut empty_in,
                        output: &mut sink_out,
                        debug: None,
                        cancelled: None,
                        steps: budget,
                        calls: 0,
                        depth: 0,
                        elements_left: 1_000_000,
                        text_left: 64 * 1048576,
                        output_left: 4 * 1048576,
                    };
                    let d = &shared.defs[&key];
                    let mut local = Frame::new();
                    if let Some((param_name, param_ty)) = d.params.first() {
                        let val = match param_ty {
                            Ty::Whole => arg_text
                                .trim()
                                .parse::<i64>()
                                .map(Value::Whole)
                                .unwrap_or(Value::Whole(0)),
                            _ => Value::Text(Arc::from(arg_text)),
                        };
                        local.insert(param_name.clone(), val);
                    }
                    match child_vm.block(&d.body, &mut local) {
                        Ok(Signal::Return(v)) => Ok(v.display()),
                        Ok(_) => Ok(String::new()),
                        Err(stop) => match stop.into_error() {
                            Some(err) => Err(format!("Flow error F{} — {}", err.1, err.2)),
                            None => Ok(String::new()),
                        },
                    }
                })
                .map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e.to_string()))?;
                let id = self.state.alloc_id();
                self.state.tasks.lock().unwrap().insert(id, handle);
                Ok(Value::Whole(id))
            }
            "task join" => {
                self.require_concurrency_cap(p)?;
                let id = self.eval_whole_arg(&args[0], env)?;
                let timeout_ms = self.eval_whole_arg(&args[1], env)?;
                let handle = self
                    .state
                    .tasks
                    .lock()
                    .unwrap()
                    .remove(&id)
                    .ok_or_else(|| {
                        Self::raise_err(p, "CONCURRENCY_ERROR", format!("Unknown task handle {id}"))
                    })?;
                let timeout = Duration::from_millis(timeout_ms.max(1) as u64);
                let task_res = concurrency::join_task(handle, timeout)
                    .map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e.to_string()))?;
                let text = task_res.map_err(|e| Self::raise_err(p, "CONCURRENCY_ERROR", e))?;
                self.charge_text(p, text.len())?;
                Ok(Value::Text(Arc::from(text)))
            }
            _ => Err(p.err(2003, format!("Unknown definition '{n}'")).into()),
        }
    }
    fn eval(&mut self, e: &Expr, env: &Frame) -> Run<Value> {
        self.tick(e.p)?;
        self.depth += 1;
        let res = self.eval_inner(e, env);
        self.depth -= 1;
        let v = res?;
        if let (Kind::Apply(Op::Concat, _), Value::Text(s)) = (&e.kind, &v) {
            self.charge_text(e.p, s.len())?
        }
        debug_assert_eq!(e.ty.as_ref(), Some(&v.ty()));
        Ok(v)
    }
    fn eval_inner(&mut self, e: &Expr, env: &Frame) -> Run<Value> {
        Ok(match &e.kind {
            Kind::List(t, items) => {
                self.charge_items(e.p, items.len())?;
                let mut vs = Vec::with_capacity(items.len());
                for item in items {
                    vs.push(self.eval(item, env)?.widen(t, item.p)?)
                }
                Value::List(e.ty.clone().unwrap(), Arc::new(vs))
            }
            Kind::Length(target) => match self.eval(target, env)? {
                Value::List(_, vs) => Value::Whole(vs.len() as i64),
                Value::Text(s) => Value::Whole(s.len() as i64),
                _ => unreachable!(),
            },
            Kind::Byte(index, text) => {
                let Value::Whole(i) = self.eval(index, env)? else {
                    unreachable!()
                };
                let Value::Text(s) = self.eval(text, env)? else {
                    unreachable!()
                };
                let idx = usize::try_from(i).ok().and_then(|x| x.checked_sub(1));
                Value::Whole(*idx.and_then(|x| s.as_bytes().get(x)).ok_or_else(|| {
                    e.p.err(
                        3009,
                        format!("Byte {i} is outside text of length {}", s.len()),
                    )
                })? as i64)
            }
            Kind::Item(index, list) => {
                let Value::Whole(i) = self.eval(index, env)? else {
                    unreachable!()
                };
                let Value::List(_, vs) = self.eval(list, env)? else {
                    unreachable!()
                };
                let idx = usize::try_from(i).ok().and_then(|x| x.checked_sub(1));
                idx.and_then(|x| vs.get(x))
                    .ok_or_else(|| {
                        e.p.err(
                            3009,
                            format!("Item {i} is outside a list of length {}", vs.len()),
                        )
                    })?
                    .clone()
            }
            Kind::Map(k_ty, v_ty, entries) => {
                self.charge_items(e.p, entries.len())?;
                let mut map = BTreeMap::new();
                for (k_expr, v_expr) in entries {
                    let k = self
                        .eval(k_expr, env)?
                        .widen(k_ty, k_expr.p)?
                        .into_map_key(k_expr.p)?;
                    let v = self.eval(v_expr, env)?.widen(v_ty, v_expr.p)?;
                    map.insert(k, v);
                }
                Value::Map(e.ty.clone().unwrap(), Arc::new(map))
            }
            Kind::MapGet(key_expr, map_expr) => {
                let Value::Map(m_ty, entries) = self.eval(map_expr, env)? else {
                    unreachable!()
                };
                let (k_ty, _) = m_ty.map_parts(e.p)?;
                let key = self
                    .eval(key_expr, env)?
                    .widen(&k_ty, key_expr.p)?
                    .into_map_key(key_expr.p)?;
                entries
                    .get(&key)
                    .ok_or_else(|| {
                        e.p.err(3010, format!("Key '{}' not found in map", key.display()))
                    })?
                    .clone()
            }
            Kind::MapHas(key_expr, map_expr) => {
                let Value::Map(m_ty, entries) = self.eval(map_expr, env)? else {
                    unreachable!()
                };
                let (k_ty, _) = m_ty.map_parts(e.p)?;
                let key = self
                    .eval(key_expr, env)?
                    .widen(&k_ty, key_expr.p)?
                    .into_map_key(key_expr.p)?;
                Value::Boolean(entries.contains_key(&key))
            }
            Kind::Count(target) => match self.eval(target, env)? {
                Value::Map(_, entries) => Value::Whole(entries.len() as i64),
                Value::List(_, vs) => Value::Whole(vs.len() as i64),
                _ => unreachable!(),
            },
            Kind::RecordNew(rname, init_fields) => {
                let def = &self.records[rname];
                self.charge_items(e.p, def.fields.len())?;
                let mut evaluated: HashMap<&str, Value> = HashMap::with_capacity(init_fields.len());
                for (fname, fexpr) in init_fields {
                    let (_, want) = def.fields.iter().find(|(k, _)| k == fname).unwrap();
                    let val = self.eval(fexpr, env)?.widen(want, fexpr.p)?;
                    evaluated.insert(fname.as_str(), val);
                }
                let mut ordered = Vec::with_capacity(def.fields.len());
                for (fname, _) in &def.fields {
                    let val = evaluated.remove(fname.as_str()).unwrap();
                    ordered.push((fname.clone(), val));
                }
                Value::Record(rname.clone(), Arc::new(ordered))
            }
            Kind::Field(fname, target) => match self.eval(target, env)? {
                Value::Error { code, message } => match fname.as_str() {
                    "code" => Value::Text(code),
                    "message" => Value::Text(message),
                    _ => unreachable!(),
                },
                Value::Record(_, fields) => fields
                    .iter()
                    .find(|(k, _)| k == fname)
                    .map(|(_, v)| v.clone())
                    .unwrap(),
                _ => unreachable!(),
            },
            Kind::EnumLit(ename, vname) => Value::Enum(ename.clone(), vname.clone()),
            Kind::Lit(v) => v.clone(),
            Kind::Read(n) => env[n].clone(),
            Kind::Call(n, args) => self.call(e.p, n, args, env)?,
            Kind::QualifiedCall(..) => unreachable!("qualified calls are lowered before execution"),
            Kind::Apply(op, args) => {
                let left = self.eval(&args[0], env)?;
                match (*op, &left) {
                    (Op::Not, Value::Boolean(v)) => Value::Boolean(!v),
                    (Op::And, Value::Boolean(false)) | (Op::Or, Value::Boolean(true)) => left,
                    (Op::And | Op::Or, _) => self.eval(&args[1], env)?,
                    _ => left.apply(*op, self.eval(&args[1], env)?, e.p)?,
                }
            }
        })
    }
    fn block(&mut self, body: &[(Pos, Stmt)], env: &mut Frame) -> Run<Signal> {
        self.depth += 1;
        let s = self.execute(body, env);
        self.depth -= 1;
        s
    }
    fn execute(&mut self, body: &[(Pos, Stmt)], env: &mut Frame) -> Run<Signal> {
        for (p, s) in body {
            if let Some(debug) = &mut self.debug {
                debug.before(*p, env, self.input)?
            }
            self.tick(*p)?;
            match s {
                Stmt::Append(n, e) => {
                    let value = self.eval(e, env)?;
                    let Some(Value::List(t, vs)) = env.get_mut(n) else {
                        unreachable!()
                    };
                    let elem = t.element(*p)?;
                    let value = value.widen(&elem, e.p)?;
                    let copies = if Arc::strong_count(vs) > 1 {
                        vs.len()
                    } else {
                        0
                    };
                    self.charge_items(*p, 1 + copies)?;
                    Arc::make_mut(vs).push(value)
                }
                Stmt::SetField(var, fname, val_expr) => {
                    let val = self.eval(val_expr, env)?;
                    let Some(Value::Record(rname, fields)) = env.get_mut(var) else {
                        unreachable!()
                    };
                    let def = &self.records[rname.as_str()];
                    let (_, fty) = def.fields.iter().find(|(k, _)| k == fname).unwrap();
                    let val = val.widen(fty, val_expr.p)?;
                    let copies = if Arc::strong_count(fields) > 1 {
                        fields.len()
                    } else {
                        0
                    };
                    self.charge_items(*p, copies)?;
                    let slot = Arc::make_mut(fields)
                        .iter_mut()
                        .find(|(k, _)| k == fname)
                        .unwrap();
                    slot.1 = val;
                }
                Stmt::SetEntry(var, key_expr, val_expr) => {
                    let raw_key = self.eval(key_expr, env)?;
                    let raw_val = self.eval(val_expr, env)?;
                    let Some(Value::Map(m_ty, entries)) = env.get_mut(var) else {
                        unreachable!()
                    };
                    let (k_ty, v_ty) = m_ty.map_parts(*p)?;
                    let key = raw_key.widen(&k_ty, key_expr.p)?.into_map_key(key_expr.p)?;
                    let val = raw_val.widen(&v_ty, val_expr.p)?;
                    let is_new = !entries.contains_key(&key);
                    let copies = if Arc::strong_count(entries) > 1 {
                        entries.len()
                    } else {
                        0
                    };
                    self.charge_items(*p, usize::from(is_new) + copies)?;
                    Arc::make_mut(entries).insert(key, val);
                }
                Stmt::RemoveEntry(var, key_expr) => {
                    let raw_key = self.eval(key_expr, env)?;
                    let Some(Value::Map(m_ty, entries)) = env.get_mut(var) else {
                        unreachable!()
                    };
                    let (k_ty, _) = m_ty.map_parts(*p)?;
                    let key = raw_key.widen(&k_ty, key_expr.p)?.into_map_key(key_expr.p)?;
                    if entries.contains_key(&key) {
                        let copies = if Arc::strong_count(entries) > 1 {
                            entries.len()
                        } else {
                            0
                        };
                        self.charge_items(*p, copies)?;
                        Arc::make_mut(entries).remove(&key);
                    }
                }
                Stmt::Say(e) => {
                    let v = self.eval(e, env)?;
                    self.write(*p, &v.display())?
                }
                Stmt::Set(n, t, e) => {
                    let v = self.eval(e, env)?.widen(t.as_ref().unwrap(), *p)?;
                    env.insert(n.clone(), v);
                }
                Stmt::Ask(prompt, n, t) => {
                    let v = self.ask(*p, prompt, t)?;
                    env.insert(n.clone(), v);
                }
                Stmt::Run(n, args) => {
                    self.call(*p, n, args, env)?;
                }
                Stmt::QualifiedRun(..) => {
                    unreachable!("qualified calls are lowered before execution")
                }
                Stmt::Return(e) => {
                    return Ok(Signal::Return(if let Some(x) = e {
                        self.eval(x, env)?
                    } else {
                        Value::Nothing
                    }))
                }
                Stmt::Fail(code_expr, msg_expr) => {
                    let Value::Text(code) = self.eval(code_expr, env)? else {
                        unreachable!()
                    };
                    let Value::Text(message) = self.eval(msg_expr, env)? else {
                        unreachable!()
                    };
                    return Err(Stop::Raised {
                        pos: *p,
                        code,
                        message,
                    });
                }
                Stmt::Try(try_body, err_name, catch_body) => match self.block(try_body, env) {
                    Ok(Signal::Next) => {}
                    Ok(s) => return Ok(s),
                    Err(Stop::Raised { code, message, .. }) => {
                        env.insert(err_name.clone(), Value::Error { code, message });
                        match self.block(catch_body, env)? {
                            Signal::Next => {}
                            s => return Ok(s),
                        }
                    }
                    Err(Stop::Fault(Error(_, code, message))) if code != 3008 => {
                        env.insert(
                            err_name.clone(),
                            Value::Error {
                                code: format!("F{code}").into(),
                                message: message.into(),
                            },
                        );
                        match self.block(catch_body, env)? {
                            Signal::Next => {}
                            s => return Ok(s),
                        }
                    }
                    Err(other) => return Err(other),
                },
                Stmt::Break => return Ok(Signal::Break),
                Stmt::Continue => return Ok(Signal::Continue),
                Stmt::Halt => return Err(Stop::Halt),
                Stmt::If(arms) => {
                    for (cond, b) in arms {
                        if let Some(e) = cond {
                            if self.eval(e, env)? == Value::Boolean(false) {
                                continue;
                            }
                        }
                        match self.block(b, env)? {
                            Signal::Next => break,
                            s => return Ok(s),
                        }
                    }
                }
                Stmt::Match(target, arms, otherwise) => {
                    let Value::Enum(_, variant) = self.eval(target, env)? else {
                        unreachable!()
                    };
                    let mut matched = false;
                    for (vname, b) in arms {
                        if vname == &variant {
                            matched = true;
                            match self.block(b, env)? {
                                Signal::Next => break,
                                s => return Ok(s),
                            }
                        }
                    }
                    if !matched {
                        if let Some(b) = otherwise {
                            match self.block(b, env)? {
                                Signal::Next => {}
                                s => return Ok(s),
                            }
                        }
                    }
                }
                Stmt::Loop(fixed, e, b) => {
                    let mut count = if *fixed {
                        let Value::Whole(n) = self.eval(e, env)? else {
                            unreachable!()
                        };
                        if n < 0 {
                            return Err(e.p.err(3005, "Repeat count cannot be negative").into());
                        }
                        Some(n)
                    } else {
                        None
                    };
                    loop {
                        if let Some(n) = &mut count {
                            if *n == 0 {
                                break;
                            }
                            *n -= 1
                        } else if self.eval(e, env)? == Value::Boolean(false) {
                            break;
                        }
                        self.tick(*p)?;
                        match self.block(b, env)? {
                            Signal::Return(v) => return Ok(Signal::Return(v)),
                            Signal::Break => break,
                            _ => (),
                        }
                    }
                }
            }
        }
        Ok(Signal::Next)
    }
}

#[allow(dead_code)]
pub fn run(typed: check::Typed, input: impl BufRead, output: impl Write, steps: u64) -> Res<()> {
    run_with_capabilities(
        typed,
        input,
        output,
        steps,
        net_http::Capabilities::default(),
    )
}

pub fn run_with_capabilities(
    typed: check::Typed,
    input: impl BufRead,
    output: impl Write,
    steps: u64,
    capabilities: net_http::Capabilities,
) -> Res<()> {
    run_program_with_capabilities(
        &typed.into_program(),
        input,
        output,
        steps,
        false,
        None,
        capabilities,
    )
}

pub fn execute(
    typed: check::Typed,
    input: impl BufRead,
    output: impl Write,
    steps: u64,
    debug: bool,
) -> Res<()> {
    run_program(&typed.into_program(), input, output, steps, debug, None)
}

pub(super) fn run_program(
    program: &Program,
    input: impl BufRead,
    output: impl Write,
    steps: u64,
    debug: bool,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
) -> Res<()> {
    run_program_with_capabilities(
        program,
        input,
        output,
        steps,
        debug,
        cancelled,
        net_http::Capabilities::default(),
    )
}

pub(super) fn run_program_with_capabilities(
    program: &Program,
    mut input: impl BufRead,
    mut output: impl Write,
    steps: u64,
    debug: bool,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
    capabilities: net_http::Capabilities,
) -> Res<()> {
    let mut vm = Vm {
        cancelled,
        debug: debug.then(|| debug::Debugger::new(program)),
        defs: &program.defs,
        records: &program.records,
        state: Arc::new(RuntimeState::new(capabilities)),
        input: &mut input,
        output: &mut output,
        steps,
        calls: 0,
        depth: 0,
        elements_left: 1_000_000,
        text_left: 64 * 1048576,
        output_left: 4 * 1048576,
    };
    match vm.block(&program.body, &mut Frame::new()) {
        Err(stop) => {
            if let Some(e) = stop.into_error() {
                Err(e)
            } else {
                Ok(())
            }
        }
        Ok(_) => Ok(()),
    }
}

// An interactive session keeps one checked program, its top-level frame and
// its resource counters between entries. Each entry runs only the statements
// added since the previous successful entry.
#[derive(Default)]
pub(crate) struct Session {
    env: Frame,
    executed: usize,
    steps: Option<u64>,
    text_left: Option<usize>,
    elements_left: Option<usize>,
    output_left: Option<usize>,
}

impl Session {
    /// Runs the top-level statements from `executed` onward. Returns Ok(true)
    /// when the program halted. The frame is restored if the entry fails.
    pub(crate) fn run(
        &mut self,
        program: &Program,
        budget: u64,
        input: &mut dyn BufRead,
        output: &mut dyn Write,
    ) -> Res<bool> {
        let mut vm = Vm {
            cancelled: None,
            debug: None,
            defs: &program.defs,
            records: &program.records,
            state: Arc::new(RuntimeState::new(net_http::Capabilities::default())),
            input,
            output,
            steps: self.steps.unwrap_or(budget),
            calls: 0,
            depth: 0,
            elements_left: self.elements_left.unwrap_or(1_000_000),
            text_left: self.text_left.unwrap_or(64 * 1048576),
            output_left: self.output_left.unwrap_or(4 * 1048576),
        };
        let saved = self.env.clone();
        let start = self.executed.min(program.body.len());
        let result = vm.block(&program.body[start..], &mut self.env);
        // Steps, text, list and output allowances accumulate across entries.
        self.steps = Some(vm.steps);
        self.text_left = Some(vm.text_left);
        self.elements_left = Some(vm.elements_left);
        self.output_left = Some(vm.output_left);
        match result {
            Ok(_) => {
                self.executed = program.body.len();
                Ok(false)
            }
            Err(Stop::Halt) => Ok(true),
            Err(stop) => {
                self.env = saved;
                Err(stop.into_error().unwrap())
            }
        }
    }
    /// Lists top-level variables in name order for `:vars`.
    pub(crate) fn variables(&self) -> Vec<String> {
        let mut names: Vec<_> = self.env.keys().collect();
        names.sort_unstable();
        names
            .into_iter()
            .map(|name| {
                let value = &self.env[name];
                let shown = match value {
                    Value::Text(s) => format!("{s:?}"),
                    Value::List(_, items) => format!(
                        "[{}]",
                        items
                            .iter()
                            .map(|v| match v {
                                Value::Text(s) => format!("{s:?}"),
                                _ => v.display(),
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    _ => value.display(),
                };
                format!("{name} = {shown}")
            })
            .collect()
    }
}
