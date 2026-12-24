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
//!   - Deterministic tool ordering with `title`, JSON Schema 2020-12 `inputSchema` & `outputSchema`,
//!     `structuredContent` + backwards-compatible text `content`, and spec-exact protocol vs. tool
//!     execution error handling (`-32602` for unknown tool / unknown resource per SEP-2164;
//!     `isError: true` for recoverable modeling/validation feedback).
//! - **Legacy handshake compatibility (`2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`):**
//!   - Supports `initialize`, `notifications/initialized`, and `ping` seamlessly on the same stdio process.
//! - **Transport:** Auto-detects standard newline-delimited JSON-RPC 2.0 and `Content-Length` framing.
//! - **Zero new Cargo dependencies & 100% `#![forbid(unsafe_code)]`.**

use crate::{Result, agent};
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
Kortral is an exact pure-safe-Rust multi-paradigm mathematical optimization engine. \
Use `kortral_solve_model` for linear/mixed-integer optimization (LP/MILP) using named JSON variables and constraints. \
If `kortral_solve_model` returns `Infeasible`, immediately call `kortral_diagnose_iis` with the same model to retrieve the exact minimal conflicting constraints and bounds. \
Use `kortral_pareto_sweep` for two-objective trade-offs, `kortral_solve_vrp` for Capacitated Vehicle Routing, and `kortral_check_hxm` + `kortral_solve_text` for nonlinear/MINLP (`.hxm`), CP-SAT scheduling (`.fzn`), or `.lp`/`.mps`/`.nl` files. \
Always report exact solver status, objective, dual bound, gap, and feasibility violation without rounding away infeasibilities.";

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
        "extensions": {}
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

fn model_schema_props() -> Value {
    json!({
        "variables": {
            "type": "array",
            "minItems": 1,
            "description": "Decision variables with unique names, type ('continuous', 'integer', or 'binary'), and optional lb/ub bounds (defaults: [0, +inf] for continuous/integer, [0, 1] for binary).",
            "items": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string", "minLength": 1 },
                    "type": { "type": "string", "enum": ["continuous", "integer", "binary"], "default": "continuous" },
                    "lb": { "type": "number" },
                    "ub": { "type": "number" }
                }
            }
        },
        "constraints": {
            "type": "array",
            "description": "Linear constraints. Specify either ('sense' + 'rhs') or ranged ('lb' and/or 'ub').",
            "items": {
                "type": "object",
                "required": ["terms"],
                "properties": {
                    "name": { "type": "string" },
                    "terms": {
                        "type": "object",
                        "additionalProperties": { "type": "number" },
                        "description": "Map of variable name -> linear coefficient."
                    },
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
                "terms": {
                    "type": "object",
                    "additionalProperties": { "type": "number" }
                },
                "offset": { "type": "number", "default": 0 }
            }
        }
    })
}

fn readonly_annotations(title: &str) -> Value {
    json!({
        "title": title,
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    })
}

