# MILP lower bounds and dense integer recovery

[Reproduction instructions and raw data](dual/README.md) · [Merged baseline](56-general-milp.md) · [Seed 0](dual/report0.csv) · [Seed 1](dual/report1.csv)

Both previously persistent objective regressions recovered on both seeds. Against HiGHS, the mean normalized lower-bound shortfall fell from **3.6385% to 2.7828%**, a 23.5% reduction on 52 comparisons. Three models account for most of the gain. HiGHS still returned a stronger bound on 13 of 28 general instances per seed.

## Paired results

We compared the merged build at `adfe038`, the revised solver, HiGHS 1.16.1 and SCIP 10.0.2 on the same 31 MPS inputs, with a nominal two-second limit and three concurrent jobs. As in the baseline study, the general panel excludes `markshare_4_0`, `p200x1188c` and `tr12-30`. We used this panel during development. Two seeds on one machine give limited evidence about other workloads and time limits.

| Seed | Revised bounds vs merged W/T/L | Revised bounds vs HiGHS W/T/L | Common cases | Merged median gap | Revised | HiGHS | SCIP |
|---|---|---|---:|---:|---:|---:|---:|
| 0 | 7/17/4 | 8/7/13 | 23 | 11.88% | 10.81% | 4.00% | 19.90% |
| 1 | 4/16/8 | 8/7/13 | 24 | 10.12% | 9.18% | 5.04% | 16.68% |

Higher bounds win. We compare finite pairs with absolute and relative tie tolerances of 10⁻⁶. The merged build scored 7/7/14 against HiGHS on each seed. Both EdgeSolver builds returned feasible incumbents on 26 and 27 general cases respectively across seeds. HiGHS returned 23 and 24, SCIP 25 and 25. Gap medians use only cases with finite objectives and bounds from all four builds.

For minimization, U is a feasible objective, L is a lower bound and R is the [benchmark reference objective](assessment/reference.csv). We use the following percentages.

```text
gap                  = 100 max(0, U − L) / max(1, |U|)
shortfall vs HiGHS   = 100 max(0, L_HiGHS − L) / max(1, |R|)
distance to reference = 100 (R − L) / max(1, |R|)
```

Shortfall uses every referenced case with three finite lower bounds. It gives no credit for beating HiGHS. On the fixed 21 cases with references and all four finite pairs on both seeds, median distance to reference fell from 3.43% to 3.09%, against 2.06% for HiGHS and 2.76% for SCIP. The corresponding pooled median gaps were 11.35%, 10.12%, 4.94% and 19.90%.

## Regression checks

Revised objectives scored 2/22/2 and 2/22/3 against the merged build. The losses were `neos-2978193-inde` and `qap10` on seed 0, then `neos-3083819-nubu`, `mas76` and `qap10` on seed 1. All five tied in single-job repeats with reversed build order ([seed 0](dual/repeat0.csv), [seed 1](dual/repeat1.csv)). These repeats leave the primary comparisons unchanged. The cause of the variation remains uncertain.

Beyond the three large gains, lower bounds scored 4/17/4 and 1/16/8. On both dense integer programs the new incumbent search cost between 0.63 and 0.96 objective units of lower-bound progress. Both bounds remained stronger than HiGHS on those programs. A useful next experiment is to stop neighborhood search earlier when additional nodes fail to improve the incumbent and measure how much dual progress the saved time buys.

## Where the improvement came from

| Instance | Quantity | Merged build | Revised build | Independent check |
|---|---|---:|---:|---|
| gen-ip054 | Seed 1 objective | 6858.879 | **6852.679** | Exact rational assignment |
| gen-ip002 | Seed 1 objective | −4750.420 | **−4771.465** | Exact rational assignment |
| k16x240b | Lower bound | 8627.13 | **9885.22** | Full expanded LP 9912.86 |
| pg5_34 | Lower bound | −15985.99 | **−14367.78** | Full expanded LP −14367.04 |
| enlight_hard | Lower bound | 23 | **37** | CP-SAT optimum 37 |

The [previous two persistent losses](general/isolate1.csv) were measured relative to the earlier `f8220de` objectives of 6852.73274337 and −4755.4821461. The new exact witnesses beat both of those values as well as the merged baseline. They establish feasibility and objective value. Optimality on the two general integer programs remains open.

On `k16x240b`, the new cuts recovered roughly 84% of the lower-bound difference to HiGHS on seed 0. The remaining gap is substantial on other networks. In particular, `n5-3` contains multiple capacity choices per link. The current single-gate argument cannot be applied independently to each capacity term.

## What changed and why

### Keep the proof separate from node ordering

When the root cutting-plane loop prices a valid cut, the new lower bound remains valid even if the code then drops the row for limited progress. The [search engine](../src/search/mip.rs) keeps that number for the unresolved frontier and restart return path. It leaves the retained LP basis and pseudocost calculations alone. In the first integrated build, routing the new bound through queue priorities changed node order and repeatedly harmed the incumbent on `gmu-35-40`. The [second build](dual/paired1.csv) separated the two operations.

A single refinement selection step now chooses between network cuts, activation pricing, integer neighborhood search and existing one-variable recourse. Each has a fraction of the remaining wall clock and a hard duration cap. The existing coordinate sweep still evaluates the reconstructed solution on the original model. New tests cover both a stale dual vector after adding rows and a stale primal vector after adding columns. [rPDHG](../src/search/lp.rs) starts cold in either case.

### Exploit the implications of opening a gate

Consider binary y, unit-box items x and two rows requiring minimum load when open and zero load when closed. If all upper-row item coefficients are positive, y = 0 forces every xⱼ to zero. Since y is binary, xⱼ ≤ y is valid even when xⱼ is continuous. The two rows can have different positive weights.

