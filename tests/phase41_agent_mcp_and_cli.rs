use kortral::mcp::{LATEST_PROTOCOL_VERSION, handle_message};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn meta_2026() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": LATEST_PROTOCOL_VERSION,
        "io.modelcontextprotocol/clientInfo": { "name": "kortral-test", "version": "1.0.0" },
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

#[test]
fn mcp_2026_07_28_discover_version_negotiation_and_legacy_compat() {
    // 1. Modern 2026-07-28 mandatory `server/discover` RPC
    let disc = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": "disc-1",
        "method": "server/discover",
        "params": { "_meta": meta_2026() }
    }))
    .expect("discover response");
    let res = &disc["result"];
    assert_eq!(res["resultType"], "complete");
    assert_eq!(res["cacheScope"], "public");
    assert!(res["ttlMs"].as_u64().unwrap_or(0) > 0);
    let versions = res["supportedVersions"].as_array().expect("versions");
    assert!(versions.iter().any(|v| v == "2026-07-28"));
    assert_eq!(
        res["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "kortral"
    );
    assert!(
        res["instructions"]
            .as_str()
            .unwrap_or("")
            .contains("kortral_solve_model")
    );

    // 2. Unsupported protocol version -> exact spec error code -32022 + supported list
    let bad_ver = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 99,
        "method": "tools/list",
        "params": {
            "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" }
        }
    }))
    .expect("version error");
    assert_eq!(bad_ver["error"]["code"], -32022);
    assert_eq!(bad_ver["error"]["data"]["requested"], "1900-01-01");
    assert!(bad_ver["error"]["data"]["supported"].is_array());

    // 3. Dual-era legacy `initialize` handshake + notification silence
    let init = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2025-11-25" }
    }))
    .expect("init response");
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(init["result"]["serverInfo"]["name"], "kortral");

    // Notifications (no id) MUST NOT emit a response.
    assert!(
        handle_message(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .is_none()
    );
}

#[test]
fn mcp_2026_07_28_tools_resources_prompts_and_error_semantics() {
    // 1. tools/list: deterministic order, title, inputSchema, outputSchema, caching fields
    let tl = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": { "_meta": meta_2026() }
    }))
    .expect("tools/list");
    assert_eq!(tl["result"]["resultType"], "complete");
    assert_eq!(tl["result"]["cacheScope"], "public");
    let tl_bytes = serde_json::to_string(&tl).unwrap().len();
    assert!(
        tl_bytes < 7_500,
        "tools/list too bloated for LLM context windows: {tl_bytes} bytes"
    );
    let tools = tl["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 7);
    for t in tools {
        assert!(t["name"].is_string());
        assert!(t["title"].is_string());
        assert!(t["inputSchema"].is_object());
        assert!(t["outputSchema"].is_object());
        assert_eq!(t["annotations"]["readOnlyHint"], true);
    }

    // 2. Unknown tool -> JSON-RPC protocol error -32602 (per MCP 2026-07-28 Tools Error Handling)
    let unk = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": { "_meta": meta_2026(), "name": "nonexistent_tool", "arguments": {} }
    }))
    .expect("unknown tool");
    assert_eq!(unk["error"]["code"], -32602);

    // 3. Resources list + templates + read + unknown resource (-32602 per SEP-2164)
    let rl = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "resources/list",
        "params": { "_meta": meta_2026() }
    }))
    .expect("resources/list");
    assert_eq!(rl["result"]["resources"].as_array().unwrap().len(), 4);

    let rr = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "resources/read",
        "params": { "_meta": meta_2026(), "uri": "kortral://guide/modeling" }
    }))
    .expect("resources/read");
    assert!(
        rr["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("kortral_diagnose_iis")
    );

    let bad_res = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "resources/read",
        "params": { "_meta": meta_2026(), "uri": "kortral://does-not-exist" }
    }))
    .expect("bad resource");
    assert_eq!(bad_res["error"]["code"], -32602);

    // 4. Prompts list + get
    let pl = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "prompts/list",
        "params": { "_meta": meta_2026() }
    }))
    .expect("prompts/list");
    assert_eq!(pl["result"]["prompts"].as_array().unwrap().len(), 3);

    let pg = handle_message(&json!({
        "jsonrpc": "2.0",
        "id": 8,
        "method": "prompts/get",
        "params": {
            "_meta": meta_2026(),
            "name": "formulate-and-solve",
            "arguments": { "problem": "Maximize profit subject to labor capacity" }
        }
    }))
    .expect("prompts/get");
    assert!(
        pg["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Maximize profit")
    );
}

