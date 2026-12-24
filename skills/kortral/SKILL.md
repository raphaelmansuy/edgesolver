---
name: kortral
description: Use Kortral as a verified mathematical optimization tool (via MCP `kortral --mcp` or CLI `kortral --solve-json`) to formulate, solve, verify, and debug Linear Programs (LP), Mixed-Integer Linear Programs (MILP), Capacitated Vehicle Routing (CVRP), Constraint Programming / Scheduling (FlatZinc `.fzn`), Nonlinear / Global Nonconvex MINLP (`.hxm`), Multi-Objective Pareto Frontiers, Minimal IIS infeasibility diagnosis, and Lean 4 / VIPR optimality certificates. Trigger whenever the user asks to optimize, maximize, minimize, allocate, schedule, route, blend, balance trade-offs, check feasibility, compute shadow prices, or diagnose why constraints conflict.
---

# Kortral Optimization Tool Skill

**Kortral** is a pure-safe-Rust (`#![forbid(unsafe_code)]`) multi-paradigm mathematical optimization engine with exact dual bounds, Minimal IIS conflict diagnosis, built-in **MCP (`2026-07-28` Dual-Era)** server (`kortral --mcp`), stdin JSON CLI (`kortral --solve-json -`), browser WebAssembly (`bindings/wasm/`), and a 33-theorem zero-`sorry` Lean 4 soundness kernel (`formal/kortralcert/`).

---

## 1. Zero-Hallucination Decision Protocol (Mandatory)

Never compute, guess, or round optimization solutions in prose. Always execute this closed loop:

1. **Choose the right tool** using the table below.
2. **Formulate explicitly** with named variables, tight finite bounds, and named constraints.
3. **Pre-validate** `.hxm` scripts via `kortral_check_hxm` (or `kortral --check-hxm -`) before solving.
4. **Solve with an explicit hard time budget** (`time_limit_ms`, e.g., `2000`–`10000`).
5. **Audit every returned field** before answering the user:
   - Require `violation <= 1e-6` before claiming feasibility.
   - Report exact `status` (`Optimal`, `Feasible`, `Infeasible`, `Unbounded`, `Unknown`), `objective`, `dual_bound`, and `gap_pct`.
   - Never call a `Feasible` (non-zero gap) solution "proven optimal".
6. **Self-Heal on `Infeasible`:** Immediately call `kortral_diagnose_iis` (or `kortral --solve-json - --iis`) with the **same model**. Explain the returned `conflicting_constraints`, `conflicting_lower_bounds`, and `conflicting_upper_bounds` in plain domain terms and propose minimal relaxations verified by re-solving.

---

## 2. Tool Selection Decision Tree

| Problem Type | Preferred MCP Tool (`kortral --mcp`) | CLI Equivalent (No MCP) |
|---|---|---|
| **Allocation, blending, staffing, portfolio, supply chain, facility location, knapsack (LP / MILP)** | `kortral_solve_model` (always returns `binding_constraints`; set `include_slacks: true` for slacks, `compute_duals: true` for LP shadow prices, `emit_lean4_cert: true` for Lean 4 proof) | `kortral --solve-json - [--slacks] [--duals] [--lean4-cert]` |
| **Why is my model infeasible?** | `kortral_diagnose_iis` | `kortral --solve-json - --iis` |
| **Two competing goals (Cost vs. Carbon, Profit vs. Risk)** | `kortral_pareto_sweep` (augmented ε-constraint: finds convex AND interior integer trade-offs in one call) | `kortral --pareto-json -` |
| **Delivery / fleet routing with vehicle capacities (CVRP)** | `kortral_solve_vrp` (named depot + customers -> verified routes & loads; pass `300–500 ms` for `< 30` stops) | `kortral --solve-vrp -` |
| **Nonlinear / quadratic / Global Nonconvex MINLP** | `kortral_check_hxm` → `kortral_solve_text(format="hxm")` | `kortral --check-hxm model.hxm && kortral model.hxm` |
| **Scheduling, rostering, AllDifferent, DFA (`regular`), Cumulative (CP-SAT)** | `kortral_solve_text(format="fzn")` (or `"hxm"`) | `kortral model.fzn hxTimeLimit=5` |
| **Existing `.mps`, `.lp`, or `.nl` file (+ optional VIPR proof)** | `kortral_solve_text(format="mps"\|"lp"\|"nl", emit_vipr=true)` | `kortral model.mps hxTimeLimit=5 [--proof out.vipr] [--iis]` |

