//! Zero-dependency capability-gated HTTP/1.1 client, server, and TCP socket layer.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Runtime capability gates for opt-in host operations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub net: bool,
    pub concurrency: bool,
}

impl Capabilities {
    pub const fn all() -> Self {
        Self {
            net: true,
            concurrency: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    CapabilityDenied(String),
    InvalidUrl(String),
    InvalidHttp(String),
    Timeout(String),
    Io(String),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapabilityDenied(msg) => write!(f, "Flow error F5001 — {msg}"),
            Self::InvalidUrl(msg) => write!(f, "Invalid URL: {msg}"),
            Self::InvalidHttp(msg) => write!(f, "Invalid HTTP message: {msg}"),
            Self::Timeout(msg) => write!(f, "Network timeout: {msg}"),
            Self::Io(msg) => write!(f, "Network I/O error: {msg}"),
        }
    }
}

impl std::error::Error for NetError {}

fn require_net(caps: Capabilities) -> Result<(), NetError> {
    if caps.net {
        Ok(())
    } else {
        Err(NetError::CapabilityDenied(
            "Network capability denied (pass --net to enable)".to_string(),
        ))
    }
}

/// Capability-gated raw TCP client connection with timeout.
pub fn tcp_connect(
    addr: &str,
    timeout: Duration,
    caps: Capabilities,
) -> Result<TcpStream, NetError> {
    require_net(caps)?;
    let sock_addr = addr
        .to_socket_addrs()
        .map_err(|e| NetError::Io(format!("Failed to resolve '{addr}': {e}")))?
        .next()
        .ok_or_else(|| NetError::Io(format!("No socket addresses resolved for '{addr}'")))?;
    let stream = TcpStream::connect_timeout(&sock_addr, timeout)
        .map_err(|e| NetError::Io(format!("TCP connect to '{addr}' failed: {e}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    Ok(stream)
}

/// Capability-gated raw TCP listener bind.
pub fn tcp_bind(addr: &str, caps: Capabilities) -> Result<TcpListener, NetError> {
    require_net(caps)?;
    TcpListener::bind(addr).map_err(|e| NetError::Io(format!("TCP bind on '{addr}' failed: {e}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: String,
    pub raw_target: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub reason: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_string(), content_type.to_string());
        Self {
            status,
            reason: status_reason(status).to_string(),
            headers,
            body: body.into(),
        }
    }

    pub fn text(status: u16, body: impl Into<String>) -> Self {
        Self::new(
            status,
            "text/plain; charset=utf-8",
            body.into().into_bytes(),
        )
    }

    pub fn json(status: u16, body: impl Into<String>) -> Self {
        Self::new(
            status,
            "application/json; charset=utf-8",
            body.into().into_bytes(),
        )
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers
            .insert(name.into().to_ascii_lowercase(), value.into());
        self
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

/// Zero-dependency HTTP/1.1 server backed by std::net::TcpListener.
pub struct HttpServer {
    listener: TcpListener,
}

impl HttpServer {
    pub fn bind(addr: &str, caps: Capabilities) -> Result<Self, NetError> {
        let listener = tcp_bind(addr, caps)?;
        Ok(Self { listener })
    }

    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.listener
            .local_addr()
            .map_err(|e| NetError::Io(format!("Failed to read local address: {e}")))
    }

    pub fn port(&self) -> Result<u16, NetError> {
        Ok(self.local_addr()?.port())
    }

    /// Accepts a single HTTP/1.1 connection (with optional bounded timeout) and returns
    /// the parsed request along with the underlying stream for writing the response.
    pub fn accept_raw(
        &self,
        timeout: Option<Duration>,
    ) -> Result<(HttpRequest, TcpStream), NetError> {
        let stream = if let Some(limit) = timeout {
            self.listener
                .set_nonblocking(true)
                .map_err(|e| NetError::Io(format!("Failed to set nonblocking accept: {e}")))?;
            let deadline = Instant::now() + limit;
            let accepted = loop {
                match self.listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if Instant::now() >= deadline {
                            let _ = self.listener.set_nonblocking(false);
                            return Err(NetError::Timeout(
                                "Timed out waiting for incoming HTTP connection".to_string(),
                            ));
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => {
                        let _ = self.listener.set_nonblocking(false);
                        return Err(NetError::Io(format!("HTTP accept failed: {e}")));
                    }
                }
            };
            let _ = self.listener.set_nonblocking(false);
            accepted
        } else {
            let (stream, _) = self
                .listener
                .accept()
                .map_err(|e| NetError::Io(format!("HTTP accept failed: {e}")))?;
            stream
        };

        let io_timeout = timeout.unwrap_or(DEFAULT_TIMEOUT);
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(io_timeout));
        let _ = stream.set_write_timeout(Some(io_timeout));

        let mut reader = BufReader::new(
            stream
                .try_clone()
                .map_err(|e| NetError::Io(format!("Stream clone failed: {e}")))?,
        );
        let req = read_http_request(&mut reader)?;
        Ok((req, stream))
    }

    /// Writes a standards-compliant HTTP/1.1 response to stream and flushes.
    pub fn write_response(stream: &mut TcpStream, resp: &HttpResponse) -> Result<(), NetError> {
        let mut out = Vec::new();
        let reason = if resp.reason.is_empty() {
            status_reason(resp.status)
        } else {
            resp.reason.as_str()
        };
        let _ = write!(out, "HTTP/1.1 {} {}\r\n", resp.status, reason);

        let mut has_content_type = false;
        let mut has_content_length = false;
        let mut has_connection = false;
        for (k, v) in &resp.headers {
            let lower = k.to_ascii_lowercase();
            if lower == "content-type" {
                has_content_type = true;
            } else if lower == "content-length" {
                has_content_length = true;
            } else if lower == "connection" {
                has_connection = true;
            }
            let _ = write!(out, "{}: {}\r\n", canonical_header_name(k), v);
        }
        if !has_content_type {
            out.extend_from_slice(b"Content-Type: text/plain; charset=utf-8\r\n");
        }
        if !has_content_length {
            let _ = write!(out, "Content-Length: {}\r\n", resp.body.len());
        }
        if !has_connection {
            out.extend_from_slice(b"Connection: close\r\n");
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(&resp.body);

        stream
            .write_all(&out)
            .and_then(|_| stream.flush())
            .map_err(|e| NetError::Io(format!("Failed to write HTTP response: {e}")))
    }

    /// Accepts one request, invokes handler, writes the HTTP/1.1 response, and returns the request.
    pub fn accept_one(
        &self,
        timeout: Option<Duration>,
        handler: impl FnOnce(&HttpRequest) -> HttpResponse,
    ) -> Result<HttpRequest, NetError> {
        let (req, mut stream) = self.accept_raw(timeout)?;
        let resp = handler(&req);
        Self::write_response(&mut stream, &resp)?;
        Ok(req)
    }

    /// Serves exactly count sequential requests with handler.
    pub fn serve_n(
        &self,
        count: usize,
        timeout: Option<Duration>,
        handler: impl Fn(&HttpRequest) -> HttpResponse,
    ) -> Result<usize, NetError> {
        let mut served = 0;
        for _ in 0..count {
            self.accept_one(timeout, &handler)?;
            served += 1;
        }
        Ok(served)
    }
}

/// Zero-dependency HTTP/1.1 client backed by std::net::TcpStream.
#[derive(Debug, Clone)]
pub struct HttpClient {
    caps: Capabilities,
    timeout: Duration,
}

impl HttpClient {
    pub fn new(caps: Capabilities) -> Result<Self, NetError> {
        require_net(caps)?;
        Ok(Self {
            caps,
            timeout: DEFAULT_TIMEOUT,
        })
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn request(
        &self,
        method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
    ) -> Result<HttpResponse, NetError> {
        require_net(self.caps)?;
        let method = method.trim().to_ascii_uppercase();
        if !matches!(
            method.as_str(),
            "GET" | "POST" | "PUT" | "DELETE" | "HEAD" | "PATCH" | "OPTIONS"
        ) {
            return Err(NetError::InvalidHttp(format!(
                "Unsupported HTTP method '{method}'"
            )));
        }

        let parsed = parse_http_url(url)?;
        let addr = format!("{}:{}", parsed.host, parsed.port);
        let mut stream = tcp_connect(&addr, self.timeout, self.caps)?;

        let mut req_buf = Vec::new();
        let _ = write!(req_buf, "{} {} HTTP/1.1\r\n", method, parsed.target);

        let mut has_host = false;
        let mut has_connection = false;
        let mut has_content_length = false;
        let mut has_user_agent = false;
        for (k, v) in headers {
            let lower = k.to_ascii_lowercase();
            if lower == "host" {
                has_host = true;
            } else if lower == "connection" {
                has_connection = true;
            } else if lower == "content-length" {
                has_content_length = true;
            } else if lower == "user-agent" {
                has_user_agent = true;
            }
            let _ = write!(req_buf, "{}: {}\r\n", canonical_header_name(k), v);
        }
        if !has_host {
            if parsed.port == 80 {
                let _ = write!(req_buf, "Host: {}\r\n", parsed.host);
            } else {
                let _ = write!(req_buf, "Host: {}:{}\r\n", parsed.host, parsed.port);
            }
        }
        if !has_user_agent {
            req_buf.extend_from_slice(b"User-Agent: FlowHTTP/1.0\r\n");
        }
        if !has_connection {
            req_buf.extend_from_slice(b"Connection: close\r\n");
        }
        if !has_content_length
            && (!body.is_empty() || matches!(method.as_str(), "POST" | "PUT" | "PATCH"))
        {
            let _ = write!(req_buf, "Content-Length: {}\r\n", body.len());
        }
        req_buf.extend_from_slice(b"\r\n");
        req_buf.extend_from_slice(body);

        stream
            .write_all(&req_buf)
            .and_then(|_| stream.flush())
            .map_err(|e| NetError::Io(format!("Failed to write HTTP request: {e}")))?;

        let mut reader = BufReader::new(stream);
        read_http_response(&mut reader, method == "HEAD")
    }

    pub fn get(&self, url: &str) -> Result<HttpResponse, NetError> {
        self.request("GET", url, &BTreeMap::new(), &[])
    }

    pub fn post(
        &self,
        url: &str,
        body: &[u8],
        content_type: &str,
    ) -> Result<HttpResponse, NetError> {
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_string(), content_type.to_string());
        self.request("POST", url, &headers, body)
    }

    pub fn put(
        &self,
        url: &str,
        body: &[u8],
        content_type: &str,
    ) -> Result<HttpResponse, NetError> {
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_string(), content_type.to_string());
        self.request("PUT", url, &headers, body)
    }

    pub fn delete(&self, url: &str) -> Result<HttpResponse, NetError> {
        self.request("DELETE", url, &BTreeMap::new(), &[])
    }
}

struct ParsedUrl {
    host: String,
    port: u16,
    target: String,
}

fn parse_http_url(url: &str) -> Result<ParsedUrl, NetError> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        NetError::InvalidUrl(format!(
            "Only http:// URLs are supported by Flow's zero-dependency client (got '{url}')"
        ))
    })?;
    let (authority, target) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => match rest.find('?') {
            Some(idx) => (&rest[..idx], format!("/{}", &rest[idx..])),
            None => (rest, "/".to_string()),
        },
    };
    if authority.is_empty() {
        return Err(NetError::InvalidUrl("Missing host in URL".to_string()));
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let close = stripped
            .find(']')
            .ok_or_else(|| NetError::InvalidUrl("Unclosed IPv6 host bracket".to_string()))?;
        let host = &stripped[..close];
        let after = &stripped[close + 1..];
        let port = if let Some(port_str) = after.strip_prefix(':') {
            port_str
                .parse::<u16>()
                .map_err(|_| NetError::InvalidUrl(format!("Invalid port '{port_str}'")))?
        } else if after.is_empty() {
            80
        } else {
            return Err(NetError::InvalidUrl(format!(
                "Invalid authority '{authority}'"
            )));
        };
        (format!("[{host}]"), port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| NetError::InvalidUrl(format!("Invalid port '{p}'")))?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), 80)
    };
    Ok(ParsedUrl { host, port, target })
}