#[test]
fn mcp_all_seven_optimization_tools_end_to_end() {
    let call = |id: i64, name: &str, args: Value| -> Value {
        let resp = handle_message(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "_meta": meta_2026(), "name": name, "arguments": args }
        }))
        .expect("tool resp");
        assert!(resp.get("error").is_none(), "unexpected RPC error: {resp}");
        resp["result"].clone()
    };

    // 1. MILP + Lean 4 KortralCert certificate
    let milp = call(
        10,
        "kortral_solve_model",
        json!({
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
            "emit_lean4_cert": true,
            "time_limit_ms": 2000
        }),
    );
    assert_eq!(milp["isError"], false);
    let sc = &milp["structuredContent"];
    assert_eq!(sc["status"], "Optimal");
    assert!((sc["objective"].as_f64().unwrap() - 2600.0).abs() < 1e-4);
    assert_eq!(sc["values"]["tables"], 20.0);
    assert_eq!(sc["values"]["chairs"], 60.0);
    let binding = sc["binding_constraints"].as_array().expect("binding");
    assert!(binding.iter().any(|b| b == "labor"));
    assert!(binding.iter().any(|b| b == "wood"));
    assert_eq!(sc["constraint_slacks"]["labor"]["slack"], 0.0);
    assert_eq!(sc["constraint_slacks"]["wood"]["binding"], true);
    assert!(
        sc["lean4_certificate"]["lean4"]
            .as_str()
            .unwrap()
            .contains("import KortralCert")
    );

    // 2. Continuous LP with shadow prices (`compute_duals: true`)
    let lp_duals = call(
        11,
        "kortral_solve_model",
        json!({
            "variables": [
                { "name": "x", "type": "continuous", "lb": 0, "ub": 100 },
                { "name": "y", "type": "continuous", "lb": 0, "ub": 100 }
            ],
            "constraints": [
                { "name": "labor", "terms": { "x": 2, "y": 1 }, "sense": "<=", "rhs": 100 },
                { "name": "wood",  "terms": { "x": 1, "y": 1 }, "sense": "<=", "rhs": 80 }
            ],
            "objective": { "sense": "max", "terms": { "x": 40, "y": 30 } },
            "compute_duals": true,
            "time_limit_ms": 2000
        }),
    );
    let lsc = &lp_duals["structuredContent"];
    assert_eq!(lsc["status"], "Optimal");
    assert!((lsc["objective"].as_f64().unwrap() - 2600.0).abs() < 1e-4);
    assert!(lsc["shadow_prices"]["labor"].as_f64().unwrap().abs() > 5.0);
    assert!(lsc["shadow_prices"]["wood"].as_f64().unwrap().abs() > 10.0);

    // 3. Minimal IIS diagnosis with named constraints & bounds
    let iis = call(
        12,
        "kortral_diagnose_iis",
        json!({
            "variables": [
                { "name": "factory_a", "type": "continuous", "lb": 0, "ub": 40 },
                { "name": "factory_b", "type": "continuous", "lb": 0, "ub": 40 }
            ],
            "constraints": [
                { "name": "min_demand", "terms": { "factory_a": 1, "factory_b": 1 }, "sense": ">=", "rhs": 100 }
            ],
            "objective": { "sense": "min", "terms": { "factory_a": 1, "factory_b": 1 } }
        }),
    );
    let isc = &iis["structuredContent"];
    assert_eq!(isc["status"], "IisFound");
    assert_eq!(isc["verified_infeasible"], true);
    assert_eq!(isc["verified_minimal"], true);
    assert_eq!(isc["conflicting_constraints"][0]["name"], "min_demand");

    // 4. Two-objective augmented ε-constraint Pareto frontier sweep (finds interior integer points & zero `-0.0`!)
    let pareto = call(
        13,
        "kortral_pareto_sweep",
        json!({
            "variables": [
                { "name": "spot",      "type": "integer", "lb": 0, "ub": 20 },
                { "name": "ondemand",  "type": "integer", "lb": 0, "ub": 20 },
                { "name": "dedicated", "type": "integer", "lb": 0, "ub": 20 }
            ],
            "constraints": [
                { "name": "min_qps",   "terms": { "spot": 100, "ondemand": 100, "dedicated": 120 }, "sense": ">=", "rhs": 1000 },
                { "name": "max_nodes", "terms": { "spot": 1, "ondemand": 1, "dedicated": 1 }, "sense": "<=", "rhs": 12 }
            ],
            "objective": { "sense": "min", "terms": { "spot": 10, "ondemand": 25, "dedicated": 45 } },
            "secondary_objective": { "sense": "max", "terms": { "spot": 70, "ondemand": 95, "dedicated": 99 } },
            "steps": 9,
            "time_limit_ms": 4000
        }),
    );
    let psc = &pareto["structuredContent"];
    assert_eq!(psc["status"], "Ok");
    assert_eq!(psc["method"], "augmented_epsilon_constraint");
    assert!(
        psc["num_pareto_points"].as_u64().unwrap() >= 6,
        "expected interior integer Pareto points, got: {psc}"
    );
    assert!(
        !serde_json::to_string(psc).unwrap().contains("-0.0"),
        "unexpected -0.0 in Pareto JSON: {psc}"
    );

    // 5. Capacitated Vehicle Routing (CVRP)
    let vrp = call(
        14,
        "kortral_solve_vrp",
        json!({
            "depot": { "name": "Hub", "x": 50, "y": 50 },
            "capacity": 20,
            "customers": [
                { "name": "NorthA", "x": 45, "y": 80, "demand": 8 },
                { "name": "NorthB", "x": 55, "y": 82, "demand": 9 },
                { "name": "SouthA", "x": 48, "y": 20, "demand": 10 },
                { "name": "SouthB", "x": 56, "y": 18, "demand": 7 }
            ],
            "time_limit_ms": 500
        }),
    );
    let vsc = &vrp["structuredContent"];
    assert_eq!(vsc["verified"], true);
    assert!(vsc["num_routes"].as_u64().unwrap() >= 2);

    // 6. HXM pre-flight validation (valid & invalid) + text solve (.hxm & .fzn)
    let chk_ok = call(
        15,
        "kortral_check_hxm",
        json!({
            "source": "function model() { x <- int(1, 5); maximize x; }"
        }),
    );
    assert_eq!(chk_ok["structuredContent"]["ok"], true);

    let chk_bad = call(
        16,
        "kortral_check_hxm",
        json!({
            "source": "function model() { w = [1, 2]; }"
        }),
    );
    assert_eq!(chk_bad["structuredContent"]["ok"], false);
    assert!(
        chk_bad["structuredContent"]["hint"]
            .as_str()
            .unwrap()
            .contains("braces")
    );

    let fzn = call(
        17,
        "kortral_solve_text",
        json!({
            "format": "fzn",
            "source": "var 1..5: x; var 1..5: y; constraint int_lin_le([1, 1], [x, y], 6); constraint int_ne(x, y); solve maximize x;",
            "time_limit_ms": 1000
        }),
    );
    assert_eq!(fzn["structuredContent"]["status"], "Optimal");
    assert_eq!(fzn["structuredContent"]["objective"], 5.0);
    assert_eq!(fzn["structuredContent"]["objectives"][0], 5.0);
    assert_eq!(fzn["structuredContent"]["values"]["x"], 5.0);

    // 7. Capabilities + actionable tool execution error on unknown variable
    let caps = call(18, "kortral_capabilities", json!({}));
    assert_eq!(caps["structuredContent"]["name"], "kortral");
    assert_eq!(caps["structuredContent"]["lean4_kernel"]["theorems"], 33);

    let bad_model = call(
        19,
        "kortral_solve_model",
        json!({
            "variables": [{ "name": "x", "type": "binary" }],
            "objective": { "sense": "max", "terms": { "typo_var": 1 } }
        }),
    );
    assert_eq!(bad_model["isError"], true);
    assert!(bad_model.get("structuredContent").is_none());
    assert!(
        bad_model["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("typo_var")
    );
}

