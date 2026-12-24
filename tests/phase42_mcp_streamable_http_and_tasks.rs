use kortral::mcp_http::{HttpConfig, start_server};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

fn raw_http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    )
    .unwrap();
    for (k, v) in headers {
        write!(stream, "{k}: {v}\r\n").unwrap();
    }
    stream.write_all(b"\r\n").unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    stream.flush().unwrap();

    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    let (head, resp_body) = resp.split_once("\r\n\r\n").expect("valid HTTP response");
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, head.to_string(), resp_body.to_string())
}

fn meta_with_tasks() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "cloud-agent", "version": "2.0" },
        "io.modelcontextprotocol/clientCapabilities": {
            "extensions": { "io.modelcontextprotocol/tasks": {} }
        }
    })
}

#[test]
fn request_that_arrives_slowly_is_answered() {
    let srv = start_server(HttpConfig {
        bind: "127.0.0.1:0".into(),
        ..HttpConfig::default()
    })
    .expect("start http mcp");
    let mut stream = TcpStream::connect(srv.addr()).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    for part in ["GET /healthz HTTP/1.1\r\n", "Host: localhost\r\n", "\r\n"] {
        std::thread::sleep(Duration::from_millis(100));
        stream.write_all(part.as_bytes()).expect("server hung up");
    }
    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("response");
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
}

#[test]
fn streamable_http_security_headers_validation_and_sse_streaming() {
    let srv = start_server(HttpConfig {
        bind: "127.0.0.1:0".into(),
        path: "/mcp".into(),
        allowed_origins: vec!["https://app.kortral.com".into()],
        auth_tokens: vec!["tenant-alpha-secret".into(), "tenant-beta-secret".into()],
        ..HttpConfig::default()
    })
    .expect("start http mcp");
    let addr = srv.addr();

    // 1. Health probe (/healthz)
    let (st, _, body) = raw_http(addr, "GET", "/healthz", &[], "");
    assert_eq!(st, 200);
    let h: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(h["status"], "ok");
    assert_eq!(h["protocol"], "2026-07-28");

    // 2. DNS-rebinding Origin guard -> 403 Forbidden
    let (st, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[("Origin", "https://evil.example")],
        "{}",
    );
    assert_eq!(st, 403);

    // 3. GET /mcp -> 405 Method Not Allowed (per MCP 2026-07-28)
    let (st, _, _) = raw_http(addr, "GET", "/mcp", &[], "");
    assert_eq!(st, 405);

    // 4. Missing Bearer token -> 401 Unauthorized
    let (st, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[("Origin", "https://app.kortral.com")],
        "{}",
    );
    assert_eq!(st, 401);

    // 5. Spec-exact HeaderMismatch (-32020) when Mcp-Method != body.method
    let disc_body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": { "_meta": meta_with_tasks() }
    })
    .to_string();
    let (st, _, body) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[
            ("Authorization", "Bearer tenant-alpha-secret"),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "tools/list"),
        ],
        &disc_body,
    );
    assert_eq!(st, 400);
    let err: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(err["error"]["code"], -32020);

    // 6. Valid MCP 2026-07-28 `server/discover` -> 200 OK advertising `io.modelcontextprotocol/tasks`
    let (st, _, body) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[
            ("Authorization", "Bearer tenant-alpha-secret"),
            ("Origin", "https://app.kortral.com"),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "server/discover"),
        ],
        &disc_body,
    );
    assert_eq!(st, 200);
    let dj: Value = serde_json::from_str(&body).unwrap();
    assert!(
        dj["result"]["capabilities"]["extensions"]
            .get("io.modelcontextprotocol/tasks")
            .is_some()
    );

    // 7. Unknown RPC method -> 404 Not Found with JSON-RPC -32601 (per MCP 2026-07-28)
    let unk_body = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "unknown/rpc",
        "params": { "_meta": meta_with_tasks() }
    })
    .to_string();
    let (st, _, body) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[
            ("Authorization", "Bearer tenant-alpha-secret"),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "unknown/rpc"),
        ],
        &unk_body,
    );
    assert_eq!(st, 404);
    let uj: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(uj["error"]["code"], -32601);

    // 8. Notification -> 202 Accepted with empty body
    let (st, _, body) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[
            ("Authorization", "Bearer tenant-alpha-secret"),
            ("Content-Type", "application/json"),
        ],
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert_eq!(st, 202);
    assert!(body.is_empty());

    // 9. True SSE Streaming response (`Content-Type: text/event-stream` + `X-Accel-Buffering: no`)
    //    AND `=?base64?...?=` encoded `Mcp-Name` header validation!
    let mut sse_meta = meta_with_tasks();
    sse_meta["progressToken"] = json!("prog-42");
    let call_body = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "_meta": sse_meta,
            "name": "kortral_solve_model",
            "arguments": {
                "variables": [{ "name": "x", "type": "integer", "lb": 0, "ub": 9 }],
                "objective": { "sense": "max", "terms": { "x": 5 } }
            }
        }
    })
    .to_string();
    // Base64("kortral_solve_model") = "a29ydHJhbF9zb2x2ZV9tb2RlbA=="
    let (st, head, sse_body) = raw_http(
        addr,
        "POST",
        "/mcp",
        &[
            ("Authorization", "Bearer tenant-alpha-secret"),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "tools/call"),
            ("Mcp-Name", "=?base64?a29ydHJhbF9zb2x2ZV9tb2RlbA==?="),
        ],
        &call_body,
    );
    assert_eq!(st, 200);
    assert!(head.contains("text/event-stream"));
    assert!(head.contains("X-Accel-Buffering: no"));
    let data_lines: Vec<Value> = sse_body
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(data_lines.len(), 2);
    assert_eq!(data_lines[0]["method"], "notifications/progress");
    assert_eq!(
        data_lines[1]["result"]["structuredContent"]["objective"],
        45.0
    );

    srv.shutdown();
}

