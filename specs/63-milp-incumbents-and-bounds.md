# Joint assignment moves and stronger MILP bounds

[Reproduce the experiments](closure/README.md) · [Seed 0](closure/edge630.csv) · [Seed 1](closure/edge631.csv) · [Independent checks](closure/bounds.json) · [Previous assessment](62-milp-dual-pricing.md)

## Two-second comparison

On the three requested models, EdgeSolver returned a better feasible objective than HiGHS in **six of six** paired runs. It improved all ten lower bounds that lost to SCIP in the previous general panel. These are measurements on development instances. The paired runs share data and a machine, so the counts give no estimate of performance on unseen models.

All objectives here are minimized. A pair of values gives seeds 0 and 1. One value means the results agreed at the displayed precision.

| Model | Previous main 45afd86 | Revised | HiGHS 1.16.1 | MIPLIB reference |
|---|---:|---:|---:|---:|
| gmu-35-40 | −2,404,073.38 | **−2,405,678.01** | −2,405,211.69 / −2,404,563.91 | −2,406,733.37 |
| pg5_34 | −14,301.83 | **−14,339.35** | −14,324.81 / −14,326.84 | −14,339.35 |
| neos-3083819-nubu | 6,327,243 / 6,329,067 | **6,309,107** | 6,309,282 / 6,311,300 | 6,307,996 |

Only pg5_34 matched the [reference objective](assessment/reference.csv) to its published precision. All three statuses were feasible. The remaining differences to the reference were 1,055.36 on gmu and 1,111 on nubu. The two-second nubu result was 175 better than HiGHS on the closer seed. A longer independent HiGHS search reached a lower bound of 6,307,996 within floating-point tolerance.

### The ten previous losses

The table compares against the original SCIP measurements in [seed 0](residual/isolated0.csv) and [seed 1](residual/isolated1.csv). These rows include only the losing seeds under the existing tolerance. Higher lower bounds are better. The last column gives separate checks on the same MPS hashes, with more time allowed. Every revised bound also beat the corresponding fresh SCIP run.

| Model | Seeds | Earlier EdgeSolver | Archived SCIP | Revised EdgeSolver | Independent lower bound |
|---|---|---:|---:|---:|---:|
| binkar10_1 | 0, 1 | 6,704.01 | 6,711.93 / 6,719.25 | 6,720.55 | 6,720.56 |
| cod105 | 0, 1 | −18 | −15.21 / −14.93 | −12 | −12 |
| eil33-2 | 0, 1 | 815.93 / 814.97 | 819.83 | 822.04 | 822.18 |
| gen-ip002 | 0, 1 | −4,830.47 / −4,830.80 | −4,828.88 / −4,828.26 | −4,827.05 / −4,827.43 | −4,810.69 |
| glass4 | 1 | 800,004,050 | 800,005,005 | 1,064,805,391 | 1,100,000,000 |
| neos-3083819-nubu | 1 | 6,303,428 | 6,303,718.16 | 6,306,580 | 6,307,996 |

### Coverage and regressions

The original 28 general models, two seeds and relative or absolute tolerance of 1e−6 are unchanged. Each cell lists wins, ties and losses for EdgeSolver. Only finite paired scores count. The three previously separated controls are included in the raw data. Adding them gives two bound losses to each peer on tr12-30.

| Peer | Primal objective | Lower bound | Incumbents returned by peer |
|---|---:|---:|---:|
| Previous main | 10 / 42 / 2 | 22 / 34 / 0 | 54 of 56 |
| HiGHS | 26 / 8 / 13 | 44 / 12 / 0 | 47 of 56 |
| SCIP 10.0.2 | 31 / 8 / 11 | 44 / 12 / 0 | 50 of 56 |

EdgeSolver returned 54 incumbents. Across 47 observations with all four primal and dual values, the median primal–dual gap changed from 2.015% to 1.437%. HiGHS recorded 4.312% and SCIP 19.900%. The nominal limit is cooperative. The slowest general calls took 2.66 seconds for the revised CLI, 2.09 for the old CLI, 3.42 for HiGHS and 2.02 for SCIP. CLI time includes process startup and input. The peers report optimizer wall time.

Two timed primals regressed against the previous build, both on seed 0. On binkar10_1 the objective changed from 6,770.64 to 6,841.88 and on mad from 0.7494 to 0.8572. On binkar the extra separation increased LP work. On mad the revised run processed 403 nodes against 851. Equal node counts do not imply equal cost. The [matched replay](closure/matched.csv) removes the wall deadline to distinguish work per node from search decisions.

