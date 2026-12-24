//! Native Zero-Dependency Model Context Protocol (MCP) Server for Kortral (`kortral --mcp`).
//!
//! Implements the **current December 2026 MCP `2026-07-28` specification** as a **Dual-Era Server**:
//! - **Modern stateless mode (`2026-07-28`):**
//!   - Mandatory `server/discover` RPC advertising `supportedVersions`, `capabilities`, `instructions`,
//!     `_meta["io.modelcontextprotocol/serverInfo"]`, `ttlMs`, and `cacheScope`.
//!   - Per-request `_meta["io.modelcontextprotocol/protocolVersion"]` validation with exact spec
//!     `UnsupportedProtocolVersionError` (`code: -32022`, `data: { supported, requested }`).
//!   - Required `resultType: "complete"` on every result (SEP-2322) and `CacheableResult` fields
//!     (`ttlMs`, `cacheScope: "public"`) on discovery/list/read results (SEP-2549).
//!   - Compact, deterministic `tools/list` (< 6.5 KB to protect agent context windows) with `title`,
//!     JSON Schema 2020-12 `inputSchema` & `outputSchema`, `structuredContent` + text `content`, and
//!     spec-exact protocol vs. execution error handling (`-32602` for unknown tool / resource;
//!     `isError: true` without `structuredContent` for recoverable modeling feedback).
//! - **Legacy handshake compatibility (`2025-11-25`..`2024-11-05`):**
//!   - Supports `initialize`, `notifications/initialized`, and `ping` seamlessly on the same process.

use crate::{Result, agent, mcp_tasks};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

pub const LATEST_PROTOCOL_VERSION: &str = "2026-07-28";
pub const SUPPORTED_VERSIONS: &[&str] = &[
    "2026-07-28",
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];
const LEGACY_LATEST_VERSION: &str = "2025-11-25";
const CACHE_TTL_MS: u64 = 3_600_000;

const SERVER_INSTRUCTIONS: &str = "\
Kortral is a pure-safe-Rust multi-paradigm mathematical optimization engine. \
Use `kortral_solve_model` for LP/MILP with named JSON variables/constraints (returns `binding_constraints`; set `include_slacks` or `compute_duals` for slacks & LP shadow prices). \
On `Infeasible`, immediately call `kortral_diagnose_iis` with the same model. \
Use `kortral_pareto_sweep` (ε-constraint) for 2-objective trade-offs, `kortral_solve_vrp` for CVRP, and `kortral_check_hxm` + `kortral_solve_text` for `.hxm`/`.fzn`/`.lp`/`.mps`/`.nl`. \
Always report exact status, objective, dual_bound, gap_pct, and violation.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Framing {
    NewlineJson,
    ContentLength,
}

fn server_info_meta() -> Value {
    json!({
        "io.modelcontextprotocol/serverInfo": {
            "name": "kortral",
            "title": "Kortral Mathematical Optimization Engine",
            "version": env!("CARGO_PKG_VERSION"),
            "websiteUrl": "https://github.com/raphaelmansuy/kortral"
        }
    })
}

fn server_capabilities() -> Value {
    json!({
        "tools": { "listChanged": false },
        "resources": { "listChanged": false },
        "prompts": { "listChanged": false },
        "extensions": {
            "io.modelcontextprotocol/tasks": {}
        }
    })
}

fn read_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<(Value, Framing)>> {
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('{') {
            let val: Value = serde_json::from_str(trimmed)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            return Ok(Some((val, Framing::NewlineJson)));
        }
        let mut content_len: Option<usize> = None;
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_len = rest.trim().parse::<usize>().ok();
        }
        loop {
            let mut hdr = String::new();
            let hn = reader.read_line(&mut hdr)?;
            if hn == 0 || hdr == "\r\n" || hdr == "\n" {
                break;
            }
            if let Some(rest) = hdr.trim().strip_prefix("Content-Length:") {
                content_len = rest.trim().parse::<usize>().ok();
            }
        }
        let len = content_len
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length"))?;
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf)?;
        let val: Value = serde_json::from_slice(&buf)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        return Ok(Some((val, Framing::ContentLength)));
    }
}

