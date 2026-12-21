# Integer inventory, lifted assignments and MILP regressions

[Reproduce the experiments](chain/README.md) · [Seed 0](chain/quota0.csv) · [Seed 1](chain/quota1.csv) · [Previous assessment](59-milp-capacity-and-routing.md)

## What changed on Loue

On `neos-3024952-loue`, the lower bound rose from **22,882 to 26,128** and the best plan found by the new code costs **28,268**. The gap within the solver is 7.57%. Against the [MIPLIB reference](assessment/reference.csv) of 26,756, the certificate falls short by 628 and the plan costs 1,512 extra. The comparison with the reference is a diagnostic. The solver does not use reference values, model names or input hashes.

### Round the supply that actually enters

Write x for available quantities, r for inventory retained after a period, p for inventory retained in the preceding period, W for positive item weights, D for demand and L for minimum supply. In the first period p is zero. The [recognizer](../src/search/mip/inventory.rs) requires nonnegative integral quantities, verifies the difference inequalities and matches the same coefficients and surplus column in three rows. Thus consumption q = x − r and new supply N = x − p are nonnegative integers. The rows imply

```text
Wq ≥ D                  (demand)
WN − s = L              (minimum supply plus surplus)
Wq − s ≤ D              (consumption above demand uses surplus)
W(N − q) ≥ L − D        (eliminate s)
```

Replacing x with q + r preserves the objective by adding the cost of x to the coefficient of r. It also removes cancellation between a purchase and its later use. The projected LP keeps shared capacity and nonnegative supply. Omitting the surplus box and individual upper bounds on q + r only relaxes the model.

For an integral inequality Σ aⱼ zⱼ ≥ b with zⱼ nonnegative integers, take an integer h > 1. Use Euclidean division aⱼ = h kⱼ + tⱼ and b = h l + e, with all remainders in [0,h). When e > 0 the following inequality is valid, including for negative coefficients and negative right-hand sides.

```text
φ(aⱼ) = kⱼ e + min(tⱼ,e)
Σ φ(aⱼ) zⱼ ≥ (l+1)e
```

If Σ kⱼ zⱼ ≥ l+1, nonnegative remainders suffice. Otherwise let m = l+1 − Σ kⱼ zⱼ. The remainders sum to at least (m−1)h+e. Expand each integral zⱼ into copies. If at least m copies reach e, their truncated sum already reaches me. Otherwise truncation loses at most (m−1)(h−e), leaving at least me.

Apply this to demand and to **new supply minus consumption before cancelling the two x terms**. Loue has pack sizes 10 and 20, and individual items of weight one. With h = 10 and a nonzero remainder, φ(1) = 1 and φ(−1) = 0. In the net inequality a unit item must therefore contribute x − p. Rounding stock directly would allow old inventory to pay for another period. Complete packs contribute e times their pack size in tens times the change in retained quantity. The resulting LP has a safe dual lower bound of 26,127.329365 to six decimals. Objective integrality permits rounding up to 26,128.

### Construct and verify an integer plan

The construction rounds the projected inventory of individual items. For each chain and period it computes the minimum bulk inventory that covers the net requirement, then enough consumption to satisfy demand and carry-over. Matching the latest arrivals to consumption first creates many short assignments. Filling short intervals first lets successive periods reuse low-cost capacity. Shifting a block of unit inventory by the same amount changes just two endpoint differences. The search tries shifts to the adjacent pack thresholds. Every improvement must pass the original variable and row checks.

The [independent verifier](chain/verify.py) separately reconstructs 119 inequalities directly in the original MPS coordinates. HiGHS solves that LP. Quantize its row prices to multiples of 10⁻⁹ and choose the appropriate lower or upper row bound by sign. For each remaining reduced cost take the minimizing variable endpoint. Summing those terms with Python integers gives **26,127,329,353,396 / 1,000,000,000**, enough to establish the same rounded lower bound. Replay uses the [saved multipliers and plans](chain/witness.json). It also checks the objective and all 3,705 original rows on both seeds.

## Comparison with HiGHS and SCIP

