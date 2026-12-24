//! Native Zero-Dependency MCP `2026-07-28` Streamable HTTP Transport (`kortral --mcp-http`).
//!
//! Built directly on `std::net::TcpListener` with zero external HTTP crates and 100%
//! `#![forbid(unsafe_code)]`, designed for remote multi-tenant cloud AI agents:
//!
//! - **Single POST MCP endpoint** (default `http://127.0.0.1:8080/mcp`) + `GET /healthz`.
//! - **Strict DNS-rebinding protection:** Validates `Origin` on every request (`403 Forbidden` on
//!   disallowed origins; localhost-only by default, configurable via `--allow-origin`).
//! - **Multi-tenant Bearer Auth:** Optional `--auth-token` / `KORTRAL_MCP_AUTH_TOKEN` (supports
//!   multiple comma-separated tokens for tenant-isolated MCP Tasks) with constant-time comparison.
//! - **Spec-exact `2026-07-28` Header Validation (`-32020 HeaderMismatch`):**
//!   - Validates `MCP-Protocol-Version`, `Mcp-Method`, and `Mcp-Name` (including `=?base64?...?=`
//!     sentinel decoding per RFC 9110 / MCP `2026-07-28`) against the JSON-RPC body.
//!   - Returns `400 Bad Request` on `-32020` / `-32022`, `404 Not Found` on `-32601`,
//!     `405 Method Not Allowed` on `GET`/`DELETE` to `/mcp`, and `202 Accepted` on notifications.
//! - **Dual response modes:** Fast `application/json` OR `text/event-stream` SSE (`X-Accel-Buffering: no`)
//!   with request-scoped `notifications/progress` when requested by the client.

use crate::{Result, mcp};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

const DEFAULT_MAX_BODY_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
const DEFAULT_MAX_CONCURRENT: usize = 64;
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Configuration for the Kortral Streamable HTTP MCP server.
#[derive(Clone, Debug)]
pub struct HttpConfig {
    pub bind: String,
    pub path: String,
    /// Explicitly allowed `Origin` headers (or `["*"]`). Empty = strict localhost-only allowlist.
    pub allowed_origins: Vec<String>,
    /// Optional list of valid Bearer tokens (multi-tenant). Empty = no auth required.
    pub auth_tokens: Vec<String>,
    pub max_body_bytes: usize,
    pub max_concurrent: usize,
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8080".to_string(),
            path: "/mcp".to_string(),
            allowed_origins: Vec::new(),
            auth_tokens: Vec::new(),
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            max_concurrent: DEFAULT_MAX_CONCURRENT,
        }
    }
}

