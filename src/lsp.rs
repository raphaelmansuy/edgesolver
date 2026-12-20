//! Zero-Dependency Language Server Protocol (LSP 3.17) server for Hexaly Modeler (`.hxm`).
//!
//! Launches via `edgesolver --lsp` over standard `Content-Length` JSON-RPC 2.0 stdio,
//! reusing ZZ Solver's exact `.hxm` parser & compiler (`crate::hxm`) as the Single Source
//! of Truth for live diagnostics, hover documentation, autocompletion, and document symbols!
use crate::hxm;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, BufRead, Read, Write},
};

struct BuiltinDoc {
    name: &'static str,
    kind: u8, // LSP CompletionItemKind: 3=Function, 9=Module, 14=Keyword
    detail: &'static str,
    doc: &'static str,
}

const BUILTINS: &[BuiltinDoc] = &[
    BuiltinDoc {
        name: "bool",
        kind: 3,
        detail: "bool() -> decision in {0, 1}",
        doc: "Declare a binary `{0, 1}` decision variable (`x <- bool();`).",
    },
    BuiltinDoc {
        name: "int",
        kind: 3,
        detail: "int(lo, hi) -> integer decision",
        doc: "Declare an integer decision variable bounded in `[lo, hi]`.",
    },
    BuiltinDoc {
        name: "float",
        kind: 3,
        detail: "float(lo, hi) -> continuous decision",
        doc: "Declare a continuous real decision variable bounded in `[lo, hi]`.",
    },
    BuiltinDoc {
        name: "list",
        kind: 3,
        detail: "list(n) -> permutation/sequence of 0..n-1",
        doc: "Declare a list (route or machine sequence) decision variable over `0...n`.",
    },
    BuiltinDoc {
        name: "set",
        kind: 3,
        detail: "set(n) -> subset of 0..n-1",
        doc: "Declare a set decision variable over `0...n`.",
    },
    BuiltinDoc {
        name: "interval",
        kind: 3,
        detail: "interval(lo, hi) -> scheduling interval [start, end]",
        doc: "Declare a scheduling interval decision with `start` and `end` in `[lo, hi]`.",
    },
    BuiltinDoc {
        name: "partition",
        kind: 3,
        detail: "partition[k in 0...K](seq[k])",
        doc: "Lifted structural constraint enforcing that `seq[0..K]` partition `0...N` (disjoint + full cover).",
    },
    BuiltinDoc {
        name: "disjoint",
        kind: 3,
        detail: "disjoint(a, b, ...)",
        doc: "Enforce pairwise disjointness across lists, sets, or scheduling intervals.",
    },
    BuiltinDoc {
        name: "cover",
        kind: 3,
        detail: "cover(a, b, ...)",
        doc: "Enforce full coverage of the universe `0...N` across lists or sets.",
    },
    BuiltinDoc {
        name: "distinct",
        kind: 3,
        detail: "distinct(x0, x1, ...)",
        doc: "Lifted `AllDifferent` global constraint requiring all arguments to take pairwise distinct values.",
    },
    BuiltinDoc {
        name: "cumulative",
        kind: 3,
        detail: "cumulative(intervals, heights, capacity)",
        doc: "Lifted RCPSP cumulative resource constraint enforcing peak height `<= capacity` at every time point.",
    },
    BuiltinDoc {
        name: "constraint",
        kind: 14,
        detail: "constraint <expr>;",
        doc: "Add a hard mathematical constraint to the optimization model.",
    },
    BuiltinDoc {
        name: "minimize",
        kind: 14,
        detail: "minimize <expr>;",
        doc: "Register a minimization objective (lexicographic in declaration order).",
    },
    BuiltinDoc {
        name: "maximize",
        kind: 14,
        detail: "maximize <expr>;",
        doc: "Register a maximization objective (lexicographic in declaration order).",
    },
    BuiltinDoc {
        name: "sum",
        kind: 3,
        detail: "sum[i in lo...hi](expr) | sum(coll, i => expr)",
        doc: "Summation reduction (automatically lifted to O(1) `ListSumTable` / `ListArcSum` / `ListTwLate` when applicable).",
    },
    BuiltinDoc {
        name: "array",
        kind: 3,
        detail: "array(lo...hi, (i, prev) => expr)",
        doc: "Recursive dynamic array scan (automatically lifted to O(1) `TwScan` / `PrefixScan` for VRP time windows & cumulative loads).",
    },
    BuiltinDoc {
        name: "count",
        kind: 3,
        detail: "count(collection) -> cardinality",
        doc: "Return the dynamic cardinality/length of a list, set, or array.",
    },
    BuiltinDoc {
        name: "math",
        kind: 9,
        detail: "use math;",
        doc: "Standard math module (`PI`, `E`, `sin`, `cos`, `tan`, `tanh`, `atan`, `atan2`, `exp`, `log`, `sqrt`, `cbrt`, `hypot`, `floor`, `ceil`, `round`).",
    },
    BuiltinDoc {
        name: "json",
        kind: 9,
        detail: "use json;",
        doc: "Standard JSON module (`json.parse(str)`, `json.stringify(val)`).",
    },
    BuiltinDoc {
        name: "string",
        kind: 9,
        detail: "use string;",
        doc: "Standard string manipulation module (`split`, `trim`, `contains`, `replace`, `startsWith`, `endsWith`).",
    },
    BuiltinDoc {
        name: "io",
        kind: 9,
        detail: "io.openRead(path) | io.openWrite(path)",
        doc: "Standard I/O stream module for reading instance files in `input()` and writing solutions in `output()`.",
    },
];