fn read_line_capped<R: BufRead>(reader: &mut R, budget: &mut usize) -> Result<String, NetError> {
    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .map_err(|e| NetError::Io(format!("Failed to read HTTP line: {e}")))?;
    if n == 0 {
        return Err(NetError::InvalidHttp(
            "Unexpected EOF while reading HTTP headers".to_string(),
        ));
    }
    *budget = budget
        .checked_sub(n)
        .ok_or_else(|| NetError::InvalidHttp("HTTP header section exceeds 64 KiB".to_string()))?;
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    Ok(line)
}

fn read_headers<R: BufRead>(
    reader: &mut R,
    budget: &mut usize,
) -> Result<BTreeMap<String, String>, NetError> {
    let mut headers = BTreeMap::new();
    loop {
        let line = read_line_capped(reader, budget)?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| NetError::InvalidHttp(format!("Malformed HTTP header line '{line}'")))?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }
    Ok(headers)
}

fn read_http_request<R: BufRead>(reader: &mut R) -> Result<HttpRequest, NetError> {
    let mut budget = MAX_HEADER_BYTES;
    let request_line = read_line_capped(reader, &mut budget)?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| NetError::InvalidHttp("Missing HTTP method".to_string()))?
        .to_string();
    let raw_target = parts
        .next()
        .ok_or_else(|| NetError::InvalidHttp("Missing HTTP request target".to_string()))?
        .to_string();
    let version = parts
        .next()
        .ok_or_else(|| NetError::InvalidHttp("Missing HTTP version".to_string()))?;
    if !version.starts_with("HTTP/1.") {
        return Err(NetError::InvalidHttp(format!(
            "Unsupported HTTP version '{version}'"
        )));
    }

    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.clone(), String::new()),
    };

    let headers = read_headers(reader, &mut budget)?;
    let body = if let Some(cl) = headers.get("content-length") {
        let len: usize = cl
            .parse()
            .map_err(|_| NetError::InvalidHttp(format!("Invalid Content-Length '{cl}'")))?;
        if len > MAX_BODY_BYTES {
            return Err(NetError::InvalidHttp(
                "HTTP request body exceeds 16 MiB limit".to_string(),
            ));
        }
        let mut buf = vec![0u8; len];
        reader
            .read_exact(&mut buf)
            .map_err(|e| NetError::Io(format!("Failed to read HTTP request body: {e}")))?;
        buf
    } else {
        Vec::new()
    };

    Ok(HttpRequest {
        method,
        path,
        query,
        raw_target,
        headers,
        body,
    })
}