fn write_frame<W: Write>(writer: &mut W, msg: &Value, framing: Framing) -> io::Result<()> {
    let body =
        serde_json::to_string(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    match framing {
        Framing::NewlineJson => {
            writer.write_all(body.as_bytes())?;
            writer.write_all(b"\n")?;
        }
        Framing::ContentLength => {
            write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
        }
    }
    writer.flush()
}

/// Compact named-model JSON Schema properties shared across LP/MILP tools (token-efficient).
fn compact_model_props() -> serde_json::Map<String, Value> {
    json!({
        "variables": {
            "type": "array",
            "minItems": 1,
            "items": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" },
                    "type": { "type": "string", "enum": ["continuous", "integer", "binary"] },
                    "lb": { "type": "number" },
                    "ub": { "type": "number" }
                }
            }
        },
        "constraints": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["terms"],
                "properties": {
                    "name": { "type": "string" },
                    "terms": { "type": "object", "additionalProperties": { "type": "number" } },
                    "sense": { "type": "string", "enum": ["<=", ">=", "="] },
                    "rhs": { "type": "number" },
                    "lb": { "type": "number" },
                    "ub": { "type": "number" }
                }
            }
        },
        "objective": {
            "type": "object",
            "required": ["sense", "terms"],
            "properties": {
                "sense": { "type": "string", "enum": ["min", "max"] },
                "terms": { "type": "object", "additionalProperties": { "type": "number" } },
                "offset": { "type": "number" }
            }
        }
    })
    .as_object()
    .cloned()
    .unwrap_or_default()
}

fn readonly_annotations() -> Value {
    json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    })
}