The [single-worker repeats](closure/serial0.csv) and [second seed](closure/serial1.csv) reproduced all six target wins. Both timed regressions moved to seed 1. At equal node limits both models tied on primal objective for both seeds. Across 19 equal-node pairs, the revised build improved 8 incumbents and 10 bounds with no losses. The capped nubu trials reached 6,322,967, well behind the timed runs. The previous binary timed out after 90 seconds on the two-node cod105 replay, so the equal-node counts omit cod105. The timed solutions and distance proof establish the optimum separately.

On gen-ip002 the first independent HiGHS check reached −4,824.90, enough to corroborate the two-second bounds. The equal-node runs reached −4,816.34 and −4,816.37. A separate 60-second SCIP run reached −4,810.69. These are numerical checks against stronger bounds from independent trees.

## Derivation and design choices

### Buying primal progress with scarce resources

* **Linked totals.** One assignment may exclude two mutually compatible alternatives. Compute the incidence lists of occupied packing rows and consider replacing their common blocker with one or both alternatives. Eliminate continuous totals through their defining equalities. A four-row LP prices the change in the tightest upper constraints. Keep at most 112 proposals and visit combinations of up to four, sorted by objective change so an unprofitable last step terminates the inner scan. Recompute totals and check the full original model before accepting anything. The existing packing repair gets the first two thirds of the reserved time. This avoids relying on one initial assignment.
* **Activation costs.** The cheapest way to satisfy a fractional load for an open gate is to fill negative-cost items, then take the remaining items in increasing cost per unit. Shared prices make a small set of gates nearly indifferent. Enumerate up to 18 of them in Gray code order, updating cost and free capacity in constant time. A penalty of one third of the smallest resource price favors using available capacity. That penalty is a heuristic. Fix the proposed gates and solve the continuous repair LP. Only the existing dual evaluation can certify a bound.
* **Reduced-cost search.** Let L be the safe dual value of the actual multipliers after repeated-weight cuts. Set U = L + 0.0005 |L|. Moving a column away from its minimizing endpoint costs at least its outward-rounded reduced cost per unit. Fix only moves that would exceed U. Every feasible solution excluded from the smaller tree costs at least U, so a valid local lower bound B contributes at most min(B, U) globally. The reduced search has its own basis, a node limit and no recursive launches. Its work counts against the outer budget. The main tree keeps its unrestricted domains.

### Tightening the relaxation

* **Binary knapsacks.** Enumerate maximal patterns of small positive packing rows using downward-rounded sums. A fractional covering LP proposes a nonnegative normal. Round its coefficients to multiples of 1/65,536 and recompute its maximum over all retained patterns using integer arithmetic. Any feasible pattern is contained in a maximal one, so this support value certifies the inequality independently of LP optimality. Root pricing preserves the resulting bound while keeping these rows out of the main tree.
* **Incidence matrices.** On a unit partition, columns hitting at least two rows of a triple form a clique. The resulting cuts are global. A separate bounded search ranks partial exact covers by reduced costs and deduplicates equal coverage masks. On uniform packing instances, propose bit labels from graph distances and verify all nonconflicting pairs directly. For s selected columns of width w and minimum pair distance d, summing distances gives d s(s−1)/2 ≤ w s²/4. Each bit separates at most s²/4 pairs. With w = 11 and d = 6 this proves s ≤ 12. The solver found a feasible set of size 12.
* **Dense integer boxes.** A nonnegative sum of upper rows with strictly positive coefficients bounds every nonnegative variable separately. Round the numerator up and coefficient down before taking the integer floor. Reoptimize with a finite box so the dense simplex can generate Gomory mixed-integer cuts. Any failed sign or finiteness check leaves the original route available.
* **Disjunctions.** With nonnegative variables and costs, an objective ceiling bounds a dominant continuous variable. Branch over a necessary active indicator from each covering group. Propagate its rows with outward-rounded intervals. A contradiction in every branch certifies the ceiling. Exhausting the time or node allowance leaves the preceding bound intact.

### Research context and hardware

[Recent work on rank-one knapsack separation](https://www.sciencedirect.com/science/article/pii/S0167637726000489) motivated testing whether small rows warrant stronger separation. Here direct pattern evaluation makes the validity check cheap. [cuOpt 26.10](https://docs.nvidia.com/cuopt/user-guide/latest/introduction.html) describes GPU primal heuristics, and [parallel probabilistic Ising hardware](https://www.nature.com/articles/s41467-026-71128-1) explores many discrete states concurrently. The transferable question is how much independent candidate evaluation remains after pruning. This implementation uses CPU bit masks, sparse incidence lists, warm LP bases and short sorted scans. No accelerator was benchmarked and no GPU or compiler speedup is claimed. A useful next experiment is to measure batches of independent swap proposals on held-out models, including transfer and validation time.
