use flow::concurrency::{join_task, spawn_task, Channel, ConcurrencyError};
use flow::json::{
    format_json, json_get, json_get_str, json_to_value, parse_json, value_to_json, JsonValue,
};
use flow::net_http::{HttpClient, HttpResponse, HttpServer, NetError};
use flow::{run_source_with_capabilities, Capabilities, MapKey, Ty, Value};
use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

fn flow_bin() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

#[test]
fn json_round_trip_unicode_escapes_and_canonical_order() {
    let raw = r#"{
        "z_key": [1, 2.5, -3, true, false, null],
        "a_key": {
            "escaped": "line1\nline2\t\"quoted\"\\slash\/",
            "unicode": "\u0041\u03B1\uD83D\uDE80"
        }
    }"#;
    let parsed = parse_json(raw).expect("valid RFC 8259 JSON should parse");
    assert_eq!(
        json_get(&parsed, "a_key.unicode"),
        Some(&JsonValue::String("A\u{03B1}\u{1F680}".to_string()))
    );
    assert_eq!(json_get(&parsed, "z_key[1]"), Some(&JsonValue::Number(2.5)));
    assert_eq!(json_get(&parsed, "z_key.5"), Some(&JsonValue::Null));

    let canonical = format_json(&parsed);
    let a_pos = canonical.find("\"a_key\"").unwrap();
    let z_pos = canonical.find("\"z_key\"").unwrap();
    assert!(a_pos < z_pos, "BTreeMap canonical order must sort keys");

    let reparsed = parse_json(&canonical).expect("canonical output must reparse");
    assert_eq!(parsed, reparsed);

    let mut map = BTreeMap::new();
    map.insert(MapKey::Text(Arc::from("count")), Value::Whole(7));
    map.insert(MapKey::Text(Arc::from("score")), Value::Whole(99));
    let flow_val = Value::Map(Ty::map(Ty::Text, Ty::Whole), Arc::new(map));
    let jv = value_to_json(&flow_val).expect("Flow Value -> JsonValue");
    assert_eq!(format_json(&jv), r#"{"count":7,"score":99}"#);
    let round_val = json_to_value(&jv);
    assert_eq!(round_val, flow_val);

    assert_eq!(
        json_get_str(&canonical, "a_key.unicode").unwrap(),
        "A\u{03B1}\u{1F680}"
    );
    assert_eq!(json_get_str(&canonical, "z_key[0]").unwrap(), "1");
}