fn tools_list() -> Value {
    let mut solve_props = compact_model_props();
    solve_props.insert("time_limit_ms".into(), json!({ "type": "number" }));
    solve_props.insert("seed".into(), json!({ "type": "integer" }));
    solve_props.insert("nonzero_only".into(), json!({ "type": "boolean" }));
    solve_props.insert("compute_duals".into(), json!({ "type": "boolean" }));
    solve_props.insert("include_slacks".into(), json!({ "type": "boolean" }));
    solve_props.insert("emit_lean4_cert".into(), json!({ "type": "boolean" }));
    solve_props.insert("async_task".into(), json!({ "type": "boolean" }));

    let mut iis_props = compact_model_props();
    iis_props.insert("time_limit_ms".into(), json!({ "type": "number" }));

    let mut pareto_props = compact_model_props();
    pareto_props.insert("objective".into(), json!({ "$ref": "#/$defs/obj" }));
    pareto_props.insert(
        "secondary_objective".into(),
        json!({ "$ref": "#/$defs/obj" }),
    );
    pareto_props.insert(
        "steps".into(),
        json!({ "type": "integer", "minimum": 2, "maximum": 25 }),
    );
    pareto_props.insert("time_limit_ms".into(), json!({ "type": "number" }));
    pareto_props.insert("seed".into(), json!({ "type": "integer" }));
    pareto_props.insert("nonzero_only".into(), json!({ "type": "boolean" }));

    let obj_def = json!({
        "type": "object",
        "required": ["sense", "terms"],
        "properties": {
            "sense": { "type": "string", "enum": ["min", "max"] },
            "terms": { "type": "object", "additionalProperties": { "type": "number" } },
            "offset": { "type": "number" }
        }
    });

    let ro = readonly_annotations();

    // Deterministic tool ordering maximizes client caching & LLM prompt-cache hits (MCP 2026-07-28).
    json!({
        "resultType": "complete",
        "ttlMs": CACHE_TTL_MS,
        "cacheScope": "public",
        "_meta": server_info_meta(),
        "tools": [
            {
                "name": "kortral_solve_model",
                "title": "Find the best plan",
                "description": "Find the best plan for amounts, whole numbers and yes-or-no choices with straight-line rules (LP/MILP). Use `values` only if status is Optimal (proven) or Feasible (no proof) and violation <= 1e-6. Options: `include_slacks` (use and room of each rule), `compute_duals` (worth of one more unit; continuous variables only).",
                "inputSchema": {
                    "type": "object",
                    "required": ["variables", "objective"],
                    "properties": solve_props
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["status", "violation", "values", "binding_constraints", "wall_ms"]
                },
                "annotations": ro
            },
            {
                "name": "kortral_diagnose_iis",
                "title": "Find the rules that clash",
                "description": "Find a smallest group of rules and limits that cannot all be kept (IIS). Call it with the same model when `kortral_solve_model` returns `Infeasible`.",
                "inputSchema": {
                    "type": "object",
                    "required": ["variables", "objective"],
                    "properties": iis_props
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["status", "wall_ms"]
                },
                "annotations": ro
            },
            {
                "name": "kortral_pareto_sweep",
                "title": "Compare two goals",
                "description": "Compare two goals, such as cost and speed. Returns plans from best on goal 1 to best on goal 2; none is worse than another on both.",
                "inputSchema": {
                    "type": "object",
                    "$defs": { "obj": obj_def },
                    "required": ["variables", "objective", "secondary_objective"],
                    "properties": pareto_props
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["status", "num_pareto_points", "pareto_points", "wall_ms"]
                },
                "annotations": ro
            },
            {
                "name": "kortral_solve_vrp",
                "title": "Plan delivery routes",
                "description": "Plan routes for vehicles with a capacity. `verified` means everyone is served and no vehicle is overloaded, not that the routes are proven shortest. Straight-line distances; no time windows. 300-500 ms is enough below 30 stops.",
                "inputSchema": {
                    "type": "object",
                    "required": ["depot", "customers", "capacity"],
                    "properties": {
                        "depot": {
                            "type": "object",
                            "required": ["x", "y"],
                            "properties": { "name": { "type": "string" }, "x": { "type": "number" }, "y": { "type": "number" } }
                        },
                        "customers": {
                            "type": "array",
                            "minItems": 1,
                            "items": {
                                "type": "object",
                                "required": ["name", "x", "y", "demand"],
                                "properties": { "name": { "type": "string" }, "x": { "type": "number" }, "y": { "type": "number" }, "demand": { "type": "integer", "minimum": 0 } }
                            }
                        },
                        "capacity": { "type": "integer", "minimum": 1 },
                        "time_limit_ms": { "type": "number" }
                    }
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["verified", "total_distance", "num_routes", "routes", "wall_ms"]
                },
                "annotations": ro
            },
            {
                "name": "kortral_solve_text",
                "title": "Solve a model file",
                "description": "Solve a model written as text: 'hxm' (formulas and curves), 'fzn' (FlatZinc: schedules, rosters), 'lp', 'mps' or 'nl'. For lp/mps, `diagnose_iis` finds clashing rules and `emit_vipr` adds a checkable proof.",
                "inputSchema": {
                    "type": "object",
                    "required": ["format", "source"],
                    "properties": {
                        "format": { "type": "string", "enum": ["hxm", "lp", "mps", "nl", "fzn"] },
                        "source": { "type": "string", "minLength": 1 },
                        "input_data": { "type": "string" },
                        "time_limit_ms": { "type": "number" },
                        "seed": { "type": "integer" },
                        "diagnose_iis": { "type": "boolean" },
                        "emit_vipr": { "type": "boolean" },
                        "async_task": { "type": "boolean" }
                    }
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["wall_ms"]
                },
                "annotations": ro
            },
            {
                "name": "kortral_check_hxm",
                "title": "Check an HXM model",
                "description": "Check an HXM model without solving it. Returns its size, or the line and column of a mistake with a hint.",
                "inputSchema": {
                    "type": "object",
                    "required": ["source"],
                    "properties": {
                        "source": { "type": "string" },
                        "input_data": { "type": "string" }
                    }
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["ok"]
                },
                "annotations": ro
            },
            {
                "name": "kortral_capabilities",
                "title": "List what Kortral supports",
                "description": "List the version, formats, tools and time limits.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["name", "version", "safe_rust", "formats", "mcp_tools"]
                },
                "annotations": ro
            }
        ]
    })
}