#[test]
fn real_binary_mcp_stdio_and_cli_json_pipe() {
    let bin = env!("CARGO_BIN_EXE_kortral");

    // 1. Live `kortral --mcp` stdio round-trip (MCP 2026-07-28 newline-delimited JSON)
    let mut child = Command::new(bin)
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn kortral --mcp");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(
            stdin,
            "{}",
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "server/discover",
                "params": { "_meta": meta_2026() }
            })
        )
        .unwrap();
        writeln!(
            stdin,
            "{}",
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "_meta": meta_2026(),
                    "name": "kortral_solve_model",
                    "arguments": {
                        "variables": [{ "name": "x", "type": "integer", "lb": 0, "ub": 7 }],
                        "objective": { "sense": "max", "terms": { "x": 3 } }
                    }
                }
            })
        )
        .unwrap();
    }
    let out = child.wait_with_output().expect("wait mcp");
    assert!(
        out.status.success(),
        "mcp stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
    assert_eq!(lines.len(), 2);
    let r1: Value = serde_json::from_str(lines[0]).unwrap();
    let r2: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(r1["result"]["supportedVersions"][0], "2026-07-28");
    assert_eq!(r2["result"]["structuredContent"]["objective"], 21.0);

    // 2. Live `kortral --solve-json -` stdin pipe (zero temp files)
    let mut cli = Command::new(bin)
        .args(["--solve-json", "-", "--duals", "hxTimeLimit=2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn --solve-json");
    cli.stdin
        .as_mut()
        .unwrap()
        .write_all(
            br#"{
                "variables": [{"name": "a", "type": "continuous", "lb": 0, "ub": 10}],
                "constraints": [{"name": "cap", "terms": {"a": 2}, "sense": "<=", "rhs": 9}],
                "objective": {"sense": "max", "terms": {"a": 10}}
            }"#,
        )
        .unwrap();
    let cli_out = cli.wait_with_output().unwrap();
    assert!(cli_out.status.success());
    let cli_json: Value = serde_json::from_slice(&cli_out.stdout).unwrap();
    assert_eq!(cli_json["status"], "Optimal");
    assert!((cli_json["objective"].as_f64().unwrap() - 45.0).abs() < 1e-6);

    // 3. Live `kortral --pareto-json -` & `kortral --solve-vrp -` CLI parity
    let mut par = Command::new(bin)
        .args(["--pareto-json", "-", "hxTimeLimit=2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn --pareto-json");
    par.stdin
        .as_mut()
        .unwrap()
        .write_all(
            br#"{
                "variables": [
                    {"name": "coal", "type": "integer", "lb": 0, "ub": 10},
                    {"name": "solar", "type": "integer", "lb": 0, "ub": 10}
                ],
                "constraints": [{"name": "need", "terms": {"coal": 1, "solar": 1}, "sense": ">=", "rhs": 6}],
                "objective": {"sense": "min", "terms": {"coal": 10, "solar": 25}},
                "secondary_objective": {"sense": "min", "terms": {"coal": 50, "solar": 2}},
                "steps": 5
            }"#,
        )
        .unwrap();
    let par_out = par.wait_with_output().unwrap();
    assert!(par_out.status.success());
    let par_json: Value = serde_json::from_slice(&par_out.stdout).unwrap();
    assert!(par_json["num_pareto_points"].as_u64().unwrap() >= 4);

    let mut vrp_cli = Command::new(bin)
        .args(["--solve-vrp", "-", "hxTimeLimit=0.3"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn --solve-vrp");
    vrp_cli
        .stdin
        .as_mut()
        .unwrap()
        .write_all(
            br#"{
                "depot": {"name": "Hub", "x": 0, "y": 0},
                "capacity": 10,
                "customers": [
                    {"name": "A", "x": 5, "y": 0, "demand": 4},
                    {"name": "B", "x": 0, "y": 5, "demand": 5}
                ]
            }"#,
        )
        .unwrap();
    let vrp_out = vrp_cli.wait_with_output().unwrap();
    assert!(vrp_out.status.success());
    let vrp_json: Value = serde_json::from_slice(&vrp_out.stdout).unwrap();
    assert_eq!(vrp_json["verified"], true);

    // 4. Live `kortral --capabilities`
    let cap_out = Command::new(bin).arg("--capabilities").output().unwrap();
    assert!(cap_out.status.success());
    let cap_json: Value = serde_json::from_slice(&cap_out.stdout).unwrap();
    assert_eq!(cap_json["name"], "kortral");
}
