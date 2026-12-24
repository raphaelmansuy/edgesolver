# HXM and FlatZinc guide

[Agent skill](../SKILL.md) · [Tool inputs and outputs](schemas.md)

Use **HXM** when the model has formulas and curves. Use **FlatZinc** when it is about order and time. For plain sums, the JSON model of `kortral_solve_model` or an LP file is simpler.

## HXM in one minute

```text
function input() {
    weight = {13, 17, 19, 23};
    value  = {14, 19, 21, 26};
}

function model() {
    for [i in 0...4] { take[i] <- bool(); }                 // the decisions
    constraint sum[i in 0...4](weight[i] * take[i]) <= 45;  // a rule
    maximize   sum[i in 0...4](value[i] * take[i]);         // the goal
}
```

- `=` stores data. `<-` creates a decision or a formula that depends on decisions.
- Lists use braces: `{1, 2, 3}`.
- `0...4` means 0, 1, 2, 3. With two dots, `0..4` also includes 4.
- Every statement ends with a semicolon.

| To decide | Write |
|---|---|
| Yes or no | `bool()` |
| A whole number | `int(low, high)` |
| Any amount | `float(low, high)` |
| An order | `list(n)` |
| A group | `set(n)` |
| A start and an end | `interval(low, high)` |

You can calculate with `+ - * /`, `pow(x, 2)`, `sqrt`, `exp`, `log`, `sin`, `cos`, `abs`, `min`, `max`, `sum[i in 0...n](...)` and `condition ? a : b`.

Ready-made rules: `distinct`, `partition`, `disjoint`, `cover` and `cumulative`.

### A model with a curve

Two amounts are multiplied, so the rule is a curve:

```text
function model() {
    boost <- bool();
    x <- float(0, 6);
    y <- float(0, 6);

    constraint x * y >= 4 - 2 * boost;
    constraint x + y <= 8;
    minimize 2 * x + 3 * y + 4 * boost;
}
```

The lowest cost is about 9.80. Check a model with `kortral_check_hxm` before you solve it. A curved model may return `Feasible` without proof.

## FlatZinc in one minute

FlatZinc lists variables, then rules, then the goal. This is a small workshop: three jobs share one machine, and the last job should end as early as possible.

```text
var 0..20: start_a;
var 0..20: start_b;
var 0..20: start_c;
var 0..20: finish;

% One job at a time. The jobs take 5, 4 and 3 hours.
constraint fzn_disjunctive([start_a, start_b, start_c], [5, 4, 3]);

% The finish comes after every job: start + hours <= finish
constraint int_lin_le([1, -1], [start_a, finish], -5);
constraint int_lin_le([1, -1], [start_b, finish], -4);
constraint int_lin_le([1, -1], [start_c, finish], -3);

solve minimize finish;
```

The answer is 12.

| Rule | Meaning |
|---|---|
| `int_lin_le([2, 3], [x, y], 10)` | 2x + 3y is at most 10 |
| `int_lin_eq([1, 1], [x, y], 5)` | x + y is exactly 5 |
| `int_ne(x, y)` | x and y differ |
| `fzn_all_different_int([x, y, z])` | All values differ |
| `fzn_disjunctive([starts], [lengths])` | One at a time |
| `fzn_cumulative([starts], [lengths], [needs], limit)` | Together never more than the limit |
| `fzn_circuit([next])` | One round trip through all places |
| `fzn_regular(...)` | Only allowed patterns, such as rest after a night shift |

All numbers are whole numbers. For half hours, count in half hours. Use small ranges: `0..20` is much faster than `0..1000000`.

### A roster with a pattern

Five days, 1 is a day shift and 2 is a night shift. Two nights in a row are not allowed. We want as many nights as possible, because `total` counts a night as 2:

```text
var 1..2: d1; var 1..2: d2; var 1..2: d3; var 1..2: d4; var 1..2: d5;
var 5..10: total;

% The table says where each shift leads. From "after a night" (state 2),
% another night leads to 0, which means forbidden.
constraint fzn_regular([d1, d2, d3, d4, d5], 2, 2, [1, 2, 1, 0], 1, {1, 2});
constraint int_lin_eq([1, 1, 1, 1, 1, -1], [d1, d2, d3, d4, d5, total], 0);

solve maximize total;
```

The answer is 8: night, day, night, day, night.