fn resources_list() -> Value {
    json!({
        "resultType": "complete",
        "ttlMs": CACHE_TTL_MS,
        "cacheScope": "public",
        "_meta": server_info_meta(),
        "resources": [
            {
                "uri": "kortral://guide/modeling",
                "name": "How to use Kortral",
                "description": "Which tool to use and how to check an answer.",
                "mimeType": "text/markdown"
            },
            {
                "uri": "kortral://guide/hxm-syntax",
                "name": "HXM quick reference",
                "description": "How to write HXM models with formulas and curves.",
                "mimeType": "text/markdown"
            },
            {
                "uri": "kortral://examples/milp-json",
                "name": "Example: tables and chairs",
                "description": "A complete input for kortral_solve_model.",
                "mimeType": "application/json"
            },
            {
                "uri": "kortral://examples/vrp-json",
                "name": "Example: delivery routes",
                "description": "A complete input for kortral_solve_vrp.",
                "mimeType": "application/json"
            }
        ]
    })
}

fn read_resource(uri: &str) -> Result<Value> {
    let (mime, text) = match uri {
        "kortral://guide/modeling" => (
            "text/markdown",
            "# How to use Kortral\n\n\
             1. **List the model in words first:** decisions, one goal, every rule. Ask about anything unclear.\n\
             2. **Amounts, whole numbers, yes-or-no choices:** `kortral_solve_model`. Name every rule after its owner. Read `binding_constraints` to see what limits the plan.\n\
             3. **Impossible?** Never guess why. Call `kortral_diagnose_iis` with the same model, explain the clash, and offer ways out.\n\
             4. **Two goals:** `kortral_pareto_sweep`.\n\
             5. **Vehicles and stops:** `kortral_solve_vrp`. The routes are good, not proven shortest.\n\
             6. **Order and time:** `kortral_solve_text` with format `fzn`. **Curves:** `kortral_check_hxm`, then `kortral_solve_text` with format `hxm`.\n\
             7. **Check the answer:** use the plan only if `status` is `Optimal` or `Feasible` and `violation` is at most 1e-6. Say \"proven best\" only for `Optimal`.\n\
             8. **Limits:** use the real maximum in on/off rules, never a huge number.\n",
        ),
        "kortral://guide/hxm-syntax" => (
            "text/markdown",
            "# HXM quick reference\n\n\
             - Lists use **braces**: `{1, 2, 3}`, inside `function input()`.\n\
             - Loops use **three dots** and leave out the end: `for [i in 0...n] { x[i] <- bool(); }`.\n\
             - Decisions: `bool()`, `int(low, high)`, `float(low, high)`, `list(n)`, `set(n)`, `interval(low, high)`.\n\
             - Goal: `minimize expression;` or `maximize expression;`.\n\
             - Rules: `constraint expression <= number;` (also `>=`, `==`, `distinct(...)`, `partition[...]`, `cumulative(...)`).\n\
             - Check a model with `kortral_check_hxm` before you solve it.\n",
        ),
        "kortral://examples/milp-json" => (
            "application/json",
            r#"{
  "variables": [
    { "name": "tables", "type": "integer", "lb": 0, "ub": 40 },
    { "name": "chairs", "type": "integer", "lb": 0, "ub": 80 }
  ],
  "constraints": [
    { "name": "labor", "terms": { "tables": 2, "chairs": 1 }, "sense": "<=", "rhs": 100 },
    { "name": "wood",  "terms": { "tables": 1, "chairs": 1 }, "sense": "<=", "rhs": 80 }
  ],
  "objective": { "sense": "max", "terms": { "tables": 40, "chairs": 30 } },
  "include_slacks": true,
  "time_limit_ms": 2000
}"#,
        ),
        "kortral://examples/vrp-json" => (
            "application/json",
            r#"{
  "depot": { "name": "Hub", "x": 50, "y": 50 },
  "capacity": 20,
  "customers": [
    { "name": "NorthA", "x": 45, "y": 80, "demand": 8 },
    { "name": "NorthB", "x": 55, "y": 82, "demand": 9 },
    { "name": "SouthA", "x": 48, "y": 20, "demand": 10 },
    { "name": "SouthB", "x": 56, "y": 18, "demand": 7 }
  ],
  "time_limit_ms": 400
}"#,
        ),
        other => return Err(format!("unknown resource URI '{other}'")),
    };
    Ok(json!({
        "resultType": "complete",
        "ttlMs": CACHE_TTL_MS,
        "cacheScope": "public",
        "_meta": server_info_meta(),
        "contents": [{ "uri": uri, "mimeType": mime, "text": text }]
    }))
}

