# Tool inputs and outputs

[Agent skill](../SKILL.md) · [HXM and FlatZinc guide](hxm-guide.md) · [AI agent guide](../../../docs/ai-agents.md)

This page lists every field the seven Kortral tools accept and return. The same JSON works over MCP and on the command line.

**Rules that apply to all tools**

- Tools only calculate. They never change files or data.
- `time_limit_ms` is in milliseconds. The default is 5,000. Values below 10 become 10, and values above 3,600,000 (one hour) become one hour.
- The same input and `seed` normally give the same answer. A solve that is stopped by the clock can differ between machines.
- Every answer includes `wall_ms`, the time it took.

| Tool | Use it to | Command line |
|---|---|---|
| [`kortral_solve_model`](#kortral_solve_model) | Find the best plan for amounts, whole numbers and yes-or-no choices | `kortral --solve-json -` |
| [`kortral_diagnose_iis`](#kortral_diagnose_iis) | Find out why a model is impossible | `kortral --solve-json - --iis` |
| [`kortral_pareto_sweep`](#kortral_pareto_sweep) | See the trade-off between two goals | `kortral --pareto-json -` |
| [`kortral_solve_vrp`](#kortral_solve_vrp) | Plan delivery routes | `kortral --solve-vrp -` |
| [`kortral_solve_text`](#kortral_solve_text) | Solve a model written in HXM, FlatZinc, LP, MPS or NL | `kortral FILE` |
| [`kortral_check_hxm`](#kortral_check_hxm) | Check an HXM model for mistakes without solving it | `kortral --check-hxm -` |
| [`kortral_capabilities`](#kortral_capabilities) | List the version, formats and limits | `kortral --capabilities` |

---

## `kortral_solve_model`

### Input

| Field | Needed | Meaning |
|---|---|---|
| `variables` | yes | The things you can decide. At least one. |
| `variables[].name` | yes | A unique name. |
| `variables[].type` | no | `"continuous"` (any amount, the default), `"integer"` (whole numbers) or `"binary"` (0 or 1). |
| `variables[].lb`, `ub` | no | Lowest and highest value. The default is 0 and no upper limit. For `binary` it is 0 and 1. |
| `constraints` | no | The rules. |
| `constraints[].name` | no | A name. Always give one: it is what you see when rules clash. |
| `constraints[].terms` | yes | A number for each variable, such as `{ "tables": 2, "chairs": 1 }`. |
| `constraints[].sense`, `rhs` | one of the two forms | `"<="`, `">="` or `"="`, and the number on the right. |
| `constraints[].lb`, `ub` | one of the two forms | A range, instead of `sense` and `rhs`. |
| `objective` | yes | The goal: `sense` (`"min"` or `"max"`), `terms`, and an optional fixed `offset`. |
| `time_limit_ms`, `seed` | no | See above. |
| `include_slacks` | no | Also return how much of each rule is used and left over. |
| `compute_duals` | no | Also return shadow prices: what one more unit of each limit is worth. Only for models where every variable is continuous. |
| `emit_lean4_cert` | no | Also return a short Lean 4 text. It checks only that the bound and the score are in the right order. It is not a proof that the plan is best. |
| `nonzero_only` | no | Leave out variables that are 0. On by default above 100 variables. |
| `max_values` | no | Return at most this many values. The default is 500. |
| `async_task` | no | MCP only. Start the solve and return a task to check later. See [long solves](../../../docs/ai-agents.md#long-solves). |

```json
{
  "variables": [
    { "name": "tables", "type": "integer", "lb": 0, "ub": 40 },
    { "name": "chairs", "type": "integer", "lb": 0 }
  ],
  "constraints": [
    { "name": "work", "terms": { "tables": 2, "chairs": 1 }, "sense": "<=", "rhs": 100 },
    { "name": "wood", "terms": { "tables": 1, "chairs": 1 }, "sense": "<=", "rhs": 80 }
  ],
  "objective": { "sense": "max", "terms": { "tables": 40, "chairs": 30 } },
  "include_slacks": true
}
```

### Output

```json
{
  "status": "Optimal",
  "objective": 2600,
  "dual_bound": 2600,
  "gap_pct": 0,
  "violation": 0,
  "values": { "tables": 20, "chairs": 60 },
  "values_truncated": false,
  "binding_constraints": ["work", "wood"],
  "constraint_slacks": {
    "work": { "activity": 100, "ub": 100, "slack": 0, "binding": true },
    "wood": { "activity": 80, "ub": 80, "slack": 0, "binding": true }
  },
  "num_vars": 2,
  "num_constraints": 2,
  "nodes": 2,
  "lp_iters": 6,
  "wall_ms": 7.9
}
```

| Field | Meaning |
|---|---|
| `status` | `Optimal`: proven best. `Feasible`: keeps every rule, no proof. `Infeasible`: the rules clash. `Unbounded`: a limit is missing. `Unknown`: no plan found in time. |
| `objective` | The score of the plan, or `null` if there is no plan. |
| `dual_bound` | The score that no plan can beat, as far as Kortral knows. |
| `gap_pct` | The distance between the two, in percent. A gap of 1 means at most 1% is left to gain. |
| `violation` | The largest amount by which any rule is missed. Accept a plan only if this is at most `0.000001`. |
| `values` | The plan. **Ignore it unless the status is `Optimal` or `Feasible`.** |
| `binding_constraints` | The rules that hold you back. At most 50 names. |
| `shadow_prices`, `reduced_costs` | With `compute_duals`. In the example above with continuous variables, one more hour is worth $10 and one more plank $20. |
| `duals_note` | Explains why there are no shadow prices when the model has whole numbers. |
| `lean4_certificate` | With `emit_lean4_cert`: `lean4` is the text. `verified_independent` says whether Kortral recalculated the plan and the bound with the same result. For a proof that others can check, use `emit_vipr` in [`kortral_solve_text`](#kortral_solve_text). |
| `hint` | What to do next when the model is impossible. |

---

## `kortral_diagnose_iis`

Send the same `variables`, `constraints` and `objective` as before. You get back a smallest group of rules and limits that cannot all be true. Remove or loosen any one of them, and that conflict is gone. (Specialists call this group an IIS.)

```json
{
  "status": "IisFound",
  "verified_infeasible": true,
  "verified_minimal": true,
  "conflicting_constraints": [
    { "index": 0, "name": "wood", "lb": null, "ub": 80 },
    { "index": 1, "name": "promise_to_hotel", "lb": 30, "ub": null },
    { "index": 2, "name": "promise_to_cafe", "lb": 60, "ub": null }
  ],
  "conflicting_lower_bounds": [],
  "conflicting_upper_bounds": [],
  "suggested_next_step": "Relax at least one constraint or variable bound listed above ...",
  "wall_ms": 0.1
}
```

- `verified_minimal` is `false` if time ran out. The group is then a real conflict, but it may contain rules that are not needed.
- `NoIisFound` means that the model has a solution, or that time ran out.
- A model can hold several separate conflicts. Fix one, then solve again.

---

## `kortral_pareto_sweep`

Send a complete model, plus:

| Field | Needed | Meaning |
|---|---|---|
| `secondary_objective` | yes | The second goal, written like `objective`. |
| `steps` | no | How many points to try, from 2 to 25. The default is 5. |

```json
{
  "status": "Ok",
  "method": "augmented_epsilon_constraint",
  "steps_requested": 4,
  "num_pareto_points": 2,
  "pareto_points": [
    { "primary_objective": 2600, "secondary_objective": 160, "status": "Optimal", "gap_pct": 0, "values": { "tables": 20, "chairs": 60 } },
    { "primary_objective": 2460, "secondary_objective": 104, "status": "Optimal", "gap_pct": 0, "values": { "tables": 6, "chairs": 74 } }
  ],
  "wall_ms": 2.4
}
```

The points run from best on the first goal to best on the second. No point in the list is worse than another on both goals. You may get fewer points than you asked for, because duplicates are removed. The time limit covers the whole sweep. `NoFeasiblePoints` means no plan was found.

---

## `kortral_solve_vrp`

| Field | Needed | Meaning |
|---|---|---|
| `depot` | yes | `x`, `y` and an optional `name`. Every route starts and ends here. |
| `customers` | yes | A list with `name`, `x`, `y` and `demand` (a whole number, 0 or more). |
| `capacity` | yes | What one vehicle can carry. A whole number. |
| `time_limit_ms` | no | The default is 500 for up to 30 customers and 1,500 for more. |

```json
{
  "depot": { "name": "Depot", "x": 50, "y": 50 },
  "capacity": 20,
  "customers": [
    { "name": "Bakery", "x": 45, "y": 80, "demand": 8 },
    { "name": "School", "x": 55, "y": 82, "demand": 9 }
  ],
  "time_limit_ms": 300
}
```

The answer has `routes`, each with `vehicle`, `stops` (names, including the depot at both ends), `load`, `capacity` and `distance`. It also has `total_distance`, `num_routes`, `num_customers`, `initial_distance`, `moves_accepted` and `verified`.

- `verified: true` means that every customer is visited once and no vehicle is overloaded. **It does not mean the routes are proven shortest.**
- Distances are straight lines in the units of your coordinates. Streets, time windows, driver hours and a maximum number of vehicles are not included.
- A customer whose demand is larger than the capacity gives an error.

---

## `kortral_solve_text`

| Field | Needed | Meaning |
|---|---|---|
| `format` | yes | `"hxm"`, `"fzn"`, `"lp"`, `"mps"` or `"nl"`. |
| `source` | yes | The model text. |
| `input_data` | no | Data for an HXM model that reads a file. |
| `time_limit_ms`, `seed`, `async_task` | no | As above. |
| `diagnose_iis` | no | For `lp` and `mps`: look for a conflict instead of solving. |
| `emit_vipr` | no | For `lp` and `mps`: also return a proof that other programs can check. |

The answer has `status`, `objective`, `values` and `violation`, plus fields that depend on the format. For FlatZinc models, `values` uses the variable names from your model.

- With `diagnose_iis`, the answer is `{ "iis": { "rows": [0, 1], ... } }`. Rows are numbered from 0, in the order of the file. `iis` is `null` if there is no conflict.
- With `emit_vipr`, the proof is in `vipr_proof`. It is `null` if a complete proof could not be made in time.
- A curved HXM or NL model may return `Feasible` even if the plan is the best one, because some methods for curves cannot prove it.

---

## `kortral_check_hxm`

Send `source`, and `input_data` if the model reads data. A correct model returns its size:

```json
{ "ok": true, "num_vars": 1, "num_constraints": 0, "num_objectives": 1, "num_nodes": 4 }
```

A mistake returns its place:

```json
{ "ok": false, "error": "1:37: expected ';', got 'maximize'", "line": 1, "column": 37, "hint": "Remember HXM array literals use braces ..." }
```

This finds mistakes in the writing. It cannot tell whether the model describes your problem correctly.

---

## `kortral_capabilities`

Takes no input. Returns `name`, `version`, `safe_rust`, `formats`, `mcp_tools`, `mcp_transports`, `cli_agent_flags`, `default_time_limit_ms`, `max_time_limit_ms` and a few facts about the build.