/// Handle to a running background Streamable HTTP MCP server (for clean embedding & testing).
pub struct HttpServerHandle {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl HttpServerHandle {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for HttpServerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Start the Streamable HTTP MCP server in a background thread and return its bound address handle.
pub fn start_server(cfg: HttpConfig) -> Result<HttpServerHandle> {
    let listener =
        TcpListener::bind(&cfg.bind).map_err(|e| format!("failed to bind {}: {e}", cfg.bind))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking: {e}"))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let active = Arc::new(AtomicUsize::new(0));
    let cfg = Arc::new(cfg);

    let join = std::thread::Builder::new()
        .name("kortral-mcp-http".into())
        .spawn(move || {
            while !stop_bg.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _peer)) => {
                        if stop_bg.load(Ordering::Acquire) {
                            break;
                        }
                        if active.load(Ordering::Acquire) >= cfg.max_concurrent {
                            let mut s = stream;
                            let _ = write_http_response(
                                &mut s,
                                503,
                                "Service Unavailable",
                                "application/json",
                                &[],
                                br#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"Server busy"}}"#,
                            );
                            continue;
                        }
                        let cfg_c = Arc::clone(&cfg);
                        let act_c = Arc::clone(&active);
                        act_c.fetch_add(1, Ordering::AcqRel);
                        let _ = std::thread::spawn(move || {
                            let _ = handle_connection(stream, &cfg_c);
                            act_c.fetch_sub(1, Ordering::AcqRel);
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;

    Ok(HttpServerHandle {
        addr,
        stop,
        join: Some(join),
    })
}

/// Run the Streamable HTTP MCP server in the foreground (CLI `kortral --mcp-http`).
pub fn serve_http(cfg: HttpConfig) -> Result<()> {
    let listener =
        TcpListener::bind(&cfg.bind).map_err(|e| format!("failed to bind {}: {e}", cfg.bind))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    eprintln!(
        "kortral MCP Streamable HTTP (2026-07-28 + Tasks) listening on http://{addr}{}",
        cfg.path
    );
    let active = Arc::new(AtomicUsize::new(0));
    let cfg = Arc::new(cfg);
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        if active.load(Ordering::Acquire) >= cfg.max_concurrent {
            let mut s = stream;
            let _ = write_http_response(
                &mut s,
                503,
                "Service Unavailable",
                "application/json",
                &[],
                br#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"Server busy"}}"#,
            );
            continue;
        }
        let cfg_c = Arc::clone(&cfg);
        let act_c = Arc::clone(&active);
        act_c.fetch_add(1, Ordering::AcqRel);
        let _ = std::thread::spawn(move || {
            let _ = handle_connection(stream, &cfg_c);
            act_c.fetch_sub(1, Ordering::AcqRel);
        });
    }
    Ok(())
}

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

enum ParseError {
    BadRequest(&'static str),
    PayloadTooLarge,
    Eof,
}

fn read_http_request(
    stream: &TcpStream,
    max_body: usize,
) -> std::result::Result<HttpRequest, ParseError> {
    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    let n = reader
        .read_line(&mut req_line)
        .map_err(|_| ParseError::Eof)?;
    if n == 0 {
        return Err(ParseError::Eof);
    }
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(ParseError::BadRequest("missing HTTP method"))?
        .to_string();
    let raw_target = parts
        .next()
        .ok_or(ParseError::BadRequest("missing HTTP target"))?;
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or(raw_target)
        .to_string();

    let mut headers = HashMap::new();
    for _ in 0..128 {
        let mut line = String::new();
        let hn = reader
            .read_line(&mut line)
            .map_err(|_| ParseError::BadRequest("header read error"))?;
        if hn == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let is_chunked = headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));

    let mut body = Vec::new();
    if is_chunked {
        loop {
            let mut sz_line = String::new();
            let sn = reader
                .read_line(&mut sz_line)
                .map_err(|_| ParseError::BadRequest("chunked read error"))?;
            if sn == 0 {
                break;
            }
            let sz_hex = sz_line.trim().split(';').next().unwrap_or("");
            let sz = usize::from_str_radix(sz_hex, 16)
                .map_err(|_| ParseError::BadRequest("invalid chunk size"))?;
            if sz == 0 {
                let mut trailer = String::new();
                let _ = reader.read_line(&mut trailer);
                break;
            }
            if body.len().saturating_add(sz) > max_body {
                return Err(ParseError::PayloadTooLarge);
            }
            let start = body.len();
            body.resize(start + sz, 0);
            reader
                .read_exact(&mut body[start..])
                .map_err(|_| ParseError::BadRequest("truncated chunk"))?;
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(cl_str) = headers.get("content-length") {
        let cl: usize = cl_str
            .parse()
            .map_err(|_| ParseError::BadRequest("invalid Content-Length"))?;
        if cl > max_body {
            return Err(ParseError::PayloadTooLarge);
        }
        body.resize(cl, 0);
        reader
            .read_exact(&mut body)
            .map_err(|_| ParseError::BadRequest("truncated request body"))?;
    }

    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    extra_headers: &[(&str, String)],
    body: &[u8],
) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    )?;
    if !content_type.is_empty() {
        write!(stream, "Content-Type: {content_type}\r\n")?;
    }
    for (k, v) in extra_headers {
        write!(stream, "{k}: {v}\r\n")?;
    }
    stream.write_all(b"\r\n")?;
    stream.write_all(body)?;
    stream.flush()
}

fn is_localhost_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let host = if let Some(after) = rest.strip_prefix('[') {
        after.split(']').next().unwrap_or("")
    } else {
        rest.split(':').next().unwrap_or("")
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn origin_allowed(origin: &str, cfg: &HttpConfig) -> bool {
    if cfg.allowed_origins.is_empty() {
        return is_localhost_origin(origin);
    }
    cfg.allowed_origins
        .iter()
        .any(|a| a == "*" || a.eq_ignore_ascii_case(origin))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Decode MCP `2026-07-28` `=?base64?...?=` header value sentinel (RFC 9110 safe transport).
fn decode_mcp_header_value(raw: &str) -> std::result::Result<String, &'static str> {
    if let Some(inner) = raw
        .strip_prefix("=?base64?")
        .and_then(|s| s.strip_suffix("?="))
    {
        let bytes = decode_base64(inner)?;
        String::from_utf8(bytes).map_err(|_| "invalid utf8 in base64 header")
    } else {
        if raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err("invalid control character in header value");
        }
        Ok(raw.to_string())
    }
}

fn decode_base64(s: &str) -> std::result::Result<Vec<u8>, &'static str> {
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return Err("invalid base64 length");
    }
    let val = |b: u8| -> std::result::Result<u8, &'static str> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 character"),
        }
    };
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

fn validate_streamable_headers(
    headers: &HashMap<String, String>,
    msg: &Value,
) -> std::result::Result<(), (u16, Value)> {
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params");
    let body_ver = params
        .and_then(|p| p.get("_meta"))
        .and_then(|m| m.get("io.modelcontextprotocol/protocolVersion"))
        .and_then(Value::as_str);
    let hdr_ver = headers.get("mcp-protocol-version").map(String::as_str);

    let err_mismatch = |detail: String| -> (u16, Value) {
        (
            400,
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32020, "message": format!("Header mismatch: {detail}") }
            }),
        )
    };

    // Validate protocol version header if present.
    if let Some(hv) = hdr_ver {
        if !mcp::SUPPORTED_VERSIONS.contains(&hv) {
            return Err((
                400,
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32022,
                        "message": "Unsupported protocol version",
                        "data": { "supported": mcp::SUPPORTED_VERSIONS, "requested": hv }
                    }
                }),
            ));
        }
        if let Some(bv) = body_ver
            && hv != bv
        {
            return Err(err_mismatch(format!(
                "MCP-Protocol-Version header '{hv}' does not match _meta protocolVersion '{bv}'"
            )));
        }
    }

    let is_modern = hdr_ver == Some(mcp::LATEST_PROTOCOL_VERSION)
        || body_ver == Some(mcp::LATEST_PROTOCOL_VERSION);

    if is_modern && hdr_ver.is_none() {
        return Err(err_mismatch(
            "missing required MCP-Protocol-Version header for 2026-07-28 request".into(),
        ));
    }

    // Validate Mcp-Method (required in 2026-07-28; validated whenever present in any era).
    match headers.get("mcp-method").map(String::as_str) {
        Some(hm) if hm != method => {
            return Err(err_mismatch(format!(
                "Mcp-Method header '{hm}' does not match body method '{method}'"
            )));
        }
        None if is_modern => {
            return Err(err_mismatch(
                "missing required Mcp-Method header for 2026-07-28 request".into(),
            ));
        }
        _ => {}
    }

    // Validate Mcp-Name for tools/call, resources/read, prompts/get (with =?base64?...?= decoding).
    let expected_name: Option<&str> = match method {
        "tools/call" | "prompts/get" => params.and_then(|p| p.get("name")).and_then(Value::as_str),
        "resources/read" => params.and_then(|p| p.get("uri")).and_then(Value::as_str),
        _ => None,
    };
    if let Some(exp) = expected_name {
        match headers.get("mcp-name").map(String::as_str) {
            Some(raw_hn) => {
                let decoded = decode_mcp_header_value(raw_hn)
                    .map_err(|e| err_mismatch(format!("invalid Mcp-Name header: {e}")))?;
                if decoded != exp {
                    return Err(err_mismatch(format!(
                        "Mcp-Name header '{decoded}' does not match body value '{exp}'"
                    )));
                }
            }
            None if is_modern => {
                return Err(err_mismatch(format!(
                    "missing required Mcp-Name header for '{method}'"
                )));
            }
            _ => {}
        }
    }

    Ok(())
}