/// Parse ZZ error format `"line:col: message"` (1-based) into 0-based `(line, col, msg)`.
fn parse_error_location(err: &str) -> (u32, u32, String) {
    let mut parts = err.splitn(3, ':');
    if let (Some(l), Some(c), Some(rest)) = (parts.next(), parts.next(), parts.next())
        && let (Ok(line), Ok(col)) = (l.trim().parse::<u32>(), c.trim().parse::<u32>())
    {
        return (
            line.saturating_sub(1),
            col.saturating_sub(1),
            rest.trim().to_string(),
        );
    }
    (0, 0, err.to_string())
}

/// Extract identifier token under `(line, character)` (both 0-based).
fn word_at(text: &str, line: u32, character: u32) -> Option<String> {
    let row = text.lines().nth(line as usize)?;
    let bytes = row.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let idx = (character as usize).min(bytes.len().saturating_sub(1));
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let pos = if is_id(bytes[idx]) {
        idx
    } else if idx > 0 && is_id(bytes[idx - 1]) {
        idx - 1
    } else {
        return None;
    };
    let mut start = pos;
    while start > 0 && is_id(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = pos + 1;
    while end < bytes.len() && is_id(bytes[end]) {
        end += 1;
    }
    Some(row[start..end].to_string())
}

/// Compute LSP diagnostics for an `.hxm` document using ZZ's real parser & compiler!
pub fn diagnose_hxm(text: &str) -> Vec<Value> {
    // 1. Always check syntax via `hxm::Template::parse` (zero I/O!).
    let prog = match hxm::Template::parse(text) {
        Ok(p) => p,
        Err(err) => {
            let (line, col, msg) = parse_error_location(&err);
            return vec![json!({
                "range": {
                    "start": { "line": line, "character": col },
                    "end": { "line": line, "character": col + 1 }
                },
                "severity": 1,
                "source": "edgesolver-hxm",
                "message": msg
            })];
        }
    };
    // 2. If script does not depend on external `inFileName` I/O, also run full semantic compile check!
    if !text.contains("inFileName") && !text.contains("openRead") {
        let globals = BTreeMap::new();
        let strings = BTreeMap::new();
        if let Err(err) = prog.bind_with_limit(&globals, &strings, None, 250_000) {
            let (line, col, msg) = parse_error_location(&err);
            return vec![json!({
                "range": {
                    "start": { "line": line, "character": col },
                    "end": { "line": line, "character": col + 1 }
                },
                "severity": 1,
                "source": "edgesolver-hxm",
                "message": msg
            })];
        }
    }
    Vec::new()
}

/// Scan top-level `function <name>(...)` declarations for LSP `documentSymbol`.
fn extract_symbols(text: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("function ")
            && let Some(name) = rest.split(['(', ' ', '\t']).next()
            && !name.is_empty()
        {
            let col = line.find(name).unwrap_or(0) as u32;
            let l = i as u32;
            out.push(json!({
                "name": name,
                "kind": 12, // Function
                "range": {
                    "start": { "line": l, "character": 0 },
                    "end": { "line": l, "character": line.len() as u32 }
                },
                "selectionRange": {
                    "start": { "line": l, "character": col },
                    "end": { "line": l, "character": col + name.len() as u32 }
                }
            }));
        }
    }
    out
}

/// Stateful, transport-agnostic `.hxm` LSP 3.17 Server (directly unit-testable!).
#[derive(Default)]
pub struct LspServer {
    docs: HashMap<String, String>,
    pub shutdown_requested: bool,
}

