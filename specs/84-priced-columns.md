# Experiment 84 · When a wide MILP can be solved through its rows

**nw04 is independently proved optimal at 16,862. Keep the new path experimental.** On ten new families the candidate found one extra point at each budget. At ten seconds it lost four dual comparisons to its parent, tied five and won none. One model lacked a bound from either build. There is no evidence here of general MILP leadership.

[Experiment 83](83-service-prices.md) · [Reproduce and inspect data](transfer84/README.md) · [Scores](transfer84/summary.txt) · [Remove the largest contributors](transfer84/effects.txt)

## Diagnosis before design

The previous experiment paid a fixed charge once for each activated supplier. That improved nw04 from 1,371 to 4,304.03, still far from 16,862. The information discarded was decisive. A column covering seven customers simultaneously must be selected as a whole. Every required customer must appear exactly once. A lower bound that allows independent choices for each customer throws away most of this combinatorial structure.

Three different costs govern the solve. The price of touching every coefficient governs how many iterations fit. The geometry of the continuous relaxation governs how far each iteration can move. The gap between fractional and integer optima governs how much combinatorial work remains. Hardware helps the first cost. Better scaling or a change of algorithm helps the second. The third requires integer reasoning.

**Plan and execution.** Freeze ten previously unused family names at 6b9f534. Diagnose the eight models from experiment 83, implement a general pricing procedure and a stricter partition solver, then compare two independent builds on all 82 models. Run HiGHS and SCIP on the 18 most recent ones. Test representation sensitivity and independently disprove the existence of any cheaper nw04 partition. Rerun every observed loss at its own nominal budget. The scope is linear mixed-integer optimization on CPU.

### Why the other solvers win

