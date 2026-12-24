# HXM & FlatZinc Quick Reference for AI Agents

Always pre-validate `.hxm` models with `kortral_check_hxm` (or `kortral --check-hxm -`) before solving.

---

## 1. HXM Nonlinear / Global Nonconvex MINLP Template

```text
function model() {
    y  <- bool();
    x1 <- float(0, 6);
    x2 <- float(0, 6);

    constraint x1 * x2 >= 4 - 2 * y;
    constraint x1 + x2 <= 8;
    minimize 2 * x1 + 3 * x2 + 4 * y;
}
```

## 2. HXM Knapsack / Indexed Array Template

Notice: array literals use **braces `{...}`** inside `function input()`, and half-open loops use **`0...N`** (three dots).

```text
function input() {
    weights = {13, 17, 19, 23, 29, 31};
    values  = {14, 19, 21, 26, 33, 35};
}

function model() {
    for [i in 0...6] { x[i] <- bool(); }
    constraint sum[i in 0...6](weights[i] * x[i]) <= 60;
    maximize   sum[i in 0...6](values[i] * x[i]);
}
```

### Supported HXM Decisions & Structural Constraints
- Decisions: `bool()`, `int(lo, hi)`, `float(lo, hi)`, `list(n)`, `set(n)`, `interval(lo, hi)`
- Algebraic ops: `+`, `-`, `*`, `/`, `^`, `exp`, `log`, `sin`, `cos`, `sqrt`, `abs`, `min`, `max`, `sum[i in 0...N](...)`
- Structural globals: `distinct(...)`, `partition[k in 0...K](seq[k])`, `disjoint(...)`, `cover(...)`, `cumulative(...)`

---

## 3. FlatZinc (`.fzn`) CP-SAT Scheduling Template

Use `kortral_solve_text(format="fzn")` for shift rostering, `alldifferent`, `cumulative`, `disjunctive`, `circuit`, `diffn`, and DFA (`fzn_regular`) automata:

```fzn
var 1..2: d1; var 1..2: d2; var 1..2: d3; var 1..2: d4; var 1..2: d5;
var 5..10: total;

% State 1 = Day, State 2 = Night; forbid consecutive Night shifts (state 2, symbol 2 -> 0)
constraint fzn_regular([d1, d2, d3, d4, d5], 2, 2, [1, 2, 1, 0], 1, {1, 2});
constraint int_lin_eq([1, 1, 1, 1, 1, -1], [d1, d2, d3, d4, d5, total], 0);

solve maximize total;
```
