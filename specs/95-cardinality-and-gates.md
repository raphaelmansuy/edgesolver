# Experiment 95 — proving more at the root

22 December 2026 · [Prior assessment](94-december-assessment.md) · [Reproduction and verification](transfer95/README.md)

**Result.** On opt1217 the existing engine repeatedly found a plan worth −16 but failed to prove it. Kortral now establishes −16 at one root node across three seeds and three equivalent layouts. On the original bley_xs2 model it now returns verified plans instead of a false infeasibility status. The more diverse panel showed little movement in general solution quality.

## Why these two changes

The useful outputs of a minimization search are a feasible objective and a defensible lower bound. The interval between them measures remaining uncertainty. A million additional pivots that improve neither endpoint have limited immediate value. Here I measured time, nodes and the outcomes themselves. Node accounting differs across solvers.

Recent [HiGHS releases](https://github.com/ERGO-Code/HiGHS/releases) discuss faster clique partitioning and root separation. [SCIP 10.1](https://scipopt.org/doc/html/RN10.php) provides a way to compare several cut families on the same aggregation. [2026 research on clique probing](https://optimization-online.org/2026/01/clique-probing-for-mixed-integer-programs/) studies information gained from mutually exclusive variables. [Gurobi 14](https://www.gurobi.com/company/newsroom/gurobi-releases-version-14.0-with-major-performance-advances-to-expand-what%E2%80%99s-possible-with-optimization) explicitly prioritizes early feasible solutions. These informed the engineering questions. No commercial engine was run here.

### 1. Count scarce choices once

For a shared variable, orient each usable inequality as

    t ≤ bᵢ + Σⱼ wᵢⱼ ℓᵢⱼ

where t is the objective-improving direction of a variable, each literal ℓ is x or 1−x, and every weight is positive. With k active choices, the right side is at most bᵢ plus the k largest weights. To strictly exceed that prefix requires at least k+1 active occurrences in this row.

Pool all prefixes, including the empty prefix and excluding the full prefix. A value of t above K+1 pooled thresholds would need at least K+1 active occurrences. If at most K can be active, the threshold at zero-based index K is an upper bound. The full sum of each row is another upper bound. Tied thresholds require strict comparison. Per-row sorting followed by one order statistic avoids a sequence of feasibility solves.

A variable present as p positive and q complemented literals contributes at most max(p,q). Its preferred value earns |p−q| extra occurrences over the other endpoint. In each disjoint conflict clique at most one preferred endpoint is available. Keep the largest such increment and remove the others from the budget. Omitting conflicts only weakens this argument.

The [bound computation](../src/search/mip/cardinality.rs) reuses [conflict extraction](../src/search/mip/conflict_price.rs). It accepts signed unit pivots with bounded integral row data and binary choices, with caps on matrix size and candidate count. The actual prefix sums fit in exact integer arithmetic. It prices the resulting box with the existing conservative dual evaluator. The algorithm does not branch on model names or reference answers.

**TRIZ separation by function.** The first prototype applied the bound to the LP itself. Its bound improved to −16 but its two-second development plan worsened to −15. Changing the LP changed its guidance for feasibility search. The [integrated version](../src/search/mip.rs#L4085) passes the stronger scalar into the root bound while retaining the original fractional guide, basis and reduced-cost pricing. It closes the gap as soon as the plan matches. No additional LP rows are needed.

**Independent proof.** To improve −16 on opt1217, each of 16 rows needs an integer gain of at least 17, even though the shared variable is continuous. The smallest required counts sum to 49. The assignment equalities allow only 48. [Separate Python verification](transfer95/proof.py) reads the original HiGHS matrix, checks the disjoint sets, and evaluates all 36 rounded plans with integer arithmetic. All three layouts gave the [same contradiction](transfer95/proof.txt). This is an instance-specific external proof, separate from VIPR export.

| Nine runs per solver, two-second cap | Closed | Median solve time | Total reported nodes |
|---|---:|---:|---:|
| Previous Kortral | 0/9 | 1,951 ms | 6,595 |
| Kortral with both changes | 9/9 | 25.3 ms | 9 |
| HiGHS 1.16.1 | 9/9 | 73.1 ms | 9 |
| SCIP 10.0.2 | 9/9 | 99.2 ms | 9 |

[Full measurements](transfer95/runs.csv). The nine runs represent one underlying problem. Parent timings are censored by the deadline. A [final repeat](transfer95/repeat.txt) closed all nine again at a pooled median of 23.1 ms.

The [generated transfer test](transfer95/transfer.py) uses three sizes and two equivalent encodings with complemented choices and opposite pivot directions. With (k+1)n−1 items and n recipients, one recipient gets at most k items worth at most five each. Giving each recipient k designated items attains 5k. All four solvers found the best plan in all six cases. The previous build proved none in one second. Kortral, HiGHS and SCIP each [proved all six](transfer95/transfer.txt). Median times were 12.1, 20.2 and 45.0 ms respectively. These cases intentionally exercise the mechanism. They are not six independent application families.

### 2. Replace extreme coefficients with the largest useful demand

The first comparison stopped at bley_xs2 when the default HiGHS import rejected the file. SCIP also rejected the original coefficient magnitude at its default infinity threshold. The previous Kortral and the cardinality-only build both reported infeasibility on three seeds. The data contain 1,333 coefficients of 10²⁰. A feasible original-space witness refutes those statuses.

**TRIZ preliminary action.** Before numerical optimization, derive a ceiling for nonnegative integer purchases with nonnegative cost. On each side where decreasing the purchase could hurt feasibility, bound the other terms at their worst box endpoints. Compute the smallest integral quantity covering that worst demand, then take the maximum across sides and the lower bound. Decreasing a larger purchase to this ceiling preserves feasibility and cannot increase cost. The reduction can discard dominated points.

For a one-sided row M y + r ≥ b with binary y, the active choice only needs max(0, b − min r) units of relief. Several enabling choices can each be given this coefficient. When none is active the row is unchanged. The [presolver](../src/search/presolve/gates.rs) computes positive replacements directly with checked integer arithmetic, avoiding catastrophic cancellation in subtracting a small residual from a huge M. It skips unsupported rows or terms. This is a targeted reduction, not general protection against ill-conditioned matrices.

[Original-input results](transfer95/raw.csv) show three verified plans and a bound of 110,444.34 on each run. Costs ranged from 2.73 million to 4.50 million against a reference near 1.05 million. The correctness defect is fixed on this case. The optimality gap is still large.

## Transfer and limitations

[Eight further MIPLIB names](transfer95/panel.csv) were frozen before solving. Six have a detected family overlap. The bley_xs2 issue was discovered during evaluation and repaired before the full rerun. It is now development data. For comparison, [an independent model-specific derivation](transfer95/large.py) established that 168 suffices for all the oversized coefficients. All four solvers received the same bounded version on that row of the comparison. All its returned plans also passed original-file replay. The other seven models were unchanged.

| Nominal two seconds, seed zero | Kortral | Parent | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Feasible plans | 4 | 4 | 4 | 4 |
| Numerical optima under common test | 1 | 1 | 0 | 0 |
| Finite bounds | 8 | 8 | 5 | 5 |
| Bounds within 10% of reference | 3 | 3 | 2 | 2 |
| Over 2.2 seconds | 0 | 0 | 1 | 1 |

[Scores](transfer95/results.txt). Kortral matched the parent on all seven unchanged inputs by the paired scoring tolerance. Both closed lectsched-4-obj and reached 39 / 37 on comp08-2idx. Neither returned a plan on four cases. The bounded bley_xs2 objective worsened by 0.18% in the first pair while the bound improved. In [three repeats](transfer95/repeat.csv) the new build had a slightly better median cost but lost two of three pairs. Timing sensitivity is substantial. No reliable general primal gain follows. Kortral exceeded the strict two-second timer on five cases, by up to 11.5 ms.

The four archived studies contain **94 verified plans in 116 calls**, including six historical false statuses in the raw-file study. [Exact offline LP pricing](transfer95/bounds.csv) independently supported two of the eight fresh Kortral lower bounds. The other six remain unproved by this method. All were screened against known plans and references. The next concrete priority is closing the gap on the four missing plans and improving the weak bounds with reusable propagation and warm reoptimization.

**Build checks.** The release suite passed 403 tests with three ignored. Rust formatting, Clippy with warnings denied, Python lint and archive replay passed. The debug phase10 pooling test reached its ten-second limit with Feasible in both the updated build and an isolated build of the pre-experiment source. It passed in release. The test and time limit were unchanged.