1. **Algorithm selection.** A basic solution of an LP with m rows has at most m structural variables strictly between bounds. There can still be many variables at upper bounds. On nw04, 87,482 columns and 36 rows, Kortral's previous root selector skipped both simplex methods because of fixed nonzero limits. The original sparse simplex kernel reached 16,310.67 in roughly 235 ms in a diagnostic run. In contrast, 160 first-order iterations returned a safe 1,136.73. On rail507 the same direct simplex experiment returned only 13 near a 450 ms cutoff. Relaxing a single size threshold would have harmed algorithm selection elsewhere. These discovery measurements guided implementation. The controlled [fixed-work comparison](transfer84/sweep.csv) is reported separately.
2. **Continuing from a useful relaxation.** On physiciansched6-2, HiGHS proved 49,324 in the ten-second campaign. SCIP reached 46,624 on the dual side. Kortral stayed at 13,070.5 without a point. The original dimensions are 168,336 rows and 111,827 columns. The short, wide route cannot help here. HiGHS [interleaves propagation, separation and LP reoptimization](https://github.com/ERGO-Code/HiGHS/blob/v1.16.1/highs/mip/HighsSeparation.cpp). [SCIP 10](https://scipopt.org/doc/html/RN10.php) includes generalized resolution directly on linear constraints. Experiment 83's [controlled ablations](transfer83/controls.csv) established the value of separation on lotsize and b1c1s1. The current comparisons do not identify which peer feature caused a specific win.
3. **Getting the right side of the gap.** On fresh hypothyroid-k1 Kortral found the reference cost of −2,851 but could only bound it at −2,907 after ten seconds. Both peers proved the optimum. Better feasibility search has little value once that point exists. On var-smallemery-m6j6, SCIP found −145.34 against Kortral's 1,165.25. Both finding a useful integer pattern and bounding it remain problems. A single scalar ranking hides these different failures.
4. **Budget and information lost in transitions.** Kortral still uses hard size gates and sequential phases. A schedule can spend the budget before a usable incumbent reaches the caller. In this experiment every fresh nominal two-second Kortral call exceeded 2.2 seconds. Native solver time, CLI elapsed time and end-to-end service time answer different questions. Short-budget coverage cannot establish a fair speed ranking.

## First principles and TRIZ

| Tension | Design choice | What can refute it |
|---|---|---|
| Read all columns for a valid bound, yet avoid optimizing all columns at every pivot | Segmentation. Solve a small restricted LP and separate optimization from full pricing | Full repricing gives a weak bound even after the restricted objective stabilizes |
| A restriction can be infeasible before useful columns enter | Intermediary. Add artificial activity only to propose row prices | Artificial activity escapes into a returned solution or a local objective becomes a global bound |
| A small neighborhood finds points quickly but omits essential choices | Separation in time. Use width 32, 128 and 256 for early cutoffs, then restore all choices | A timed-out or node-limited pass labels an unexamined branch optimal |
| Wide rows make sorting expensive, while a coordinate step needs one breakpoint | Extraction. Select just the weighted crossing of the slope | Different checked values at fixed input prices or slower measurements |
| Equivalent formulations induce different search orders | Parameter change. Shuffle row and column order and change units independently of the solver | Different feasibility, proof completion or objective at a common cutoff |

### The LP certificate

For a minimization problem with zero lower bounds, finite upper bounds u and rows l ≤ Ax ≤ h, let r = c − Aᵀy. Any finite row prices with a finite evaluation give a lower bound

    B(y) = c₀ + Σᵢ min(lᵢ yᵢ, hᵢ yᵢ) + Σⱼ min(0, uⱼ rⱼ).

A zero multiplier contributes zero. This follows by minimizing each independent term over its interval. A restricted optimum can exceed the full optimum. Every omitted column with negative reduced cost must still be charged in B. A regression test has local value 10 and a legal omitted option costing 2.

[Column pricing](../src/search/mip/columns.rs) starts with cheap representatives per row and globally. It adds up to 4m adverse omitted columns per round for at most 16 rounds, using the existing sparse simplex. The entire original matrix is priced with outward rounding. Failure of the restricted LP carries no infeasibility claim. The solver keeps the best complete evaluation. Finite boxes, at most 160 rows, at least 4,096 columns, width at least 32 times height and at most two million entries define this experimental route. The limits control cost. They play no part in correctness.

On a wider class of bounded models, [coordinate ascent](../src/search/mip/dual_sweep.rs) maximizes a concave piecewise-linear objective in one price. A reduced cost crossing zero lowers the slope by |aᵢⱼ|(uⱼ−lⱼ). Finding the weighted crossing avoids ordering every event. Floating-point accumulation can select a different near-tie. Full outward-rounded pricing still determines the usable bound. The result stays separate from reduced-cost fixing.

### From a price to an exact proof

A binary column in a partition is a set of occupied rows. A required row consumes one unit, an optional packing row at most one. This conservation rule permits removing every choice that would consume an occupied row again. The compact state fits in a 128-bit mask. A recursive pivot picks the required row with the fewest compatible alternatives. The first cheap cutoff matters because it reduces the subsequent branching factor.

For uniformly scaled rows with a positive upper side, normalizing gives one unit per selected column. A positive lower side makes the row required. Costs are nonnegative. Let q be any integer price vector with q ≤ 0 on optional rows, Q = 2²⁰, and dⱼ = floor(Qcⱼ) − Σᵢ∈ⱼ qᵢ. At a partial assignment selecting S the following is a scaled lower bound

    Σᵢ qᵢ + Σⱼ min(0, dⱼ) + Σⱼ∈S max(0, dⱼ).

The last sum replaces a free binary minimum by the cost of fixing that bit to one. Ignoring the cost of other forbidden choices only weakens the bound. Every completion must cover the pivot row exactly once, so visiting all compatible alternatives or proving each too costly covers all possibilities. When no required row remains, omitted optional choices cannot improve a nonnegative objective. Only a complete pass with integer costs, exact fixed-point accounting and a checked original-space assignment can close the new proof path. A fractional-cost instance can still receive an incumbent. Deadline, node and arithmetic guards are tested.

This is the useful physics analogy. The row prices act as chemical potentials for scarce capacity. A negative reduced cost indicates a favorable exchange at those potentials. It does not imply that the exchange is physically compatible with already occupied sites. The masks enforce compatibility and the integer inequality carries the proof.

The [independent checker](transfer84/prove.py) reads the original MPS through HiGHS, verifies the witness, removes redundant upper bounds for price discovery, recomputes integer prices at scale 1,000,000 and decreases violated prices until every column has nonnegative residual. It then uses memoization with a different row order. Each exact partition costs the sum of all row prices plus its selected residuals. [24,859 states excluded every cover costing at most 16,861](transfer84/proof.txt). The result does not depend on trusting HiGHS optimality or Kortral's pruning arithmetic. It proves this mathematical instance. No claim of a new catalog record is intended.

## What transferred

[Primary CSV](transfer84/edge.csv) · [Peer CSV](transfer84/peers.csv) · [Ten-second repeats](transfer84/long.txt) · [Two-second repeats](transfer84/retests.txt)

| Model, nominal 10 seconds | Parent primal / dual | Candidate primal / dual | HiGHS primal / dual | SCIP primal / dual |
|---|---:|---:|---:|---:|
| nw04 | — / 10,194 | **16,862 / 16,862** | 20,228 / 16,314 | 18,216 / 16,316 |
| proteindesign121hz512p9 | — / 143 | — / 1,356 | — / 1,433 | — / 0 |
| rail507 | 226 / 168.92 | 228 / 169.83 | 177 / 173 | 178 / 172.24 |
| eilA101-2, new | — / 735.86 | 1,857.27 / 735.86 | — / — | 2,449.11 / −36,611,038 |

A dash denotes a missing point or finite bound. The reference for eilA101-2 is 880.92. The new point is useful evidence of transfer, but its cost exceeds twice that reference. The results on rail507 and fast0507 share strong structural overlap documented in experiment 83.

| Cohort | Parent → candidate feasible | Parent → candidate optimal | Mean primal error | Mean dual error |
|---|---:|---:|---:|---:|
| 82 models, 2 s | 60 → 61 | 15 → 16 | .4839 → .4892 | .3763 → .3544 |
| 8 development models, 10 s | 3 → 4 | 0 → 1 | .8736 → .7527 | .6022 → .5307 |
| 10 new names, 10 s | 3 → 4 | 0 → 0 | .8326 → .8649 | .3964 → .4543 |
| Combined 18, 10 s | 6 → 8 | 0 → 1 | .8508 → .8150 | .4879 → .4883 |

Error is distance to the published reference divided by max(1, absolute reference), clipped to one. Missing entries score one. This is distinct from a certified optimality gap. On the combined 18, all three solvers returned eight points. HiGHS proved two optima and SCIP one. Kortral lost eight of twelve comparable dual comparisons to HiGHS and six of thirteen to SCIP. Kortral returned more finite bounds, explaining how its mean error can look favorable even when it loses many matched comparisons.

**Sensitivity matters.** Removing nw04 changes the ten-second mean primal comparison to .8420 → .8630 and dual to .4933 → .5170. Removing nw04 and protein design from the two-second comparison shrinks the dual improvement to .3651 → .3623. The two-second aggregate gain depends heavily on two models. The new families underperform the parent on both mean errors at ten seconds.

[Paired repeats](transfer84/effects.txt) covered all 11 two-second and seven ten-second models showing a primary loss. At two seconds, rococoB10-011000 and roi2alpha3n4 retained worse median bounds. The latter also lost one feasible point across two repeats. At ten seconds the sharp primary loss on irish-electricity did not repeat. Both builds returned 13,400.69 twice. No ten-second median deterioration survived those pairs. Two repetitions, concurrent workloads and phase changes under time limits prevent stronger causal claims.

### Generalization checks

* [Generated models](transfer84/generated.txt) used an independent exact dynamic program. Both builds proved all 24 cases across 12 seeds and two equivalent layouts. Median CLI time fell from 288 to 14.5 ms. These are small-row random models with singleton fallbacks and many duplicate column patterns. The speed ratio has no justified extrapolation to the whole benchmark.
* [Strict two-second checks](transfer84/layout.csv) included parsing and output. All six nw04 layouts found 16,862. Five returned an optimality proof and one returned feasible. Five of six eilA101-2 processes missed the cutoff. One returned a point costing 2,974.27. Order and end-to-end deadline sensitivity remain important.
* [Fixed-work test](transfer84/sweep.csv) used identical prices after 160 first-order iterations. Weighted selection and sorting returned the same bound on five models. Median coordinate-pass speedups ranged from 1.06× to 5.23×. On the protein-design model the pass took 13.6 ms versus 71.1 ms and raised the isolated bound from 139.51 to 1,355.22. The routing change makes that pass available. Faster selection alone does not strengthen its mathematics.
* **Verification.** Across 356 retained MIPLIB calls, 216 assignments passed original-space SCIP and independent matrix checks. Another 48 generated assignments matched exact dynamic programming. Other reported bounds received reference consistency checks. The Rust release suite passed 369 tests, with three ignored. [New tests](../src/search/mip/columns/tests.rs) include 128 small systems exhaustively checked under adverse prices. Clippy passed with warnings denied.

## Research implications and next decision

1. **Control actual delivery.** Save the last checked point before launching another LP and reserve output time by bytes and measured throughput. Require every new layout to return within a fixed process limit. Compare time to first verified point and primal integral following the [2026 MIPfeas methodology](https://gams.com/blog/2026/03/expanding-the-focus-introducing-the-mipfeas-benchmark/). The [2026 HiGHS presolve heuristic study](https://arxiv.org/abs/2609.22938) reports that some plausible heuristics supplied no accepted incumbents in its full-limit runs. That favors budgeting by marginal accepted candidates. Its experimental patch is separate from the installed peer.
2. **Improve pricing without sacrificing the proof boundary.** Measure price oscillation, new columns that enter the basis, and full-bound improvement per scan. Compare deterministic damping against raw prices, then test [predictive dual smoothing](https://arxiv.org/abs/2609.34740) only on generator-disjoint splits. The preprint studied cutting stock and generalized assignment. Its results do not establish transfer to this explicit matrix solver.
3. **Address tall and mixed systems.** First separate the continuous optimization gap from the integrality gap using original LP controls. Where the LP dominates, test reusable sparse execution plans, restart and penalty adaptation as in [recent HPR research](https://arxiv.org/abs/2611.01872). Where certificate recovery dominates, compare [homogeneous self-dual embedding](https://arxiv.org/abs/2610.17695). CPU cache traffic, synchronization and transfer costs should enter the budget. No GPU performance was measured here.
4. **Gate general deployment on transfer.** The existing prefix screen has exhausted its eligible catalog through 1.5 million nonzeros. Build a future holdout by generator, normalized support overlap and shape. Test for improvement after excluding the largest contributor. Require no degradation on primal coverage or hard deadline completion. This iteration fails that broad promotion standard.