fn handle_connection(mut stream: TcpStream, cfg: &HttpConfig) -> io::Result<()> {
    // On macOS and BSD, accepted sockets inherit non-blocking mode from the listener.
    stream.set_nonblocking(false)?;
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let req = match read_http_request(&stream, cfg.max_body_bytes) {
        Ok(r) => r,
        Err(ParseError::Eof) => return Ok(()),
        Err(ParseError::PayloadTooLarge) => {
            return write_http_response(
                &mut stream,
                413,
                "Payload Too Large",
                "application/json",
                &[],
                br#"{"jsonrpc":"2.0","error":{"code":-32600,"message":"Request body exceeds limit"}}"#,
            );
        }
        Err(ParseError::BadRequest(msg)) => {
            let body = json!({"jsonrpc":"2.0","error":{"code":-32600,"message":msg}}).to_string();
            return write_http_response(
                &mut stream,
                400,
                "Bad Request",
                "application/json",
                &[],
                body.as_bytes(),
            );
        }
    };

    // Spec Security #1: Validate Origin on every incoming connection (DNS rebinding guard).
    let mut cors_headers: Vec<(&str, String)> = Vec::new();
    if let Some(origin) = req.headers.get("origin") {
        if !origin_allowed(origin, cfg) {
            let body = br#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"Forbidden Origin"}}"#;
            return write_http_response(
                &mut stream,
                403,
                "Forbidden",
                "application/json",
                &[],
                body,
            );
        }
        cors_headers.push(("Access-Control-Allow-Origin", origin.clone()));
        cors_headers.push(("Vary", "Origin".to_string()));
    }

    // Liveness / readiness probe for cloud orchestrators (Kubernetes / Cloud Run / Docker).
    if req.path == "/healthz" && req.method == "GET" {
        let body = json!({
            "status": "ok",
            "service": "kortral-mcp",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": mcp::LATEST_PROTOCOL_VERSION,
            "extensions": [crate::mcp_tasks::TASKS_EXTENSION_ID]
        })
        .to_string();
        return write_http_response(
            &mut stream,
            200,
            "OK",
            "application/json",
            &cors_headers,
            body.as_bytes(),
        );
    }

    if req.path != cfg.path {
        return write_http_response(
            &mut stream,
            404,
            "Not Found",
            "application/json",
            &cors_headers,
            br#"{"error":"not found"}"#,
        );
    }

    // CORS preflight.
    if req.method == "OPTIONS" {
        cors_headers.push(("Access-Control-Allow-Methods", "POST, OPTIONS".into()));
        cors_headers.push((
            "Access-Control-Allow-Headers",
            "Content-Type, Accept, Authorization, MCP-Protocol-Version, Mcp-Method, Mcp-Name"
                .into(),
        ));
        return write_http_response(&mut stream, 204, "No Content", "", &cors_headers, b"");
    }

    // Per MCP 2026-07-28: GET and DELETE on the MCP endpoint MUST return 405 Method Not Allowed.
    if req.method != "POST" {
        cors_headers.push(("Allow", "POST, OPTIONS".into()));
        return write_http_response(
            &mut stream,
            405,
            "Method Not Allowed",
            "application/json",
            &cors_headers,
            br#"{"jsonrpc":"2.0","error":{"code":-32600,"message":"Only POST is supported on the MCP endpoint"}}"#,
        );
    }

    // Spec Security #3: Multi-tenant Bearer Authentication.
    let tenant: Option<String> = if !cfg.auth_tokens.is_empty() {
        let token = req
            .headers
            .get("authorization")
            .and_then(|h| {
                h.strip_prefix("Bearer ")
                    .or_else(|| h.strip_prefix("bearer "))
            })
            .map(str::trim);
        let matched = token.filter(|t| {
            cfg.auth_tokens
                .iter()
                .any(|allowed| constant_time_eq(allowed.as_bytes(), t.as_bytes()))
        });
        let Some(valid_tok) = matched else {
            cors_headers.push(("WWW-Authenticate", "Bearer".into()));
            return write_http_response(
                &mut stream,
                401,
                "Unauthorized",
                "application/json",
                &cors_headers,
                br#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"Unauthorized"}}"#,
            );
        };
        Some(valid_tok.to_string())
    } else {
        req.headers.get("x-tenant-id").cloned()
    };

    // Parse JSON-RPC message.
    let msg: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => {
            let body = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("Parse error: {e}") }
            })
            .to_string();
            return write_http_response(
                &mut stream,
                400,
                "Bad Request",
                "application/json",
                &cors_headers,
                body.as_bytes(),
            );
        }
    };

    // Notification (no `id`): return 202 Accepted with empty body per MCP 2026-07-28.
    if msg.get("id").is_none() {
        return write_http_response(&mut stream, 202, "Accepted", "", &cors_headers, b"");
    }

    // Validate Streamable HTTP metadata headers (-32020 HeaderMismatch / -32022 UnsupportedVersion).
    if let Err((code, err_body)) = validate_streamable_headers(&req.headers, &msg) {
        let raw = serde_json::to_string(&err_body).unwrap_or_default();
        return write_http_response(
            &mut stream,
            code,
            "Bad Request",
            "application/json",
            &cors_headers,
            raw.as_bytes(),
        );
    }

    // Check whether client explicitly wants SSE streaming (`Accept: text/event-stream` without `application/json`,
    // or carries `params._meta.progressToken` while accepting `text/event-stream`).
    let accept = req
        .headers
        .get("accept")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let wants_sse = accept.contains("text/event-stream")
        && (!accept.contains("application/json")
            || msg
                .get("params")
                .and_then(|p| p.get("_meta"))
                .and_then(|m| m.get("progressToken"))
                .is_some());

    if wants_sse {
        let progress_token = msg
            .get("params")
            .and_then(|p| p.get("_meta"))
            .and_then(|m| m.get("progressToken"))
            .cloned();
        // True streaming SSE: write headers & flush initial progress frame BEFORE solving.
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nX-Accel-Buffering: no\r\nConnection: close\r\n"
        )?;
        for (k, v) in &cors_headers {
            write!(stream, "{k}: {v}\r\n")?;
        }
        stream.write_all(b"\r\n")?;
        if let Some(tok) = progress_token {
            let notif = json!({
                "jsonrpc": "2.0",
                "method": "notifications/progress",
                "params": { "progressToken": tok, "progress": 0, "total": 1, "message": "Starting Kortral optimization..." }
            });
            write!(stream, "data: {notif}\n\n")?;
            stream.flush()?;
        }
        let resp = mcp::handle_message_with_tenant(&msg, tenant.as_deref())
            .unwrap_or_else(|| json!({"jsonrpc":"2.0","id":null,"result":{}}));
        let resp_str = serde_json::to_string(&resp).unwrap_or_default();
        write!(stream, "data: {resp_str}\n\n")?;
        return stream.flush();
    }

    let resp = mcp::handle_message_with_tenant(&msg, tenant.as_deref())
        .unwrap_or_else(|| json!({"jsonrpc":"2.0","id":null,"result":{}}));
    let raw = serde_json::to_string(&resp).unwrap_or_default();

    // Map spec-required HTTP error status codes:
    // -32601 (Method not found) -> 404 Not Found
    // -32022 (UnsupportedProtocolVersion) / -32020 (HeaderMismatch) -> 400 Bad Request
    let (status, reason) = match resp
        .get("error")
        .and_then(|e| e.get("code"))
        .and_then(Value::as_i64)
    {
        Some(-32601) => (404, "Not Found"),
        Some(-32022 | -32020) => (400, "Bad Request"),
        _ => (200, "OK"),
    };

    write_http_response(
        &mut stream,
        status,
        reason,
        "application/json",
        &cors_headers,
        raw.as_bytes(),
    )
}