The [pricing routine](../src/search/mip/activation.rs) finds disjoint groups and places nonnegative prices on shared resource consumption. For each open group, choose all negative adjusted-cost items, then fill the residual minimum load in order of increasing adjusted cost per unit. Its marginal item sets a candidate multiplier for the minimum-load row. The negative parts of the resulting item costs set multipliers on the implied links. Resource violations provide a projected subgradient update. This is a way of choosing prices. The only accepted certificate is the outward-rounded Lagrangian bound recomputed on the original LP extended by the proven links. The code handles up to 1,024 iterations and reserves at most 5% of remaining time, capped at 60 ms.

On `pg5_34`, an early all-binary detector missed every group because the items are continuous. Allowing continuous items and requiring binary gates corrected that. [Independent reconstruction](dual/extended.json) added all 2,500 links and solved the resulting LP to −14367.04017. The largest replayed residual was below 2 × 10⁻¹¹. The approximately 0.74 difference from the delivered lower bound measures how much stronger pricing alone could make this particular relaxation.

### Round flow balances across a cut

For a directed balance with net demand d > 0, suppose every crossing flow satisfies 0 ≤ x ≤ Uy, where y is a nonnegative integer. A common U may exceed some individual capacities. Sum one or two balance rows, cancel internal arcs and reverse signs if necessary. The total incoming gate count is at least ceil(d/U).

Write d = qU + r, 0 < r < U. On any subset of the arcs substitute x = Uy − s, with s ≥ 0. Dropping negative residuals yields Uz + w ≥ d, where z is a signed integer sum of gates and w ≥ 0. If z ≤ q, then w ≥ d − Uz. Otherwise z ≥ q + 1. Either case implies

```text
r z + w ≥ (q + 1) r
```

For a given point the tightest term on an incoming arc is min(x, ry). An outgoing arc contributes min(0, (U − r)y − x). The [separator](../src/search/mip/flow_mir.rs) chooses those terms, adds violated rows to a separate LP and extends the warm basis with basic slacks. Inserting these cuts directly into the main pool displaced useful rows on [the first attempt](dual/flow1.csv). Dense reoptimization with its own pool recovered the stronger lower bound. It is limited to finite boxes, at most 500 original rows, 3,000 variables, 20 pricing rounds and 12.5% of remaining time capped at 240 ms.

The [independent Python formulation](dual/check.py) modeled both minima with auxiliary variables for all one- and two-node shores of `k16x240b`. This used 14,672 extra rows and 7,200 auxiliary variables. HiGHS found 9912.85660 with maximum reconstructed residual below 7 × 10⁻¹³. The full family is still weaker than the best HiGHS MILP bound observed on this instance. More separation of this same family alone cannot close the entire gap.

### Reduce the equality system before branching

The [parity solver](../src/search/mip/parity.rs) recognizes integral equality models with binary decisions and zero-cost singleton integer columns having even coefficients. Modulo two the even terms vanish. Gaussian elimination identifies the free binary coordinates. If there are at most 16, the solver enumerates their assignments within the node and time budget. It reconstructs the omitted integer values, checks all original equalities and boxes, and minimizes over the valid assignments. Incomplete enumeration falls back to ordinary search. A direct CP-SAT solve of the original equalities independently verified the optimal value 37 on `enlight_hard`.

### Repair the two incumbent regressions

For small dense integer programs, [neighborhood search](../src/search/mip/neighborhood.rs) builds a finite box around an LP solution. Integers within two units of each relaxation coordinate admit dense warm-start simplex solves. The queue scores estimated integer completion cost by adding a weighted fractional distance to the LP objective. With comparable costs, the branching variable maximizes cost-weighted fractionality. When the maximum cost magnitude exceeds twice the mean, the routine uses the first fractional column so large coefficients cannot monopolize branching. The score penalty is scaled by the objective. The rule, radius and budgets were selected during development on this panel.

Only fully replayed incumbents leave the neighborhood. A local bound cannot prove anything about the rest of the tree. The solver reserves up to 20% of remaining time, capped at 420 ms, with 6,000 or 12,000 local nodes subject to the overall node limit. That allocation can weaken dual progress. In a [sensitivity test](dual/sensitivity.csv), costs on each of the two regression models were changed independently by up to 1% or 5%. All four incumbent comparisons tied and all four lower bounds were slightly weaker than the baseline. The observed objective improvements are specific to the tested models.

## Verification scope

Every paired campaign recomputed objective, integrality, column and row errors on the original MPS. Comparisons use a 10⁻⁶ replay threshold. The checker looks for bound contradictions against attained values and [published references](assessment/reference.csv). It does not certify every search tree. The [exact witness archive](dual/portfolio.json) stores full assignments for the two regression models and the parity model. [Independent replay](dual/witness.py) parses the original decimal coefficients as fractions without using the native MPS reader.

All 264 release tests passed, followed by three normally ignored campaigns, strict Clippy, C ABI and Python smoke checks and 37 vendor quality cases. An earlier run with concurrent builds lost a doctest artifact and a concurrent timed campaign missed its routing threshold. The full rerun passed separately. An out-of-bounds access on a short warm-start vector found during the longer routing run was fixed and tested. The [external VIPR result](dual/proof.json) proves the exact objective 1,201,500 for `flugpl`.

On [120 independently enumerated small MILPs](dual/exact.csv), both EdgeSolver builds matched all exact optima in both objective and bound within 10⁻⁶. The same check flagged HiGHS on cases 38, 52 and 62. Their objective discrepancies were approximately 10⁻⁶ with feasibility residuals below 10⁻⁶. The raw comparisons preserve these tolerance effects.