fn prompts_list() -> Value {
    json!({
        "resultType": "complete",
        "ttlMs": CACHE_TTL_MS,
        "cacheScope": "public",
        "_meta": server_info_meta(),
        "prompts": [
            {
                "name": "formulate-and-solve",
                "title": "Solve a planning problem",
                "description": "Turn a problem in words into a model, solve it, and explain the plan.",
                "arguments": [
                    { "name": "problem", "description": "The problem in words: what you can decide, what you want, and the rules.", "required": true }
                ]
            },
            {
                "name": "debug-infeasible",
                "title": "Why is this impossible?",
                "description": "Find out why a model is impossible and suggest ways out.",
                "arguments": [
                    { "name": "model_json", "description": "The model that was sent to kortral_solve_model, as JSON.", "required": true }
                ]
            },
            {
                "name": "pareto-tradeoff",
                "title": "Compare two goals",
                "description": "Show the choices between two goals that pull against each other.",
                "arguments": [
                    { "name": "problem", "description": "The problem in words, with both goals.", "required": true }
                ]
            }
        ]
    })
}

fn get_prompt(name: &str, args: &Value) -> Result<Value> {
    let text = match name {
        "formulate-and-solve" => {
            let problem = args
                .get("problem")
                .and_then(Value::as_str)
                .unwrap_or("(provide problem description)");
            format!(
                "Solve this planning problem with the Kortral tools.\n\
                 1. List the decisions, the goal and every rule in words. Ask about anything unclear.\n\
                 2. Solve with `kortral_solve_model` (or `kortral_solve_vrp` for routes, `kortral_solve_text` for schedules and curves). Do not calculate the answer yourself.\n\
                 3. Use the plan only if `status` is `Optimal` or `Feasible` and `violation <= 1e-6`. Report the score, `gap_pct` and `binding_constraints`.\n\
                 4. If the status is `Infeasible`, call `kortral_diagnose_iis` with the same model and explain which rules clash.\n\n\
                 Problem:\n{problem}"
            )
        }
        "debug-infeasible" => {
            let model = args
                .get("model_json")
                .and_then(Value::as_str)
                .unwrap_or("{}");
            format!(
                "This model is impossible. Call `kortral_diagnose_iis` with it. \
                 Explain in plain words which rules and limits clash, offer two or three small changes that would help, \
                 and test each one by solving again with `kortral_solve_model`.\n\n\
                 Model:\n{model}"
            )
        }
        "pareto-tradeoff" => {
            let problem = args
                .get("problem")
                .and_then(Value::as_str)
                .unwrap_or("(provide competing objectives)");
            format!(
                "Write a model with both goals and call `kortral_pareto_sweep` with steps=7. \
                 Show the plans in a short table, from best on the first goal to best on the second, \
                 and point out where a small loss on one goal brings a large gain on the other.\n\n\
                 Problem:\n{problem}"
            )
        }
        other => return Err(format!("unknown prompt '{other}'")),
    };
    Ok(json!({
        "resultType": "complete",
        "_meta": server_info_meta(),
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text }
        }]
    }))
}