fn tools_list() -> Value {
    let base_props = model_schema_props();
    let mut solve_props = base_props.as_object().cloned().unwrap_or_default();
    solve_props.insert(
        "time_limit_ms".into(),
        json!({ "type": "number", "default": 5000, "description": "Hard wall-clock time limit in milliseconds (10..300000)." }),
    );
    solve_props.insert(
        "seed".into(),
        json!({ "type": "integer", "default": 0, "description": "Deterministic solver seed." }),
    );
    solve_props.insert(
        "nonzero_only".into(),
        json!({ "type": "boolean", "description": "Omit near-zero variables in `values` to save tokens (defaults to true when >100 variables)." }),
    );
    solve_props.insert(
        "compute_duals".into(),
        json!({ "type": "boolean", "default": false, "description": "For continuous LPs, also return named constraint shadow_prices and variable reduced_costs." }),
    );
    solve_props.insert(
        "emit_lean4_cert".into(),
        json!({ "type": "boolean", "default": false, "description": "Also emit an independently replayed Lean 4 KortralCert interval soundness certificate." }),
    );

    let mut iis_props = base_props.as_object().cloned().unwrap_or_default();
    iis_props.insert(
        "time_limit_ms".into(),
        json!({ "type": "number", "default": 5000 }),
    );

    let mut pareto_props = base_props.as_object().cloned().unwrap_or_default();
    pareto_props.insert(
        "secondary_objective".into(),
        json!({
            "type": "object",
            "required": ["sense", "terms"],
            "description": "Second linear objective to trade off against `objective`.",
            "properties": {
                "sense": { "type": "string", "enum": ["min", "max"] },
                "terms": { "type": "object", "additionalProperties": { "type": "number" } },
                "offset": { "type": "number", "default": 0 }
            }
        }),
    );
    pareto_props.insert(
        "steps".into(),
        json!({ "type": "integer", "minimum": 2, "maximum": 25, "default": 5, "description": "Number of scalarization weights across [0, 1]." }),
    );
    pareto_props.insert(
        "time_limit_ms".into(),
        json!({ "type": "number", "default": 8000 }),
    );
    pareto_props.insert("seed".into(), json!({ "type": "integer", "default": 0 }));
    pareto_props.insert("nonzero_only".into(), json!({ "type": "boolean" }));

    // Deterministic tool order maximizes client caching & LLM prompt-cache hit rates (MCP 2026-07-28).
    json!({
        "resultType": "complete",
        "ttlMs": CACHE_TTL_MS,
        "cacheScope": "public",
        "_meta": server_info_meta(),
        "tools": [
            {
                "name": "kortral_solve_model",
                "title": "Solve Named JSON LP / MILP",
                "description": "Solve a structured named-variable Linear Program (LP) or Mixed-Integer Linear Program (MILP). Preferred primary tool for allocation, blending, staffing, portfolio, supply-chain, facility-location, and scheduling MILPs. Returns verified status, objective, dual bound, optimality gap, feasibility residual, variable values, and optional LP shadow prices or Lean 4 KortralCert certificate.",
                "inputSchema": {
                    "type": "object",
                    "required": ["variables", "objective"],
                    "properties": solve_props
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["status", "violation", "values", "wall_ms"],
                    "properties": {
                        "status": { "type": "string" },
                        "objective": { "type": ["number", "null"] },
                        "dual_bound": { "type": ["number", "null"] },
                        "gap_pct": { "type": ["number", "null"] },
                        "violation": { "type": "number" },
                        "values": { "type": "object", "additionalProperties": { "type": "number" } },
                        "values_truncated": { "type": "boolean" },
                        "shadow_prices": { "type": "object", "additionalProperties": { "type": "number" } },
                        "reduced_costs": { "type": "object", "additionalProperties": { "type": "number" } },
                        "wall_ms": { "type": "number" }
                    }
                },
                "annotations": readonly_annotations("Solve Named JSON LP / MILP")
            },
            {
                "name": "kortral_diagnose_iis",
                "title": "Diagnose Infeasible Model (Minimal IIS)",
                "description": "Diagnose why a structured JSON LP/MILP is infeasible by computing a verified Minimal Irreducible Inconsistent Subsystem (IIS) mapped to human-readable constraint names and variable bounds. Always call this immediately when `kortral_solve_model` returns `Infeasible`.",
                "inputSchema": {
                    "type": "object",
                    "required": ["variables", "objective"],
                    "properties": iis_props
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["status", "wall_ms"],
                    "properties": {
                        "status": { "type": "string" },
                        "verified_infeasible": { "type": "boolean" },
                        "verified_minimal": { "type": "boolean" },
                        "conflicting_constraints": { "type": "array" },
                        "conflicting_lower_bounds": { "type": "array" },
                        "conflicting_upper_bounds": { "type": "array" },
                        "wall_ms": { "type": "number" }
                    }
                },
                "annotations": readonly_annotations("Diagnose Infeasible Model (Minimal IIS)")
            },
            {
                "name": "kortral_pareto_sweep",
                "title": "Multi-Objective Pareto Frontier Sweep",
                "description": "Compute a non-dominated two-objective Pareto frontier (e.g., Cost vs. Carbon, Latency vs. Budget, Profit vs. Risk) in a single tool call.",
                "inputSchema": {
                    "type": "object",
                    "required": ["variables", "objective", "secondary_objective"],
                    "properties": pareto_props
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["status", "num_pareto_points", "pareto_points", "wall_ms"],
                    "properties": {
                        "status": { "type": "string" },
                        "num_pareto_points": { "type": "integer" },
                        "pareto_points": { "type": "array" },
                        "wall_ms": { "type": "number" }
                    }
                },
                "annotations": readonly_annotations("Multi-Objective Pareto Frontier Sweep")
            },
            {
                "name": "kortral_solve_vrp",
                "title": "Solve Capacitated Vehicle Routing (CVRP)",
                "description": "Solve a Capacitated Vehicle Routing Problem (CVRP) from a depot and named customer coordinates/demands under vehicle capacity limits. Returns independently verified routes, loads, and distances.",
                "inputSchema": {
                    "type": "object",
                    "required": ["depot", "customers", "capacity"],
                    "properties": {
                        "depot": {
                            "type": "object",
                            "required": ["x", "y"],
                            "properties": {
                                "name": { "type": "string", "default": "Depot" },
                                "x": { "type": "number" },
                                "y": { "type": "number" }
                            }
                        },
                        "customers": {
                            "type": "array",
                            "minItems": 1,
                            "items": {
                                "type": "object",
                                "required": ["name", "x", "y", "demand"],
                                "properties": {
                                    "name": { "type": "string" },
                                    "x": { "type": "number" },
                                    "y": { "type": "number" },
                                    "demand": { "type": "integer", "minimum": 0 }
                                }
                            }
                        },
                        "capacity": { "type": "integer", "minimum": 1 },
                        "time_limit_ms": { "type": "number", "default": 1500 }
                    }
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["verified", "total_distance", "num_routes", "routes", "wall_ms"],
                    "properties": {
                        "verified": { "type": "boolean" },
                        "total_distance": { "type": "number" },
                        "num_routes": { "type": "integer" },
                        "routes": { "type": "array" },
                        "wall_ms": { "type": "number" }
                    }
                },
                "annotations": readonly_annotations("Solve Capacitated Vehicle Routing (CVRP)")
            },
            {
                "name": "kortral_solve_text",
                "title": "Solve Text Model (.hxm/.lp/.mps/.nl/.fzn)",
                "description": "Solve an optimization model in native text format: 'hxm' (nonlinear NLP, Global MINLP, scheduling, routing), 'fzn' (FlatZinc CP-SAT), 'lp' (CPLEX LP), 'mps' (standard MPS + INDICATORS), or 'nl' (AMPL). Supports optional IIS diagnosis and VIPR 1.0 optimality proof export on 'lp'/'mps'.",
                "inputSchema": {
                    "type": "object",
                    "required": ["format", "source"],
                    "properties": {
                        "format": { "type": "string", "enum": ["hxm", "lp", "mps", "nl", "fzn"] },
                        "source": { "type": "string", "minLength": 1 },
                        "input_data": { "type": "string", "description": "Optional external input data text for .hxm models." },
                        "time_limit_ms": { "type": "number", "default": 5000 },
                        "seed": { "type": "integer", "default": 0 },
                        "diagnose_iis": { "type": "boolean", "default": false, "description": "For 'lp'/'mps', compute Minimal IIS instead of solving." },
                        "emit_vipr": { "type": "boolean", "default": false, "description": "For 'lp'/'mps', attempt to export a VIPR 1.0 branch-and-bound certificate." }
                    }
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["wall_ms"],
                    "properties": {
                        "wall_ms": { "type": "number" }
                    }
                },
                "annotations": readonly_annotations("Solve Text Model (.hxm/.lp/.mps/.nl/.fzn)")
            },
            {
                "name": "kortral_check_hxm",
                "title": "Validate .hxm Model Syntax & Semantics",
                "description": "Fast syntax and semantic validator for `.hxm` models before solving. Returns structured variable/constraint counts or exact line/column error diagnostics with repair hints.",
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
                    "required": ["ok"],
                    "properties": {
                        "ok": { "type": "boolean" },
                        "num_vars": { "type": "integer" },
                        "num_constraints": { "type": "integer" },
                        "error": { "type": "string" },
                        "line": { "type": ["integer", "null"] },
                        "column": { "type": ["integer", "null"] }
                    }
                },
                "annotations": readonly_annotations("Validate .hxm Model Syntax & Semantics")
            },
            {
                "name": "kortral_capabilities",
                "title": "Inspect Kortral Capabilities",
                "description": "Return Kortral version, supported optimization paradigms, input formats, time limits, and Lean 4 KortralCert metadata.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false
                },
                "outputSchema": {
                    "type": "object",
                    "required": ["name", "version", "safe_rust", "formats", "mcp_tools"],
                    "properties": {
                        "name": { "type": "string" },
                        "version": { "type": "string" },
                        "safe_rust": { "type": "boolean" },
                        "wasm_supported": { "type": "boolean" },
                        "formats": { "type": "array", "items": { "type": "string" } },
                        "mcp_tools": { "type": "array", "items": { "type": "string" } }
                    }
                },
                "annotations": readonly_annotations("Inspect Kortral Capabilities")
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
                "name": "Kortral AI Agent Modeling Guide",
                "description": "Tool selection decision tree, verification protocol, and Big-M hygiene rules.",
                "mimeType": "text/markdown"
            },
            {
                "uri": "kortral://guide/hxm-syntax",
                "name": "Kortral HXM Modeling Language Quick Reference",
                "description": "Syntax cheatsheet for nonlinear NLP, Global MINLP, and combinatorial .hxm models.",
                "mimeType": "text/markdown"
            },
            {
                "uri": "kortral://examples/milp-json",
                "name": "Example: Structured JSON MILP + IIS + Pareto",
                "description": "Minimal copy-paste JSON payload for kortral_solve_model.",
                "mimeType": "application/json"
            },
            {
                "uri": "kortral://examples/vrp-json",
                "name": "Example: Capacitated Vehicle Routing JSON",
                "description": "Minimal copy-paste JSON payload for kortral_solve_vrp.",
                "mimeType": "application/json"
            }
        ]
    })
}