fn read_http_response<R: BufRead>(
    reader: &mut R,
    head_only: bool,
) -> Result<HttpResponse, NetError> {
    let mut budget = MAX_HEADER_BYTES;
    let status_line = read_line_capped(reader, &mut budget)?;
    let mut parts = status_line.splitn(3, ' ');
    let version = parts
        .next()
        .ok_or_else(|| NetError::InvalidHttp("Missing HTTP response version".to_string()))?;
    if !version.starts_with("HTTP/1.") {
        return Err(NetError::InvalidHttp(format!(
            "Unsupported HTTP response version '{version}'"
        )));
    }
    let status_str = parts
        .next()
        .ok_or_else(|| NetError::InvalidHttp("Missing HTTP status code".to_string()))?;
    let status: u16 = status_str
        .parse()
        .map_err(|_| NetError::InvalidHttp(format!("Invalid HTTP status '{status_str}'")))?;
    let reason = parts.next().unwrap_or("").to_string();

    let headers = read_headers(reader, &mut budget)?;
    let body = if head_only || status == 204 || status == 304 {
        Vec::new()
    } else if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked_body(reader)?
    } else if let Some(cl) = headers.get("content-length") {
        let len: usize = cl
            .parse()
            .map_err(|_| NetError::InvalidHttp(format!("Invalid Content-Length '{cl}'")))?;
        if len > MAX_BODY_BYTES {
            return Err(NetError::InvalidHttp(
                "HTTP response body exceeds 16 MiB limit".to_string(),
            ));
        }
        let mut buf = vec![0u8; len];
        reader
            .read_exact(&mut buf)
            .map_err(|e| NetError::Io(format!("Failed to read HTTP response body: {e}")))?;
        buf
    } else {
        let mut buf = Vec::new();
        reader
            .take((MAX_BODY_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| NetError::Io(format!("Failed to read HTTP response body: {e}")))?;
        if buf.len() > MAX_BODY_BYTES {
            return Err(NetError::InvalidHttp(
                "HTTP response body exceeds 16 MiB limit".to_string(),
            ));
        }
        buf
    };

    Ok(HttpResponse {
        status,
        reason,
        headers,
        body,
    })
}

fn read_chunked_body<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, NetError> {
    let mut out = Vec::new();
    let mut line_budget = MAX_HEADER_BYTES;
    loop {
        let size_line = read_line_capped(reader, &mut line_budget)?;
        let hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16)
            .map_err(|_| NetError::InvalidHttp(format!("Invalid chunk size '{hex}'")))?;
        if size == 0 {
            loop {
                let trailer = read_line_capped(reader, &mut line_budget)?;
                if trailer.is_empty() {
                    break;
                }
            }
            break;
        }
        if out.len().saturating_add(size) > MAX_BODY_BYTES {
            return Err(NetError::InvalidHttp(
                "Chunked HTTP body exceeds 16 MiB limit".to_string(),
            ));
        }
        let mut chunk = vec![0u8; size];
        reader
            .read_exact(&mut chunk)
            .map_err(|e| NetError::Io(format!("Failed to read HTTP chunk: {e}")))?;
        out.extend_from_slice(&chunk);
        let _ = read_line_capped(reader, &mut line_budget)?;
    }
    Ok(out)
}

fn canonical_header_name(name: &str) -> String {
    name.split('-')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_ascii_uppercase().to_string();
                    s.push_str(&chars.as_str().to_ascii_lowercase());
                    s
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}
