# Flow v2: Networking, HTTP/1.1, JSON & Concurrency

Flow v2 adds zero-dependency, capability-gated **RFC 8259 JSON**, **HTTP/1.1 client & server (TCP sockets)**, and **structured concurrency (OS-thread tasks & typed mpsc channels)** using only the Rust standard library (`#![deny(unsafe_code)]`, zero third-party crates).

## Capability Flags

By default, Flow runs in a sandboxed mode with networking and concurrency disabled:

| Capability | CLI Flag | Error Code When Denied |
|---|---|---|
| Networking & HTTP/1.1 | `--net` | `F5001` — Network capability denied (pass `--net` to enable) |
| Tasks & Channels | `--concurrency` | `F5002` — Concurrency capability denied (pass `--concurrency` to enable) |
| RFC 8259 JSON | Always available (pure computation) | `JSON_ERROR` (catchable via `Try ... On error`) |

Example CLI invocations:

```sh
flow examples/json_demo.flow
flow examples/concurrency_channels.flow --concurrency
flow examples/http_echo.flow --net --concurrency
```

## RFC 8259 JSON

- **English-like syntax:**
  - `parse json <text>` — validates RFC 8259 JSON (numbers, escapes, `\uXXXX` + UTF-16 surrogate pairs, nested arrays/objects) and returns canonical sorted-key JSON text.
  - `format json <value>` — serializes any Flow scalar, list, map, record, or choice to canonical JSON text.
  - `json field <path> of <json_text>` — dot/bracket path lookup (e.g. `"user.name"`, `"items[0].title"`, `"items.0.title"`).
- **Built-in calls:** `result of json parse with (text)`, `result of json format with (value)`, `result of json get with (json text, path)`, `result of json valid with (text)`.
- **Rust library API (`flow::json`):** `JsonValue`, `parse_json`, `format_json`, `json_get`, `json_get_str`, `value_to_json`, `json_to_value`.

## HTTP/1.1 Client & Server (`--net`)

- **English-like syntax:**
  - `http get <url>` — sends HTTP/1.1 GET and returns response body text.
  - `http post <url> with <body>` — sends HTTP/1.1 POST and returns JSON `{"body":..., "headers":..., "status":...}`.
- **Built-in calls:**
  - Client: `http get`, `http get status`, `http post`, `http request`.
  - Server: `http listen` (supports `"127.0.0.1:0"` ephemeral ports), `http server port`, `http accept`, `http request info`, `Run http respond with req id, status, content type, body`, `Run http close with server id`.
- **Rust library API (`flow::net_http`):** `Capabilities`, `HttpServer`, `HttpClient`, `HttpRequest`, `HttpResponse`, `tcp_bind`, `tcp_connect`.

## Structured Concurrency (`--concurrency`)

- **English-like syntax:**
  - `new channel` — creates a thread-safe mpsc channel handle.
  - `Send <message> to channel <ch>` — sends a text message into the channel.
  - `receive from channel <ch>` — receives a message with a bounded 5s timeout.
  - `spawn task <fn name> with <arg>` — spawns an OS thread running Flow definition `fn name` with shared channels and HTTP handles.
  - `join task <task id>` — waits for task completion (bounded 5s timeout) and returns its result text.
- **Built-in calls:** `channel new`, `channel send`, `channel recv`, `channel try recv`, `task spawn`, `task join`.
- **Rust library API (`flow::concurrency`):** `Channel<T>` (`new`, `send`, `recv`, `try_recv`), `spawn_task`, `join_task`, `TaskHandle<T>`.