The baseline is `c5391dc` as merged in [229c8af](https://github.com/raphaelmansuy/edgesolver/commit/229c8af2aac15fa58f99aa0961ea73b72ecf5965). The full panel used the same 31 MPS files, two seeds, a nominal two seconds per solver, three concurrent instance jobs and rotating solver order. The earlier protocol excludes three structured cases from general scores. This is a reused development panel on one Apple M4 Max. Results depend on the seed, CPU contention and the time of the last completed LP. Maximum measured times were 2.10 s for the baseline, 2.31 s for this build, 2.61 s for HiGHS and 2.02 s for SCIP. The limits are cooperative.

| General panel of 28 instances | Seed 0 | Seed 1 |
|---|---:|---:|
| Lower bounds vs baseline, wins / ties / losses | 9 / 17 / 2 | 12 / 14 / 2 |
| Lower bounds vs HiGHS | 12 / 7 / 9 | 11 / 7 / 10 |
| Lower bounds vs SCIP | 11 / 7 / 10 | 11 / 6 / 11 |
| Objectives vs baseline | 10 / 16 / 0 | 9 / 17 / 1 |
| Objectives vs HiGHS | 8 / 3 / 12 | 9 / 3 / 12 |
| Objectives vs SCIP | 15 / 3 / 7 | 13 / 3 / 9 |
| Feasible results, baseline / revised / HiGHS / SCIP | 26 / 26 / 23 / 25 | 27 / 27 / 24 / 25 |

Only comparable finite pairs count. A higher lower bound or lower feasible cost wins. The [score script](chain/score.py) uses the same relative and absolute 10⁻⁶ tie tolerances as the earlier studies.

For each available reference z, define the positive bound shortfall as 100 max(0, LB_HiGHS − LB_EdgeSolver) / max(1, |z|). Stronger bounds never offset weaker ones. On 52 comparable runs the average fell from **0.626% to 0.345%**, a 45.0% reduction. The largest remaining deficits are on `neos-1456979`, `mik-250-20-75-4` and `50v-10`. On the fixed set of 21 models with references and complete results from all four solvers on both seeds, the pooled median gap fell from **6.67% to 4.40%**. HiGHS reached **4.94%** and SCIP **19.90%**. This subset omits Loue, where neither peer returned a feasible plan. HiGHS still produced better objectives in 24 of the 47 paired comparisons.

### Individual instances

| Model and measure | Baseline, seeds 0 / 1 | Revised | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Loue lower bound | 22,882 / 22,882 | 26,128 / 26,128 | 24,295 / 24,265 | 24,419 / 24,406 |
| Loue objective | 33,989 / 42,081 | 28,268 / 28,268 | none | none |
| qap10 objective | 430 / 492 | 340 / 340 | 482 / 394 | 454 / 448 |
| 50v-10 objective | 3,410.75 / 3,410.75 | 3,334.92 / 3,354.17 | 3,682.76 / 3,500.27 | 6,799.66 / 6,185.65 |
| gmu-35-40 objective | −2,400,987 / −2,400,987 | −2,404,073 / −2,404,073 | −2,405,212 / −2,405,254 | −2,402,293 / −2,402,291 |
| ic97_potential objective | 4,247 / 4,247 | 4,184 / 4,184 | none / 4,072 | 4,108 / 4,108 |

## Why qap10 can be solved exactly

The [lifted search](../src/search/mip/lifted.rs) finds disjoint exactly-one groups and checks the other assignment rows for conflicts. Each auxiliary binary y appears in marginal equations for two parent choices a and b. Nonnegativity gives y ≤ a and y ≤ b. When both parents are selected, all the other children in a's marginal must be zero because their opposite parents belong to the same exclusive group as b. Thus y = ab. This argument requires the actual incidence checks, including distinct opposite parents.

Branch on one choice per group. For each remaining group charge its cheapest compatible cost including all interactions with the prefix. Dropping conflicts and nonnegative interactions among future groups is a lower bound. The algorithm reports optimality only after completing the search and matching the relaxed minimum with an original feasible assignment. If recognition, reconstruction or enumeration fails, the general solver gets the remaining node allowance. A separate NumPy implementation evaluated all **3,628,800 permutations** and confirmed **340**. It also checked all 4,150 original binary decisions and 1,820 equalities.

## Repairs discovered by benchmarking

* **Sparse factorization.** A coefficient cancelled during elimination could remain in the active column index. Reintroducing it could then apply an elimination twice. The [LU fix](../src/search/sparse_simplex.rs) removes cancelled incidences. A five-by-five counterexample checks the inverse and its transpose against every unit vector. The corrected factorization can pivot longer on highly degenerate problems. Wide equality systems with a cold start now use the first-order LP solver directly.
* **Root cuts.** On sparse balance systems a small improvement can expose a different fractional solution. Retaining extra rounds improved the bound on `binkar10_1` but worsened its plan. The solver saves the prior basis and branching point and carries back the strongest safe bound from those rounds.
* **Network equipment.** The [shared-link repair](../src/search/mip/capacity/paths.rs) prices each integral load using bounded knapsack. It removes part of a link's flow and finds an alternate path using the additional equipment cost. Ignoring possible savings on reversed flows makes path prices nonnegative. Every accepted plan is replayed on the original model.
* **Mixed integer repair.** The [restricted search](../src/search/mip/neighborhood.rs) frees fractional packing groups together with inexpensive additional alternatives. For systems of paired potentials it fixes offsets where the root point and incumbent agree. No restricted lower bound is transferred. A continuous interval that crosses by roundoff during propagation now retains an enclosing interval. Larger contradictions still fail.

## Rechecking apparent regressions

The first integrated [seed 0](chain/chain0.csv) and [seed 1](chain/chain1.csv) panels exposed weaker incumbents after the LU correction. The network and restricted repairs recovered them in timed runs. The [first node-limit test](chain/matched.csv) still found four inferior objectives. The main search could exhaust the node limit before either restricted repair ran. The revised scheduler reserves at most one third of the node limit, capped at 300 nodes, for those repairs. It charges only actual work.

The [final fixed-node test](chain/final-matched.csv) covered the union of objective and bound losses in all three integrated panels, **14 instance and seed pairs**. Both versions used the same number of nodes on every pair. Six objectives improved and eight tied. Two bounds improved and twelve tied. Equal nodes do not guarantee equal time or LP work. For example, on `pg5_34` the two versions used 21,468 and 12,068 LP iterations at 51 nodes and returned the same objective and bound.

Wall-clock results remain more variable. In the final panel `eil33-2` and `mas74` lost a small amount of bound on seed 0. On seed 1 `mik-250-20-75-4` lost bound and `pg5_34` lost both objective and bound. The [reversed seed 0](chain/repeat0.csv) and [reversed seed 1](chain/repeat1.csv) runs used one benchmark job at a time, with separate fixed-node diagnostics overlapping part of seed 0. Three of the four losses disappeared. The reversed runs still had weaker bounds on `mas76` on both seeds and on `mik-250-20-75-4` on seed 1, plus worse objectives on `mas76` seed 0 and `mik-250-20-75-4` seed 1.

The [additional work comparison](chain/endpoints.csv) ran each version at **both** observed node counts for each residual loss. All six pairs tied on objective and bound. For example, both versions returned 40,515.58 on `mas76` at 25,380 nodes and 40,005.05 at 26,596 nodes. The timed comparison finished at different sides of that improvement. This does not rule out throughput regressions. Determining their size needs more timing repetitions on a dedicated machine.

## Independent checks and limits

* The comparison driver checks each reported point against the input read by highspy. It recomputes row, bound, integrality and objective errors. [Result checks](chain/score.py) also compare bounds against feasible points and published reference values. The campaign does not provide a formal proof for every reported bound.
* [120 generated MILPs](chain/exact.csv) have independent exact optima from integer enumeration and one-dimensional continuous recourse. Both native versions matched the objective and bound on all 120. SCIP passed the consistency checks. HiGHS triggered three flags on cases 38, 52 and 62, with differences around 10⁻⁶ at the absolute threshold.
* The [dense witnesses](chain/dense.json) check objectives and constraints with exact decimal arithmetic. The external [VIPR replay](chain/proof.json) certified 1,201,500 on `flugpl`.
* This study prioritizes the general MILP gap. It does not establish across-the-board leadership. The remaining bound deficits and the mixed results on timed objectives call for fresh holdout instances and longer time budgets.