fn tool_ok(payload: Value) -> Value {
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    json!({
        "resultType": "complete",
        "_meta": server_info_meta(),
        "content": [{ "type": "text", "text": text }],
        "structuredContent": payload,
        "isError": false
    })
}

fn tool_exec_error(msg: impl std::fmt::Display) -> Value {
    json!({
        "resultType": "complete",
        "_meta": server_info_meta(),
        "content": [{ "type": "text", "text": msg.to_string() }],
        "isError": true
    })
}

fn dispatch_tool(name: &str, args: Value) -> std::result::Result<Value, String> {
    match name {
        "kortral_solve_model" => Ok(
            match serde_json::from_value::<agent::SolveModelRequest>(args) {
                Ok(req) => match agent::solve_named_model(&req) {
                    Ok(v) => tool_ok(v),
                    Err(e) => tool_exec_error(e),
                },
                Err(e) => {
                    tool_exec_error(format!("invalid arguments for kortral_solve_model: {e}"))
                }
            },
        ),
        "kortral_diagnose_iis" => Ok(
            match serde_json::from_value::<agent::DiagnoseIisRequest>(args) {
                Ok(req) => match agent::diagnose_named_iis(&req) {
                    Ok(v) => tool_ok(v),
                    Err(e) => tool_exec_error(e),
                },
                Err(e) => {
                    tool_exec_error(format!("invalid arguments for kortral_diagnose_iis: {e}"))
                }
            },
        ),
        "kortral_pareto_sweep" => Ok(
            match serde_json::from_value::<agent::ParetoSweepRequest>(args) {
                Ok(req) => match agent::pareto_sweep_named(&req) {
                    Ok(v) => tool_ok(v),
                    Err(e) => tool_exec_error(e),
                },
                Err(e) => {
                    tool_exec_error(format!("invalid arguments for kortral_pareto_sweep: {e}"))
                }
            },
        ),
        "kortral_solve_vrp" => Ok(
            match serde_json::from_value::<agent::SolveVrpRequest>(args) {
                Ok(req) => match agent::solve_vrp_named(&req) {
                    Ok(v) => tool_ok(v),
                    Err(e) => tool_exec_error(e),
                },
                Err(e) => tool_exec_error(format!("invalid arguments for kortral_solve_vrp: {e}")),
            },
        ),
        "kortral_solve_text" => Ok(
            match serde_json::from_value::<agent::SolveTextRequest>(args) {
                Ok(req) => match agent::solve_text_model(&req) {
                    Ok(v) => tool_ok(v),
                    Err(e) => tool_exec_error(e),
                },
                Err(e) => tool_exec_error(format!("invalid arguments for kortral_solve_text: {e}")),
            },
        ),
        "kortral_check_hxm" => {
            let Some(source) = args.get("source").and_then(Value::as_str) else {
                return Ok(tool_exec_error(
                    "kortral_check_hxm requires string argument 'source'",
                ));
            };
            let input_data = args.get("input_data").and_then(Value::as_str);
            Ok(tool_ok(agent::check_hxm_source(source, input_data)))
        }
        "kortral_capabilities" => Ok(tool_ok(agent::capabilities_json())),
        other => Err(format!("Unknown tool: {other}")),
    }
}