fn read_resource(uri: &str) -> Result<Value> {
    let (mime, text) = match uri {
        "kortral://guide/modeling" => (
            "text/markdown",
            "# Kortral AI Agent Modeling Guide\n\n\
             1. **Linear / Integer Optimization (LP/MILP):** Prefer `kortral_solve_model` (named JSON variables & constraints). Set `compute_duals: true` on continuous LPs for shadow prices.\n\
             2. **Infeasible Models:** Never guess why a model is infeasible—immediately call `kortral_diagnose_iis` with the exact same JSON payload and explain the returned `conflicting_constraints` and bounds to the user.\n\
             3. **Two-Objective Trade-offs:** Use `kortral_pareto_sweep` (e.g., Cost vs. Carbon or Profit vs. Risk) instead of running manual loops.\n\
             4. **Vehicle Routing (CVRP):** Use `kortral_solve_vrp` with named depot & customers.\n\
             5. **Nonlinear / MINLP / Scheduling / CP-SAT:** Use `kortral_check_hxm` then `kortral_solve_text(format=\"hxm\" | \"fzn\")`.\n\
             6. **Always Verify:** Report `status`, `objective`, `dual_bound`, `gap_pct`, and `violation` (`<= 1e-6`).\n",
        ),
        "kortral://guide/hxm-syntax" => (
            "text/markdown",
            "# HXM Quick Reference\n\n\
             - Array literals use **braces** `{1, 2, 3}` (typically inside `function input()`).\n\
             - Half-open loops use **three dots**: `for [i in 0...N] { x[i] <- bool(); }`.\n\
             - Decision types: `bool()`, `int(lo, hi)`, `float(lo, hi)`, `list(n)`, `set(n)`, `interval(lo, hi)`.\n\
             - Objectives: `minimize expr;` or `maximize expr;`.\n\
             - Constraints: `constraint expr <= rhs;` (`>=`, `==`, `distinct(...)`, `partition[...]`, `cumulative(...)`).\n\
             - Always validate first via `kortral_check_hxm`.\n",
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
  "time_limit_ms": 1000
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
                "title": "Formulate & Solve Optimization Problem",
                "description": "Translate a business or mathematical problem into a verified Kortral optimization model and report the certified solution.",
                "arguments": [
                    { "name": "problem", "description": "Natural-language problem description, constraints, and goal.", "required": true }
                ]
            },
            {
                "name": "debug-infeasible",
                "title": "Diagnose Infeasible Optimization Model",
                "description": "Diagnose an infeasible optimization model using Kortral Minimal IIS and propose concrete constraint relaxations.",
                "arguments": [
                    { "name": "model_json", "description": "The infeasible NamedModel JSON payload.", "required": true }
                ]
            },
            {
                "name": "pareto-tradeoff",
                "title": "Two-Objective Pareto Trade-off Analysis",
                "description": "Run a two-objective Pareto frontier sweep and summarize the decision trade-off curve for stakeholders.",
                "arguments": [
                    { "name": "problem", "description": "Problem description including both competing objectives.", "required": true }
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
                "Formulate and solve the following optimization problem using Kortral MCP tools.\n\
                 1. List decision variables, bounds, constraints, and objective explicitly.\n\
                 2. Solve with `kortral_solve_model` (or `kortral_solve_vrp` / `kortral_solve_text` if routing/nonlinear/scheduling).\n\
                 3. Verify `status`, `violation <= 1e-6`, `objective`, `dual_bound`, and `gap_pct`.\n\
                 4. If `Infeasible`, immediately call `kortral_diagnose_iis` and report the minimal conflicting constraints.\n\n\
                 Problem:\n{problem}"
            )
        }
        "debug-infeasible" => {
            let model = args
                .get("model_json")
                .and_then(Value::as_str)
                .unwrap_or("{}");
            format!(
                "Call `kortral_diagnose_iis` on the following model, inspect `conflicting_constraints`, \
                 `conflicting_lower_bounds`, and `conflicting_upper_bounds`, explain the exact root cause \
                 in plain business terms, and propose minimal relaxations verified by re-solving with `kortral_solve_model`.\n\n\
                 Model JSON:\n{model}"
            )
        }
        "pareto-tradeoff" => {
            let problem = args
                .get("problem")
                .and_then(Value::as_str)
                .unwrap_or("(provide competing objectives)");
            format!(
                "Model both competing objectives and call `kortral_pareto_sweep` (steps=7) to generate the \
                 non-dominated Pareto frontier. Present a concise decision table highlighting knee points and trade-offs.\n\n\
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
    // Per MCP 2026-07-28, omit structuredContent on tool execution errors so outputSchema validation succeeds.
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

/// Process a single incoming JSON-RPC 2.0 MCP message (Dual-Era: `2026-07-28` + legacy `initialize`).
/// Returns `None` for notifications (messages without an `id`), or `Some(response)` for requests.
pub fn handle_message(msg: &Value) -> Option<Value> {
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

    // MCP 2026-07-28 per-request protocol version validation (SEP-2575, error code -32022).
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
        // MCP 2026-07-28 mandatory discovery RPC (SEP-2575 + SEP-2549 caching).
        "server/discover" => ok_resp(json!({
            "resultType": "complete",
            "supportedVersions": SUPPORTED_VERSIONS,
            "capabilities": server_capabilities(),
            "_meta": server_info_meta(),
            "instructions": SERVER_INSTRUCTIONS,
            "ttlMs": CACHE_TTL_MS,
            "cacheScope": "public"
        })),
        // Legacy handshake compatibility (`2025-11-25` and earlier).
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
            match dispatch_tool(name, args) {
                Ok(res) => ok_resp(res),
                Err(unknown_msg) => err_resp(-32602, unknown_msg, None),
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
