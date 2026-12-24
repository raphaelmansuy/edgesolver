# Kortral Agent JSON Schemas & Worked Payloads

All tools are read-only, deterministic (given `seed`), and enforce strict millisecond hard deadlines (`time_limit_ms`, default `5000`, max `300000`).

---

## 1. `kortral_solve_model` (LP / MILP)

### Input Fields
- `variables` (required, non-empty array):
  - `name`: unique non-empty string
  - `type`: `"continuous"` (default), `"integer"`, or `"binary"`
  - `lb` / `ub`: optional numbers (defaults: `[0, +inf]` for continuous/integer, `[0, 1]` for binary)
- `constraints` (optional array):
  - `name`: optional human-readable identifier (strongly recommended for IIS diagnostics)
  - `terms`: object mapping `var_name -> finite_number`
  - Either `sense` (`"<="`, `">="`, `"="`) + `rhs`, **or** ranged `lb` and/or `ub`
- `objective` (required):
  - `sense`: `"min"` or `"max"`
  - `terms`: object mapping `var_name -> finite_number`
  - `offset`: optional constant (default `0`)
- Optional flags: `time_limit_ms`, `seed`, `nonzero_only`, `max_values`, `include_slacks` (exact per-constraint `activity`, `slack`, `binding`), `compute_duals` (continuous LP shadow prices, reduced costs & slacks), `emit_lean4_cert` (emits independently replayed `KortralCert` Lean 4 certificate).

### Key Output Fields
- `status`: `"Optimal" | "Feasible" | "Infeasible" | "Unbounded" | "Unknown"`
- `objective`, `dual_bound`, `gap_pct`, `violation`
- `values`: `{ var_name: value }`, `values_truncated`
- `binding_constraints`: compact list of active/bottleneck constraint names
- `constraint_slacks`: `{ con_name: { activity, lb?, ub?, slack, binding } }` (when `include_slacks` or `compute_duals` is true)
- `shadow_prices` & `reduced_costs` (when `compute_duals: true` on continuous LP)
- `lean4_certificate`: `{ verified_independent, lean4 }` (when `emit_lean4_cert: true`)
- `hint`: automatic recovery hint when `status == "Infeasible"`

---

## 2. `kortral_diagnose_iis` (Minimal IIS Conflict Refiner)

Pass the exact same `variables`, `constraints`, `objective`, and optional `time_limit_ms` as `kortral_solve_model`.

### Output
```json
{
  "status": "IisFound",
  "verified_infeasible": true,
  "verified_minimal": true,
  "conflicting_constraints": [{ "index": 0, "name": "min_demand", "lb": 100.0, "ub": null }],
  "conflicting_lower_bounds": [],
  "conflicting_upper_bounds": [{ "index": 0, "name": "factory_a", "ub": 80.0 }],
  "suggested_next_step": "Relax at least one constraint or variable bound listed above...",
  "wall_ms": 0.8
}
```

---

## 3. `kortral_pareto_sweep` (Two-Objective Trade-off Frontier)

Takes a full `kortral_solve_model` payload plus:
- `secondary_objective`: `{ "sense": "min" | "max", "terms": { ... }, "offset": 0 }`
- `steps`: integer `2..=25` (default `5`)

Returns strictly non-dominated `pareto_points`:
```json
{
  "status": "Ok",
  "steps_requested": 5,
  "num_pareto_points": 3,
  "pareto_points": [
    { "weight_primary": 1.0, "primary_objective": 120.0, "secondary_objective": 45.0, "status": "Optimal", "values": { ... } }
  ],
  "wall_ms": 14.2
}
```

---

## 4. `kortral_solve_vrp` (Capacitated Vehicle Routing)

```json
{
  "depot": { "name": "Warehouse", "x": 50, "y": 50 },
  "capacity": 25,
  "customers": [
    { "name": "StoreA", "x": 20, "y": 75, "demand": 8 },
    { "name": "StoreB", "x": 25, "y": 80, "demand": 9 },
    { "name": "StoreC", "x": 80, "y": 25, "demand": 12 },
    { "name": "StoreD", "x": 75, "y": 20, "demand": 10 }
  ],
  "time_limit_ms": 1000
}
```

Returns `verified: true`, `total_distance`, `num_routes`, and per-vehicle named `stops`, `load`, `capacity`, and `distance`.

---

## 5. `kortral_solve_text` & `kortral_check_hxm`

- `kortral_check_hxm`: `{ "source": "...", "input_data": "..." }` → `{ "ok": true, "num_vars": ..., "num_constraints": ... }` or `{ "ok": false, "error": "...", "line": ..., "column": ..., "hint": "..." }`.
- `kortral_solve_text`: `{ "format": "hxm" | "lp" | "mps" | "nl" | "fzn", "source": "...", "time_limit_ms": 5000, "diagnose_iis": false, "emit_vipr": false }`.