---

## 3. Minimal Copy-Paste Examples

### Named JSON LP / MILP (`kortral_solve_model` or `kortral --solve-json -`)

```json
{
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
}
```

### CLI Pipe (Zero Temp Files)

```bash
kortral --solve-json - << 'EOF'
{
  "variables": [
    { "name": "x", "type": "continuous", "lb": 0, "ub": 10 },
    { "name": "y", "type": "continuous", "lb": 0, "ub": 10 }
  ],
  "constraints": [
    { "name": "cap", "terms": { "x": 1, "y": 2 }, "sense": "<=", "rhs": 12 }
  ],
  "objective": { "sense": "max", "terms": { "x": 3, "y": 5 } },
  "compute_duals": true
}
EOF
```

---

## 4. Modeling Hygiene (Avoid Common Agent Traps)

- **Always name every constraint** (`"name": "max_budget_q1"`): when `kortral_diagnose_iis` runs, named constraints produce crystal-clear business explanations.
- **Keep Big-M values tight:** Never use `1e9` when a domain bound like `max_demand = 500` suffices—loose Big-M weakens LP relaxations and harms numerical conditioning.
- **Control context-window tokens:** Set `"nonzero_only": true` for models with > 50 variables (automatic above 100 variables).
- **Sensitivity / Shadow Prices:** Only continuous LPs have exact dual shadow prices (`compute_duals: true`). For MILPs, either fix integers or relax integer variables to `"continuous"` to inspect marginal values.
- **Bottlenecks without mental math:** Read `binding_constraints` directly from `kortral_solve_model` (and pass `"include_slacks": true` for exact `activity` & `slack` per constraint).
- **VRP latency:** `kortral_solve_vrp` refines routes for its full `time_limit_ms` budget (defaults to `500 ms` for `<= 30` stops, `1500 ms` for larger fleets). Pass `300–500 ms` for small fleets to keep tool calls snappy.
- **HXM Syntax Gotcha:** Array literals use **braces** `{1, 2, 3}` inside `function input()`, and half-open loops use **three dots** `0...N`. Always run `kortral_check_hxm` first.

---

## 5. Installing Kortral MCP Server (`2026-07-28` Dual-Era)

Build once (`cargo build --locked --release`), then register the single binary:

### OpenCode (`opencode.json`)
```json
{
  "mcp": {
    "kortral": {
      "type": "local",
      "command": ["/path/to/kortral/target/release/kortral", "--mcp"]
    }
  }
}
```

### Claude Code / Claude Desktop / Cursor / Codex (`mcpServers`)
```json
{
  "mcpServers": {
    "kortral": {
      "command": "/path/to/kortral/target/release/kortral",
      "args": ["--mcp"]
    }
  }
}
```

### Remote Multi-Tenant Cloud Agents (Streamable HTTP + MCP Tasks)

```bash
# Start MCP 2026-07-28 Streamable HTTP server with Bearer Auth & Origin allowlist
./target/release/kortral --mcp-http \
  --bind 127.0.0.1:8080 \
  --path /mcp \
  --auth-token "$KORTRAL_API_TOKEN" \
  --allow-origin https://app.example.com
```

- **MCP Tasks (`io.modelcontextprotocol/tasks`, SEP-2663):** When a client advertises `io.modelcontextprotocol/tasks`, solves with `time_limit_ms > 15000` (up to `3,600,000 ms` = 60 min for hard MIPLIB proofs) or `"async_task": true` immediately return `CreateTaskResult` (`resultType: "task"`, `taskId`), polled via `tasks/get` and cooperatively cancelled via `tasks/cancel`, with per-token tenant isolation.
- **Health Check:** `GET /healthz` returns `200 OK` JSON for Kubernetes / Cloud Run readiness probes.

---

## 6. Reference Files (Load On Demand)

- [`references/schemas.md`](references/schemas.md) — Complete JSON input/output schemas for `kortral_solve_model`, `kortral_diagnose_iis`, `kortral_pareto_sweep`, `kortral_solve_vrp`, and `kortral_solve_text`.
- [`references/hxm-guide.md`](references/hxm-guide.md) — Concise `.hxm` (Nonlinear / MINLP / Combinatorial) and FlatZinc `.fzn` (CP-SAT) modeling templates.
