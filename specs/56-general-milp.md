# General MILP search against HiGHS and SCIP

December 20, 2026 · [Reproduction and raw data](general/README.md) · [Earlier roadmap](55-measured-roadmap.md)

**The revised engine found more feasible solutions and narrowed the median gap on both seeds. HiGHS still led on solution quality and lower bounds.** On a fixed panel of 21 models with reference objectives and complete results from all four solvers on both seeds, the median gap fell from 12.94% to 11.35%. HiGHS reached 4.94%. Much of the remaining deficit comes from relaxing and bounding the model, even when the primal assignment is competitive.

## What was measured

The baseline is the [published merge](https://github.com/raphaelmansuy/edgesolver/commit/f8220dec83f9a90fabcb5f85a8644f9364aef5f8). We reran 31 MPS instances on an M4 Max at a nominal two seconds with seeds 0 and 1, HiGHS 1.16.1 and SCIP 10.0.2. The general comparison excludes three models with specialized solvers, `markshare_4_0`, `p200x1188c` and `tr12-30`. All 31 remain in the raw data. The development set guided tuning, so the comparisons cannot establish a general ranking.

| Seed | Accepted out of 28, baseline / revised / HiGHS / SCIP | Shared cases | Baseline gap | Revised gap | HiGHS gap | SCIP gap |
|---|---|---:|---:|---:|---:|---:|
| [0](general/full0.csv) | 25 / 26 / 23 / 25 | 23 | 13.158% | **11.882%** | 4.000% | 19.900% |
| [1](general/full1.csv) | 26 / 27 / 24 / 25 | 23 | 11.882% | **10.812%** | 5.882% | 19.900% |

The gap is `100 max(0, U − L) / max(1, |U|)`, with U the replayed incumbent objective and L the solver lower bound. Medians use common finite results within each seed. Missing witnesses contribute to coverage only. CLI elapsed time included startup and serialization. Peer times cover optimization calls. Three instance jobs shared the machine.

| Comparison for revised solver | Seed 0 objective wins / ties / losses | Seed 1 objective | Seed 0 bound | Seed 1 bound |
|---|---:|---:|---:|---:|
| Merged baseline | 8 / 17 / 0 | 5 / 15 / 6 | 5 / 17 / 6 | 6 / 16 / 6 |
| HiGHS | 8 / 2 / 13 | 5 / 3 / 16 | 7 / 7 / 14 | 7 / 7 / 14 |
| SCIP | 14 / 2 / 9 | 10 / 3 / 12 | 7 / 6 / 15 | 6 / 5 / 17 |

Pairs require two finite scores, with relative and absolute tie tolerances of 10⁻⁶. For the fixed 21-model panel, use the [reference](assessment/reference.csv) z and scale each distance by `max(1, |z|)`. The median primal distance (U − z) moved from 1.396% to 1.313%, versus 0.735% for HiGHS. Median dual distance (z − L) barely moved, from 3.434% to 3.432%, versus 2.061% for HiGHS. These separate medians need not add up to the median gap. Reference values are a common comparison point and may be rounded.

On `50v-10`, the objective improved from 3576.68 to 3410.75 on both seeds, while the lower bound weakened slightly. On `ic97_potential`, both revised runs produced a verified assignment where both baseline runs timed out without one. The revised solver missed `ns1208400` twice and `neos-1456979` on seed 0. Four models lost lower-bound quality twice, namely `50v-10`, `gmu-35-40`, `enlight_hard` and `gen-ip002`.

## Why the changes work

**Preserve the certificate behind each deduction.** For minimization at multipliers y, define r = c − Aᵀy. Minimizing rᵀx over the variable box gives a lower bound L(y) after adding the row terms and offset. When rⱼ is positive, moving xⱼ away from its lower bound ℓⱼ by t costs at least rⱼt above that bound. An incumbent U implies t ≤ (U − L(y))/rⱼ for every improving point. A stronger bound from another multiplier cannot be substituted into this calculation. The [LP code](../src/search/lp.rs) now exposes the same-multiplier calculation and outward residual intervals. [Reduced-cost fixing](../src/search/mip.rs) rounds after adding the actual box origin, including fractional origins.

**Account for unresolved work.** An interrupted relaxation may return a point with no fractional coordinates and no optimality certificate. The root, serial search and parallel workers preserve the weakest unresolved lower bound alongside the live heap. A genuinely exhausted search requires both an empty queue and no unresolved nodes. Nonintegral objective pruning uses an absolute 10⁻⁷ tolerance. Final numerical closure on the original model allows a gap ≤ `10⁻⁷ max(1, |U|)` for a witness with violation ≤ 10⁻⁷ and retains the measured bound. This distinction matters on large objectives.

**Separate branch information from queue policy.** A split covers the parent. The smaller of two valid child lower bounds is therefore a valid parent bound. Across splits we can retain the maximum of those minima. For sparse relaxations before the first incumbent we also carry the chosen split’s two directional bounds. Dense reoptimization at 128 rows or fewer is cheap enough that keeping siblings together worked better. Once an incumbent exists, solved-node bounds determine queue order. Workers read an immutable pseudocost table and return just their observations, merged in deterministic order. Probe iterations now count toward reported LP work. Comparisons to earlier iteration counts need that qualification. Shared [basis extension](../src/search/simplex.rs) adds basic slacks when new rows arrive.

**Strengthen the model with arithmetic.** For an integer sum S divisible by g, S + ab ≤ u with binary b has two possible right sides. Round each down separately to a multiple of g. Their difference gives a stronger binary coefficient while preserving every feasible integer assignment. The [presolver](../src/search/presolve.rs) also rounds pure integer rows. After fixing integer variables, a continuous column that shares no row with another continuous column optimizes at a box or row endpoint. For integer data those endpoint denominators divide the least common multiple of the incident coefficients. [Lattice recognition](../src/search/lattice.rs) skips ambiguous input and caps that denominator at one million. The numerical bound is guarded before rounding. Signed one-sided cases cover 11,760 assignments in a unit test.

**Reduce the cost of finding an incumbent.** A change that breaks a row must be repaired by another incident column. [Exchange search](../src/search/mip/exchange.rs) tracks only touched rows, undoes changes from a trail and tries chains of up to four variables. A final coordinate pass intersects improving rays with the original constraints. For binary models with one continuous column, [recourse search](../src/search/mip/recourse.rs) intersects all conditional intervals for that column and evaluates the best endpoint for each insertion, deletion or swap. It reserves at most 1/30 of the remaining time, capped at 60 ms. The primal heuristics check whole assignments before accepting improvements. They supply no proof of optimality.

## Experiments that changed the design

The [initial one-second screen](general/screen.csv) tied the baseline median gap at 14.76% after the correctness fixes. Unrestricted probe inheritance gained one feasible solution but lost on `mas74`. The [repair screen](general/repair.csv) reached 12.53% against 14.73% for the baseline. In the two-second [second seed](general/paired1.csv), unrestricted inheritance worsened the median from 10.66% to 11.78%. Restricting inheritance to the period before an incumbent helped in [both](general/run0.csv) [runs](general/run1.csv), but `mas74` still lost twice. The delivered policy keeps dense siblings together. Intermediate experiments combine some changes and use different wall-clock runs. They provide evidence for the policy choice, with limited ability to attribute a speedup to one isolated edit.

The [sparse IPM](../src/search/ipm.rs) now spends the extra residual pass on block pivots or pivot spreads of at least 10⁶. In [six alternating batches](general/sparse.csv), median times over 30 post-warm-up samples per arm went from 1.360 to 1.318 ms at n = 512 and 14.483 to 14.137 ms at n = 4096. Pivot spread is an inexpensive heuristic for numerical risk. These two sizes do not establish general numerical stability.

The previous [Metal batching](55-measured-roadmap.md) change lost again in three paired trials. Median CLI time across 15 post-warm-up samples per arm rose from 56.906 to 58.672 ms and 64.256 to 65.186 ms. The earlier dispatch path was restored. [Hardware replay](general/metal-verified.csv) checked 24 GPU results and two HiGHS solutions against the analytical optimum and independently reconstructed bounds. These timings include launch costs. CUDA was not measured.

## Independent checks and regressions

Every accepted MPS assignment was reordered by column name and replayed against the original matrix, costs, bounds and integrality in NumPy. Across both full runs the maximum accepted EdgeSolver error was 10⁻⁷. Every reported lower bound was checked for a contradiction against available feasible objectives and 29 published reference values. These comparisons cannot certify all dual bounds or all declarations of infeasibility.

For [120 generated models](general/dense-oracle.csv) with six to nine integer variables plus a continuous variable, the [independent oracle](general/oracle.py) enumerated every integer choice and solved the remaining interval using rational arithmetic. The revised engine returned 120 optimal statuses with primal and dual values agreeing within 10⁻⁶. SCIP also passed all 120. The baseline missed the strict absolute objective test twice on cases 28 and 67. HiGHS missed it on three boundary cases with discrepancies of approximately 10⁻⁶ and primal residuals below 10⁻⁶. Those three results are sensitive to the chosen threshold. The [VIPR proof](general/proof.json) independently established the exact objective of 1,201,500 on `flugpl` in 2,537 derivations.

The [reversed-order repeat](general/recheck.csv) used a single instance job on the six seed-1 losses. `eil33-2`, `mik-250-20-75-4` and `qap10` tied, and `gmu-35-40` improved. Two losses persisted. On `gen-ip054` the baseline reached 6852.73 and the revised solver 6858.88. On `gen-ip002` the baseline reached −4755.48 and the revised solver −4750.42. The [seed-1 ablation](general/isolate1.csv) shows both losses already present in the build with the certificate and frontier changes. Exchange repair recovered some of the latter loss. The [seed-0 repeat](general/isolate0.csv) also shows variability on `gen-ip054`. Dropping correctness safeguards to reproduce a search trajectory would invalidate the comparison.

A [follow-up trial](general/certificate.csv) recomputed reduced costs at the winning multiplier when a fallback bound was stronger. It improved `gen-ip002` to −4751.14 but worsened `gen-ip054` to 6863.35. Both remained behind the baseline. The delivered fix uses the original multiplier consistently.

## What remains

The strongest evidence for prioritizing dual progress is the near-flat median distance to the reference bound. A useful next experiment is to record root relaxation quality, improvement per cut round, time spent refactorizing, frontier progress and time to the first incumbent under matched work budgets. That would separate weak relaxations from slow node processing. The two persistent objective losses warrant controlled comparisons on a fresh set of general integer models. Additional long-budget and held-out results are needed before claiming parity with HiGHS.

## Build verification

The locked release suite passed 259 tests plus all three normally ignored campaigns run separately. The 37 vendor rows passed their quality checks. Core and C ABI formatting and strict Clippy checks passed, as did the Python sparse matrix and infeasible subsystem smoke checks. The rebuilt CLI matched the [benchmarked dense binary](general/binaries.sha256) byte for byte.
