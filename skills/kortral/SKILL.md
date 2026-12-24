---
name: kortral
description: Find the best plan, schedule, mix, route, price or selection with the Kortral solver, through MCP (`kortral --mcp`) or the command line (`kortral --solve-json`). Use it whenever the user asks to optimize, maximize, minimize, allocate, schedule, roster, route, blend, price, or choose within limits, wants to compare two goals, wants to know what limits a plan or what one more unit is worth, or asks why a set of rules or promises cannot all be kept. Handles linear, whole-number, routing, scheduling and nonlinear models.
---

# Kortral

Kortral finds the best plan for a model you write, and says whether it is proven. **You write the model. Kortral does the arithmetic. Never calculate, estimate or round the answer yourself.**

## Steps

1. **List the model in words.** Decisions, one goal, and every rule. Ask the user about anything unclear or missing.
2. **Choose a tool** from the table.
3. **Write the model.** Give every rule a name that says whose rule it is, such as `hotel_order` or `max_hours`.
4. **Solve with a time limit.** 2,000 to 10,000 ms is a good start.
5. **Check the answer** before you use it:
   - Use the plan only if `status` is `Optimal` or `Feasible` **and** `violation` is at most `0.000001`.
   - Say “proven best” only for `Optimal`. For `Feasible`, report `gap_pct` if there is one.
   - Ignore `values` for every other status.
6. **If the status is `Infeasible`,** call `kortral_diagnose_iis` with the same model. Explain the clash in plain words, offer two or three ways out, and solve again after the user chooses.
7. **Report** the plan, its score, the rules that limit it (`binding_constraints`), and the assumptions you made.

## Which tool?

| The question is about | MCP tool | Command line |
|---|---|---|
| Amounts, whole numbers, yes-or-no choices: mixes, budgets, staffing, locations | `kortral_solve_model` | `kortral --solve-json FILE` |
| Why the rules cannot all be kept | `kortral_diagnose_iis` | `kortral --solve-json FILE --iis` |
| A trade-off between two goals | `kortral_pareto_sweep` | `kortral --pareto-json FILE` |
| Vehicles with a capacity that visit customers | `kortral_solve_vrp` | `kortral --solve-vrp FILE` |
| Order and time: schedules, rosters, “one at a time” | `kortral_solve_text`, format `fzn` | `kortral FILE.fzn hxTimeLimit=5` |
| Curves: price times demand, powers, products of decisions | `kortral_check_hxm`, then `kortral_solve_text`, format `hxm` | `kortral FILE.hxm hxTimeLimit=5` |
| An existing `.lp`, `.mps` or `.nl` file | `kortral_solve_text` | `kortral FILE hxTimeLimit=5` |

Use `-` as FILE to send the model through standard input.

## Example

```json
{
  "variables": [
    { "name": "tables", "type": "integer", "lb": 0, "ub": 40 },
    { "name": "chairs", "type": "integer", "lb": 0 }
  ],
  "constraints": [
    { "name": "work_hours", "terms": { "tables": 2, "chairs": 1 }, "sense": "<=", "rhs": 100 },
    { "name": "planks", "terms": { "tables": 1, "chairs": 1 }, "sense": "<=", "rhs": 80 }
  ],
  "objective": { "sense": "max", "terms": { "tables": 40, "chairs": 30 } },
  "time_limit_ms": 2000
}
```

The answer is 20 tables and 60 chairs, score 2,600, status `Optimal`.

## Patterns you will need

| In words | In the model |
|---|---|
| We cannot use more than we have | `2 tables + 1 chairs <= 100` |
| Everyone is served exactly once | `from_north + from_south = 1` |
| Only if it is switched on | `amount - 500 open <= 0`, where 500 is the most it could ever be |
| One or the other, not both | `a + b <= 1` |
| If A then also B | `a - b <= 0` |
| Stock now = stock before + in - out | `stock2 - stock1 - bought2 + sold2 = 0` |

More complete models are in [Business problems in plain English](../../docs/business-problems.md). For whole conversations, with the questions to ask first and replies to copy, see [Five days with an AI agent and Kortral](../../docs/ai-agent-scenarios.md).

## Ask before you solve

Requests leave things out. These questions change results most often:

- What does it cost to have or start something at all (a supplier, a site, a shift)?
- From which amount does a discount count, and on what?
- Is this number a minimum, a target or a maximum?
- What happens today? Solve or score that plan too, so that you can say what the new one is worth.
- How much spare capacity do you want? The best plan has none unless you ask for it.

## Avoid these mistakes

- **A huge number for “no limit”.** Use the real maximum, such as 500. A number like 1,000,000,000 makes solving slow and inexact.
- **Mixed units.** Hours in one rule and minutes in another give a wrong plan without any warning.
- **Wishes written as rules.** Put a wish in the goal with a price. Keep rules for things that must hold.
- **Shadow prices with whole numbers.** `compute_duals` works only if every variable is continuous. For whole numbers, solve again with one more unit and compare.
- **Calling routes “optimal”.** `kortral_solve_vrp` finds good routes without proof. It uses straight-line distances and knows no time windows and no maximum number of vehicles.
- **Calling the Lean text a proof.** `emit_lean4_cert` checks only that two numbers are in the right order. For a proof that others can check, use `emit_vipr` with an `lp` or `mps` model.
- **Long answers.** Set `"nonzero_only": true` for models with many variables.
- **HXM writing.** Lists use braces, `{1, 2, 3}`, inside `function input()`. Loops use three dots, `0...n`, and leave out `n`.

## Set up

```bash
cargo build --locked --release
claude mcp add kortral -- /path/to/kortral/target/release/kortral --mcp
```

For other assistants, a shared server and long solves, see the [AI agent guide](../../docs/ai-agents.md).

## Look up

- [Tool inputs and outputs](references/schemas.md): every field
- [HXM and FlatZinc guide](references/hxm-guide.md): curves, schedules and rosters