fn client_supports_tasks(params: &Value) -> bool {
    params
        .get("_meta")
        .and_then(|m| m.get("io.modelcontextprotocol/clientCapabilities"))
        .and_then(|c| c.get("extensions"))
        .and_then(|e| e.get(mcp_tasks::TASKS_EXTENSION_ID))
        .is_some()
}

fn is_async_eligible_tool(name: &str) -> bool {
    matches!(
        name,
        "kortral_solve_model"
            | "kortral_diagnose_iis"
            | "kortral_pareto_sweep"
            | "kortral_solve_vrp"
            | "kortral_solve_text"
    )
}

fn should_spawn_task(name: &str, args: &Value, params: &Value) -> bool {
    if !client_supports_tasks(params) || !is_async_eligible_tool(name) {
        return false;
    }
    if args.get("async_task").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    args.get("time_limit_ms")
        .and_then(Value::as_f64)
        .is_some_and(|ms| ms > mcp_tasks::AUTO_TASK_THRESHOLD_MS)
}

/// Process a single incoming JSON-RPC 2.0 MCP message (Dual-Era: `2026-07-28` + Tasks + legacy `initialize`).
pub fn handle_message(msg: &Value) -> Option<Value> {
    handle_message_with_tenant(msg, None)
}

/// Process a single incoming JSON-RPC 2.0 MCP message scoped to an optional multi-tenant caller key.
pub fn handle_message_with_tenant(msg: &Value, tenant: Option<&str>) -> Option<Value> {
    let req_id = msg.get("id").cloned()?;
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    let ok_resp = |result: Value| -> Option<Value> {
        Some(json!({ "jsonrpc": "2.0", "id": req_id, "result": result }))
    };
    let err_resp = |code: i64, message: String, data: Option<Value>| -> Option<Value> {
        let mut err = json!({ "code": code, "message": message });
        if let (Some(d), Some(map)) = (data, err.as_object_mut()) {
            map.insert("data".into(), d);
        }
        Some(json!({ "jsonrpc": "2.0", "id": req_id, "error": err }))
    };

    if let Some(req_ver) = params
        .get("_meta")
        .and_then(|m| m.get("io.modelcontextprotocol/protocolVersion"))
        .and_then(Value::as_str)
        && !SUPPORTED_VERSIONS.contains(&req_ver)
    {
        return err_resp(
            -32022,
            "Unsupported protocol version".into(),
            Some(json!({
                "supported": SUPPORTED_VERSIONS,
                "requested": req_ver
            })),
        );
    }

    match method {
        "server/discover" => ok_resp(json!({
            "resultType": "complete",
            "supportedVersions": SUPPORTED_VERSIONS,
            "capabilities": server_capabilities(),
            "_meta": server_info_meta(),
            "instructions": SERVER_INSTRUCTIONS,
            "ttlMs": CACHE_TTL_MS,
            "cacheScope": "public"
        })),
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(LEGACY_LATEST_VERSION);
            let negotiated = if SUPPORTED_VERSIONS.contains(&requested) {
                requested
            } else {
                LEGACY_LATEST_VERSION
            };
            ok_resp(json!({
                "resultType": "complete",
                "protocolVersion": negotiated,
                "capabilities": server_capabilities(),
                "serverInfo": {
                    "name": "kortral",
                    "title": "Kortral Mathematical Optimization Engine",
                    "version": env!("CARGO_PKG_VERSION"),
                    "websiteUrl": "https://github.com/raphaelmansuy/kortral"
                },
                "_meta": server_info_meta(),
                "instructions": SERVER_INSTRUCTIONS
            }))
        }
        "ping" => ok_resp(json!({ "resultType": "complete", "_meta": server_info_meta() })),
        "tools/list" => ok_resp(tools_list()),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return err_resp(
                    -32602,
                    "tools/call requires string params.name".into(),
                    None,
                );
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if should_spawn_task(name, &args, &params) {
                let tool_name = name.to_string();
                let tl_hint = args
                    .get("time_limit_ms")
                    .and_then(Value::as_f64)
                    .unwrap_or(5_000.0);
                let poll_ms = if tl_hint >= 60_000.0 {
                    2_000
                } else if tl_hint >= 10_000.0 {
                    500
                } else {
                    100
                };
                let status_msg =
                    format!("Executing {tool_name} asynchronously (budget {tl_hint:.0} ms)...");
                let created = mcp_tasks::global().spawn_task(
                    tenant,
                    status_msg,
                    poll_ms,
                    server_info_meta(),
                    move |_cancel| dispatch_tool(&tool_name, args).map_err(|m| (-32602, m)),
                );
                return ok_resp(created);
            }
            match dispatch_tool(name, args) {
                Ok(res) => ok_resp(res),
                Err(unknown_msg) => err_resp(-32602, unknown_msg, None),
            }
        }
        // Official MCP Tasks Extension (`io.modelcontextprotocol/tasks`, SEP-2663).
        "tasks/get" => {
            let Some(task_id) = params.get("taskId").and_then(Value::as_str) else {
                return err_resp(
                    -32602,
                    "tasks/get requires string params.taskId".into(),
                    None,
                );
            };
            match mcp_tasks::global().get_task(task_id, tenant, server_info_meta()) {
                Ok(res) => ok_resp(res),
                Err(e) => err_resp(-32602, e, None),
            }
        }
        "tasks/update" => {
            let Some(task_id) = params.get("taskId").and_then(Value::as_str) else {
                return err_resp(
                    -32602,
                    "tasks/update requires string params.taskId".into(),
                    None,
                );
            };
            match mcp_tasks::global().update_task(task_id, tenant, server_info_meta()) {
                Ok(res) => ok_resp(res),
                Err(e) => err_resp(-32602, e, None),
            }
        }
        "tasks/cancel" => {
            let Some(task_id) = params.get("taskId").and_then(Value::as_str) else {
                return err_resp(
                    -32602,
                    "tasks/cancel requires string params.taskId".into(),
                    None,
                );
            };
            match mcp_tasks::global().cancel_task(task_id, tenant, server_info_meta()) {
                Ok(res) => ok_resp(res),
                Err(e) => err_resp(-32602, e, None),
            }
        }
        "resources/list" => ok_resp(resources_list()),
        "resources/templates/list" => ok_resp(json!({
            "resultType": "complete",
            "ttlMs": CACHE_TTL_MS,
            "cacheScope": "public",
            "_meta": server_info_meta(),
            "resourceTemplates": []
        })),
        "resources/read" => {
            let Some(uri) = params.get("uri").and_then(Value::as_str) else {
                return err_resp(
                    -32602,
                    "resources/read requires string params.uri".into(),
                    None,
                );
            };
            match read_resource(uri) {
                Ok(v) => ok_resp(v),
                Err(e) => err_resp(-32602, e, None),
            }
        }
        "prompts/list" => ok_resp(prompts_list()),
        "prompts/get" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return err_resp(
                    -32602,
                    "prompts/get requires string params.name".into(),
                    None,
                );
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match get_prompt(name, &args) {
                Ok(v) => ok_resp(v),
                Err(e) => err_resp(-32602, e, None),
            }
        }
        other => err_resp(-32601, format!("method not found: {other}"), None),
    }
}

/// Serve the Kortral MCP server over stdin/stdout until EOF.
pub fn serve_stdio() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());

    loop {
        let frame = match read_frame(&mut reader) {
            Ok(Some(f)) => f,
            Ok(None) => return Ok(()),
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                let _ = write_frame(&mut writer, &err, Framing::NewlineJson);
                continue;
            }
        };
        let (msg, framing) = frame;
        if let Some(resp) = handle_message(&msg) {
            write_frame(&mut writer, &resp, framing).map_err(|e| e.to_string())?;
        }
    }
}