#[test]
fn json_malformed_inputs_return_clear_diagnostics() {
    let cases = [
        "",
        "{",
        r#"{"a": 01}"#,
        r#"{"a": .5}"#,
        r#"{"a": 1.}"#,
        r#"{"a": "unterminated"#,
        r#"{"a": "\uD800"}"#,
        r#"{"a": "\uDC00"}"#,
        r#"[1, 2,]"#,
        r#"true false"#,
        r#"{"a": "bad\xescape"}"#,
    ];
    for bad in cases {
        let err =
            parse_json(bad).expect_err(&format!("expected error for malformed JSON: {bad:?}"));
        assert!(
            !err.message.is_empty(),
            "error message should be descriptive for {bad:?}"
        );
    }
    assert!(json_get_str(r#"{"a":1}"#, "missing.path").is_err());
}

#[test]
fn capabilities_deny_net_and_concurrency_without_flags() {
    let denied = Capabilities::default();

    assert!(matches!(
        HttpServer::bind("127.0.0.1:0", denied),
        Err(NetError::CapabilityDenied(_))
    ));
    assert!(matches!(
        HttpClient::new(denied),
        Err(NetError::CapabilityDenied(_))
    ));
    assert!(matches!(
        Channel::<String>::new(denied),
        Err(ConcurrencyError::CapabilityDenied(_))
    ));
    assert!(matches!(
        spawn_task(denied, || 1),
        Err(ConcurrencyError::CapabilityDenied(_))
    ));

    let net_prog = r#"Set x to http get "http://127.0.0.1:1/test""#;
    let mut out = Vec::new();
    let err =
        run_source_with_capabilities(net_prog, false, denied, std::io::empty(), &mut out, 100_000)
            .expect_err("HTTP without --net must fail");
    assert!(
        err.contains("F5001"),
        "expected F5001 diagnostic, got: {err}"
    );

    let conc_prog = r#"Set ch to new channel"#;
    let mut out2 = Vec::new();
    let err2 = run_source_with_capabilities(
        conc_prog,
        false,
        denied,
        std::io::empty(),
        &mut out2,
        100_000,
    )
    .expect_err("Channel without --concurrency must fail");
    assert!(
        err2.contains("F5002"),
        "expected F5002 diagnostic, got: {err2}"
    );

    let cli_out = Command::new(flow_bin())
        .arg("examples/http_echo.flow")
        .output()
        .expect("run flow binary");
    assert!(!cli_out.status.success());
    let stderr = String::from_utf8_lossy(&cli_out.stderr);
    assert!(
        stderr.contains("F5001") || stderr.contains("F5002"),
        "expected capability denial in stderr, got: {stderr}"
    );
}

#[test]
fn live_loopback_http_server_and_concurrent_json_clients() {
    let caps = Capabilities::all();
    let server = HttpServer::bind("127.0.0.1:0", caps).expect("bind ephemeral loopback port");
    let port = server.port().expect("ephemeral port");
    let client_count = 4usize;

    let server_task = spawn_task(caps, move || {
        server
            .serve_n(client_count, Some(Duration::from_secs(5)), |req| {
                let mut obj = BTreeMap::new();
                obj.insert("method".to_string(), JsonValue::String(req.method.clone()));
                obj.insert("path".to_string(), JsonValue::String(req.path.clone()));
                obj.insert("query".to_string(), JsonValue::String(req.query.clone()));
                if !req.body.is_empty() {
                    if let Ok(parsed) = parse_json(&req.body_text()) {
                        obj.insert("received".to_string(), parsed);
                    }
                }
                if let Some(hdr) = req.headers.get("x-flow-client") {
                    obj.insert("client".to_string(), JsonValue::String(hdr.clone()));
                }
                let body = format_json(&JsonValue::Object(obj));
                HttpResponse::json(200, body).with_header("X-Flow-Server", "v2")
            })
            .expect("server should handle all requests")
    })
    .expect("spawn server task");

    let results_ch = Channel::<(String, u16, String, String)>::new(caps).expect("create channel");
    let mut client_tasks = Vec::new();
    let methods = ["GET", "POST", "PUT", "DELETE"];

    for (idx, method) in methods.into_iter().enumerate() {
        let ch = results_ch.clone();
        let task = spawn_task(caps, move || {
            let client = HttpClient::new(caps)
                .unwrap()
                .with_timeout(Duration::from_secs(5));
            let url = format!("http://127.0.0.1:{port}/items/{idx}?mode=live");
            let mut headers = BTreeMap::new();
            headers.insert("x-flow-client".to_string(), format!("worker-{idx}"));
            let payload = if matches!(method, "POST" | "PUT") {
                headers.insert("content-type".to_string(), "application/json".to_string());
                format!(r#"{{"id":{idx},"ok":true}}"#)
            } else {
                String::new()
            };
            let resp = client
                .request(method, &url, &headers, payload.as_bytes())
                .expect("HTTP request should succeed");
            let server_hdr = resp
                .headers
                .get("x-flow-server")
                .cloned()
                .unwrap_or_default();
            ch.send((
                method.to_string(),
                resp.status,
                server_hdr,
                resp.body_text(),
            ))
            .expect("send result to channel");
            idx
        })
        .expect("spawn client task");
        client_tasks.push(task);
    }

    let mut seen_methods = Vec::new();
    for _ in 0..client_count {
        let (method, status, server_hdr, body) = results_ch
            .recv(Duration::from_secs(5))
            .expect("receive client result");
        assert_eq!(status, 200);
        assert_eq!(server_hdr, "v2");
        assert_eq!(json_get_str(&body, "method").unwrap(), method);
        assert_eq!(json_get_str(&body, "query").unwrap(), "mode=live");
        if matches!(method.as_str(), "POST" | "PUT") {
            assert_eq!(json_get_str(&body, "received.ok").unwrap(), "true");
        }
        seen_methods.push(method);
    }
    seen_methods.sort();
    assert_eq!(seen_methods, vec!["DELETE", "GET", "POST", "PUT"]);

    for t in client_tasks {
        join_task(t, Duration::from_secs(5)).expect("join client task");
    }
    let served = join_task(server_task, Duration::from_secs(5)).expect("join server task");
    assert_eq!(served, client_count);
}

#[test]
fn multi_producer_channel_and_try_recv_behaviour() {
    let caps = Capabilities {
        net: false,
        concurrency: true,
    };
    let ch = Channel::<i64>::new(caps).expect("create channel");
    assert_eq!(ch.try_recv().unwrap(), None);

    let mut producers = Vec::new();
    for p in 1..=4i64 {
        let tx = ch.clone();
        producers.push(
            spawn_task(caps, move || {
                for n in 1..=5i64 {
                    tx.send(p * 100 + n).expect("send");
                }
                p
            })
            .expect("spawn producer"),
        );
    }

    let mut received = Vec::new();
    for _ in 0..20 {
        received.push(ch.recv(Duration::from_secs(5)).expect("recv"));
    }
    for t in producers {
        join_task(t, Duration::from_secs(5)).expect("join producer");
    }
    received.sort();
    assert_eq!(received.len(), 20);
    assert_eq!(received[0], 101);
    assert_eq!(received[19], 405);
}

#[test]
fn flow_cli_examples_json_http_and_concurrency_run_end_to_end() {
    let json_out = Command::new(flow_bin())
        .arg("examples/json_demo.flow")
        .output()
        .expect("run json_demo.flow");
    assert!(
        json_out.status.success(),
        "json_demo.flow failed: {}",
        String::from_utf8_lossy(&json_out.stderr)
    );
    let json_stdout = String::from_utf8_lossy(&json_out.stdout);
    assert!(json_stdout.contains(r#"{"level":42,"name":"Lucas","role":"founder"}"#));
    assert!(json_stdout.contains("User: Lucas"));
    assert!(json_stdout.contains("Second tag: json"));
    assert!(json_stdout.contains("Caught expected JSON error: JSON_ERROR"));

    let conc_out = Command::new(flow_bin())
        .args(["examples/concurrency_channels.flow", "--concurrency"])
        .output()
        .expect("run concurrency_channels.flow");
    assert!(
        conc_out.status.success(),
        "concurrency_channels.flow failed: {}",
        String::from_utf8_lossy(&conc_out.stderr)
    );
    let conc_stdout = String::from_utf8_lossy(&conc_out.stdout);
    assert!(conc_stdout.contains("alpha:ready"));
    assert!(conc_stdout.contains("beta:ready"));
    assert!(conc_stdout.contains("Joined tasks: alpha-done, beta-done"));

    let http_out = Command::new(flow_bin())
        .args(["examples/http_echo.flow", "--net", "--concurrency"])
        .output()
        .expect("run http_echo.flow");
    assert!(
        http_out.status.success(),
        "http_echo.flow failed: {}",
        String::from_utf8_lossy(&http_out.stderr)
    );
    let http_stdout = String::from_utf8_lossy(&http_out.stdout);
    assert!(http_stdout.contains("HTTP status: 200"));
    assert!(http_stdout.contains("Echoed message: hello from flow"));
    assert!(http_stdout.contains("Server task: served"));
}