impl LspServer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one JSON-RPC 2.0 message, returning zero or more outgoing JSON-RPC messages
    /// (responses and/or `publishDiagnostics` notifications).
    pub fn handle(&mut self, msg: &Value) -> Vec<Value> {
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params");

        match method {
            "initialize" => {
                if let Some(id) = id {
                    return vec![json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "capabilities": {
                                "textDocumentSync": 1,
                                "hoverProvider": true,
                                "completionProvider": {
                                    "triggerCharacters": [".", "<"]
                                },
                                "documentSymbolProvider": true
                            },
                            "serverInfo": {
                                "name": "edgesolver-lsp",
                                "version": env!("CARGO_PKG_VERSION")
                            }
                        }
                    })];
                }
            }
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(id) = id {
                    return vec![json!({ "jsonrpc": "2.0", "id": id, "result": Value::Null })];
                }
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.and_then(|p| p.get("textDocument"))
                    && let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(Value::as_str),
                        td.get("text").and_then(Value::as_str),
                    )
                {
                    self.docs.insert(uri.to_string(), text.to_string());
                    let diags = diagnose_hxm(text);
                    return vec![json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": diags }
                    })];
                }
            }
            "textDocument/didChange" => {
                if let Some(p) = params
                    && let Some(uri) = p
                        .get("textDocument")
                        .and_then(|t| t.get("uri"))
                        .and_then(Value::as_str)
                    && let Some(text) = p
                        .get("contentChanges")
                        .and_then(Value::as_array)
                        .and_then(|a| a.last())
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)
                {
                    self.docs.insert(uri.to_string(), text.to_string());
                    let diags = diagnose_hxm(text);
                    return vec![json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": diags }
                    })];
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|t| t.get("uri"))
                    .and_then(Value::as_str)
                {
                    self.docs.remove(uri);
                    return vec![json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": [] }
                    })];
                }
            }
            "textDocument/hover" => {
                if let Some(id) = id {
                    let result = params
                        .and_then(|p| {
                            let uri = p.get("textDocument")?.get("uri")?.as_str()?;
                            let line = p.get("position")?.get("line")?.as_u64()? as u32;
                            let ch = p.get("position")?.get("character")?.as_u64()? as u32;
                            let text = self.docs.get(uri)?;
                            let word = word_at(text, line, ch)?;
                            let doc = BUILTINS.iter().find(|b| b.name == word)?;
                            Some(json!({
                                "contents": {
                                    "kind": "markdown",
                                    "value": format!("```hxm\n{}\n```\n\n{}", doc.detail, doc.doc)
                                }
                            }))
                        })
                        .unwrap_or(Value::Null);
                    return vec![json!({ "jsonrpc": "2.0", "id": id, "result": result })];
                }
            }
            "textDocument/completion" => {
                if let Some(id) = id {
                    let items: Vec<Value> = BUILTINS
                        .iter()
                        .map(|b| {
                            json!({
                                "label": b.name,
                                "kind": b.kind,
                                "detail": b.detail,
                                "documentation": b.doc
                            })
                        })
                        .collect();
                    return vec![json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "isIncomplete": false, "items": items }
                    })];
                }
            }
            "textDocument/documentSymbol" => {
                if let Some(id) = id {
                    let syms = params
                        .and_then(|p| p.get("textDocument")?.get("uri")?.as_str())
                        .and_then(|uri| self.docs.get(uri))
                        .map(|t| extract_symbols(t))
                        .unwrap_or_default();
                    return vec![json!({ "jsonrpc": "2.0", "id": id, "result": syms })];
                }
            }
            _ => {
                if let Some(id) = id {
                    return vec![json!({ "jsonrpc": "2.0", "id": id, "result": Value::Null })];
                }
            }
        }
        Vec::new()
    }
}

/// Run the LSP server over stdin/stdout using standard `Content-Length: N\r\n\r\n` framing.
pub fn serve_stdio() -> crate::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    let mut server = LspServer::new();

    loop {
        let mut content_len: Option<usize> = None;
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some(rest) = trimmed
                .strip_prefix("Content-Length:")
                .or_else(|| trimmed.strip_prefix("content-length:"))
            {
                content_len = rest.trim().parse::<usize>().ok();
            }
        }
        let Some(len) = content_len else {
            continue;
        };
        let mut body = vec![0u8; len];
        reader.read_exact(&mut body).map_err(|e| e.to_string())?;
        let Ok(msg) = serde_json::from_slice::<Value>(&body) else {
            continue;
        };
        if msg.get("method").and_then(Value::as_str) == Some("exit") {
            return Ok(());
        }
        for resp in server.handle(&msg) {
            let bytes = serde_json::to_vec(&resp).map_err(|e| e.to_string())?;
            write!(writer, "Content-Length: {}\r\n\r\n", bytes.len()).map_err(|e| e.to_string())?;
            writer.write_all(&bytes).map_err(|e| e.to_string())?;
            writer.flush().map_err(|e| e.to_string())?;
        }
    }
}