#[test]
fn mcp_tasks_extension_async_solve_poll_cancel_and_tenant_isolation() {
    let srv = start_server(HttpConfig {
        bind: "127.0.0.1:0".into(),
        path: "/mcp".into(),
        auth_tokens: vec!["tenant-one".into(), "tenant-two".into()],
        ..HttpConfig::default()
    })
    .expect("start http mcp");
    let addr = srv.addr();

    let post_mcp =
        |token: &str, method: &str, name_hdr: Option<&str>, payload: Value| -> (u16, Value) {
            let mut hdrs = vec![
                ("Authorization", token),
                ("Content-Type", "application/json"),
                ("Accept", "application/json, text/event-stream"),
                ("MCP-Protocol-Version", "2026-07-28"),
                ("Mcp-Method", method),
            ];
            if let Some(nh) = name_hdr {
                hdrs.push(("Mcp-Name", nh));
            }
            let (st, _, body) = raw_http(addr, "POST", "/mcp", &hdrs, &payload.to_string());
            (st, serde_json::from_str(&body).unwrap())
        };

    // 1. Create an async MILP solve task as Tenant 1 (`resultType: "task"`)
    let (st, created) = post_mcp(
        "Bearer tenant-one",
        "tools/call",
        Some("kortral_solve_model"),
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "_meta": meta_with_tasks(),
                "name": "kortral_solve_model",
                "arguments": {
                    "variables": [
                        { "name": "a", "type": "integer", "lb": 0, "ub": 10 },
                        { "name": "b", "type": "integer", "lb": 0, "ub": 10 }
                    ],
                    "constraints": [
                        { "name": "cap", "terms": { "a": 2, "b": 3 }, "sense": "<=", "rhs": 25 }
                    ],
                    "objective": { "sense": "max", "terms": { "a": 15, "b": 22 } },
                    "async_task": true,
                    "time_limit_ms": 2000
                }
            }
        }),
    );
    assert_eq!(st, 200);
    assert_eq!(created["result"]["resultType"], "task");
    let task_id = created["result"]["taskId"].as_str().unwrap().to_string();
    assert!(task_id.starts_with("ktask_"));

    // 2. Tenant Isolation: Tenant 2 MUST NOT be able to poll Tenant 1's task!
    let (st2, stolen) = post_mcp(
        "Bearer tenant-two",
        "tasks/get",
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tasks/get",
            "params": { "_meta": meta_with_tasks(), "taskId": task_id }
        }),
    );
    assert_eq!(st2, 200);
    assert_eq!(stolen["error"]["code"], -32602);

    // 3. Tenant 1 polls `tasks/get` until `completed` and reads exact MILP result
    let mut final_task = Value::Null;
    for _ in 0..50 {
        let (pst, polled) = post_mcp(
            "Bearer tenant-one",
            "tasks/get",
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 12,
                "method": "tasks/get",
                "params": { "_meta": meta_with_tasks(), "taskId": task_id }
            }),
        );
        assert_eq!(pst, 200);
        assert_eq!(polled["result"]["resultType"], "complete");
        if polled["result"]["status"] == "completed" {
            final_task = polled["result"].clone();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(final_task["status"], "completed");
    let tool_res = &final_task["result"]["structuredContent"];
    assert_eq!(tool_res["status"], "Optimal");
    // True exact optimum for max 15a + 22b s.t. 2a + 3b <= 25, 0 <= a,b <= 10 is (a=8, b=3) -> 186.
    assert!((tool_res["objective"].as_f64().unwrap() - 186.0).abs() < 1e-4);

    // 4. Cooperative `tasks/update` + `tasks/cancel` on a multi-second 12-stop CVRP task
    let custs_12: Vec<Value> = [
        (20, 80, 7),
        (25, 75, 6),
        (15, 65, 8),
        (80, 85, 9),
        (85, 78, 6),
        (75, 70, 7),
        (82, 25, 8),
        (78, 18, 7),
        (68, 22, 6),
        (22, 20, 9),
        (18, 30, 5),
        (30, 15, 6),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(x, y, d))| json!({ "name": format!("S{i}"), "x": x, "y": y, "demand": d }))
    .collect();
    let (_, slow_created) = post_mcp(
        "Bearer tenant-one",
        "tools/call",
        Some("kortral_solve_vrp"),
        json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": {
                "_meta": meta_with_tasks(),
                "name": "kortral_solve_vrp",
                "arguments": {
                    "depot": { "x": 50, "y": 50 },
                    "capacity": 25,
                    "customers": custs_12,
                    "async_task": true,
                    "time_limit_ms": 3000
                }
            }
        }),
    );
    let cancel_id = slow_created["result"]["taskId"]
        .as_str()
        .unwrap()
        .to_string();
    let (ust, updated) = post_mcp(
        "Bearer tenant-one",
        "tasks/update",
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 14,
            "method": "tasks/update",
            "params": { "_meta": meta_with_tasks(), "taskId": cancel_id, "inputResponses": {} }
        }),
    );
    assert_eq!(ust, 200);
    assert_eq!(updated["result"]["resultType"], "complete");
    let (cst, canceled) = post_mcp(
        "Bearer tenant-one",
        "tasks/cancel",
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 15,
            "method": "tasks/cancel",
            "params": { "_meta": meta_with_tasks(), "taskId": cancel_id }
        }),
    );
    assert_eq!(cst, 200);
    assert_eq!(canceled["result"]["resultType"], "complete");
    let (_, after_cancel) = post_mcp(
        "Bearer tenant-one",
        "tasks/get",
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 16,
            "method": "tasks/get",
            "params": { "_meta": meta_with_tasks(), "taskId": cancel_id }
        }),
    );
    assert_eq!(after_cancel["result"]["status"], "cancelled");

    srv.shutdown();
}
