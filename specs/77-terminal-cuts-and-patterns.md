# 77 · A network optimum and a stronger timetable bound

[Prior assessment](76-calendar-reductions.md) · [Verification and reproduction](assignment77/README.md) · [EdgeSolver](assignment77/edge.csv) · [Parent](assignment77/base.csv) · [HiGHS](assignment77/highs.csv) · [SCIP](assignment77/scip.csv)

**Decision.** Keep both methods. EdgeSolver proved **754** on beasleyC3 and reduced the ten-second seed-zero interval on uct-subprob from **[242, 361] to [274, 320]**. Both endpoints improved over the parent for all three seeds at both budgets. The timetable reference is 314. Our best assignment cost 317, and the lower bound leaves 40 units to prove even if we attain the reference.

The development panel now has five verified optima at ten seconds. A separate historical panel still shows a primal loss against both peers, several bound losses and one small median bound regression against the parent. Neither panel measures general MILP leadership.

## First principles and the plan we tested

Report 76 proposed capacity cuts and coordinated assignment changes. Inspection revealed two quite different mathematical problems. The network has no scarcity on an open arc. An arc can carry the entire supply. The timetable has binary choices with 1,877 continuous variables recording their consequences. A stronger relaxation has to preserve information about which periods occur together.

| TRIZ principle | Design conflict | Test and acceptance rule |
|---|---|---|
| Taking out | Fractional opening variables make flow cheap. Integer connections remain compulsory. | Replace capacity pricing with connectivity cuts. Require an independently priced lower bound and a feasible original flow with exactly that cost. |
| Inversion | A bound can be easy to prove while a matching tree remains hard to find. | Use equality in the bound to exclude arcs and force one entry per paid cut. Reject partial matches. |
| Changing dimensions | Enumerating 379 bits is expensive. Reducing each course to a count loses adjacencies. | Encode all subsets of at most six periods in a mask. Test a count relaxation, period prices and consistency adjustments under fixed work. |
| Separation in time | Full isolation penalties discourage intermediate moves needed to improve the schedule. | Temporarily soften the isolation cost while ranking incumbents at full price. Compare three paired seeds at eight million proposals. |
| Feedback | Fast results on a familiar panel can hide unreliable timing and weak transfer. | Require both metrics to improve on the two targets over three seeds. Repeat on permutations, enforce an external deadline and retest losses on a separate historical panel. |

### 1. A proof that guides its own reconstruction

The [existing flow recognizer](../src/search/mip/terminal_tree.rs) checks a single source or sink, signed unit incidence, private activation switches, cost and capacity conditions. The [new path](../src/search/mip/terminal_tree/cuts.rs) handles larger terminal sets on simple networks with equal positive opening costs in both directions of each edge. It retains the existing subset dynamic program for small terminal sets.

For any vertex set S containing a demand but excluding the source, summing the balance equations cancels internal flows. At least one incoming arc must be open. Give each such cut a nonnegative price. If every directed arc's total charge is at most its opening fee, the sum of cut prices is a lower bound. The calculation uses integers. One unit of flow and eighty units have the same implication for activation.

Start at a terminal, traverse saturated arcs backwards and raise the price of the resulting set by the smallest remaining fee on its boundary. Stop growing a component when it reaches another active terminal or the root. Each increase saturates an arc. The [independent Python checker](assignment77/bounds.py) used its own visitation order and found **340 cuts totaling 754**. It rechecked every directed arc budget and positive net demand.

Equality forces every selected arc to be fully charged and every positively priced cut to be entered exactly once. A connecting tree can also be oriented away from any required vertex on a symmetric network. If another root proves the same price, an edge with slack in both orientations cannot occur in a matching tree. These extra prices only restrict the search. They are never added to the lower bound.

The reconstruction branches on the narrowest unresolved cut or missing parent, propagates forced entries, rejects cycles and routes actual demand back through the recovered parents. The solver returns an optimum only after the original MILP reports zero violation and exactly the priced cost. If the proof search fails, the residual node budget goes back to the ordinary solver.

A preliminary nearest-terminal tree construction reached 781 at best over the 83 roots. The integrated search closed the original in 338 search nodes. It closed all ten [shuffled inputs](assignment77/edge.csv) in 25–141 nodes, with runtimes of 0.017–0.027 seconds. The first original CLI call took 1.16 seconds. Subsequent calls took 0.017–0.024 seconds. These timings include process startup.

A separate [Rust test](../src/search/mip/oracles.rs) generates 32 weighted graphs in both supply orientations. It enumerates the subsets of four optional vertices and solves a minimum spanning tree on each subset. Every returned certificate must match the cheapest connected subset. The test also exercises asymmetric costs and insufficient node budgets.

### 2. Price complete timetable choices

A count-only prototype reached a lower bound of 259, above the original LP value of 242 but below both peers. Two placements with the same count can have very different isolation costs. The [implemented reduction](../src/search/mip/construction/patterns.rs) discovers periods by following shared packing rows. It checks each implied pairwise exclusion in the input. No solver dispatch uses instance names, references or known solutions.

Each of 77 groups has a small set of period masks. A mask costs the sum of its selected slot fees, or the absence fee for the empty mask. A local table charges isolation when the current period is occupied and the relevant neighbors are empty. Compatible tables can be merged when the extra courses have no available slots in the periods of the fee. The original instance gives 158 tables covering 880 nonempty isolation rows. The remaining 20 rows have no current lecture.

To derive a lower bound, give each table a local copy of every incident group. Add an integer price to each local choice and subtract the same price from the corresponding group. Prices cancel whenever copies agree. Dropping agreement permits independent minimization, so any resulting price vector gives a lower bound. For each table a dynamic program retains the cheapest way of producing each occupied-period mask, allowing only disjoint choices. Forward and backward passes calculate the minimum conditioned on each group choice.

Redistribute each conditional minimum's excess over the table minimum across its groups. For any tuple, the average of the conditional excesses cannot exceed its actual excess. A minimizing tuple pays zero excess. This preserves the table minimum and transfers information about expensive choices. When different tables prefer inconsistent masks, increase the local price of a preferred mask relative to its frequency across copies. Decrease the step with iteration count and allow quiet sweeps for the local prices to settle. Only completed sweeps count.

| [Fixed-work probe](assignment77/probe77.py) | Redistribution alone | With disagreement adjustments |
|---:|---:|---:|
| 100 sweeps | 262.262 | 265.966 |
| 500 | 266.320 | 272.590 |
| 1,000 | 266.829 | 273.092 |
| 2,000 | 267.127 | 273.372 |
| 4,000 | 267.326 | 273.457 |

The adjustments add work to each sweep. This table isolates progress per sweep. The timed panel measures the integrated cost. The [archived integer prices](assignment77/witness.json) yielded **17,921,276 / 65,536** under independent evaluation in reverse group order. All compulsory projected payments are integral for binary slots, so the lower bound rounds up to **274**. The checker recomputes this from the input matrix and individual messages. It does not need the Rust search history.

### 3. Use temperature and penalty weights for different purposes

Temperature controls how often the search accepts uphill moves. The isolation weight controls which moves count as uphill. An intermediate isolated lecture can be necessary before placing its neighbor. The search starts each cycle with 15% of the isolation penalty, restores full weight halfway through, then increases conflict pressure. It restarts from the best feasible state. All comparisons between feasible incumbents use full penalties. The original model checks the reconstruction.

| Eight million proposals | Seed 0 | Seed 1 | Seed 2 |
|---|---:|---:|---:|
| Full isolation weight throughout | 326 | 326 | 326 |
| Gradually restored weight | **323** | **322** | **323** |

All six probe vectors passed independent matrix checks. Repeating the probe produced a byte-identical witness. The acceptance rule is a search heuristic. These asymmetric proposals give no thermal equilibrium guarantee. The CPU processes at most 64 mask states per table stage. A GPU experiment would need enough independent schedules to amortize transfer and synchronization. No GPU or compiler speedup was measured here.

## Timed results and independent verification

Each entry is the median incumbent / median lower bound across the same three seeds. Objectives are minimized. Higher lower bounds are better. An optimum requires both endpoints to match.

| Target and seconds | Parent | EdgeSolver | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| beasleyC3, 2 | 836 / 635 | **754 / 754** | 763 / 739 | 935 / 721.08 |
| beasleyC3, 10 | 836 / 640 | **754 / 754** | 754 / 753 | 935 / 753.24 |
| uct-subprob, 2 | 362 / 238.84 | **322 / 274** | 364 / 269 | 380 / 268.71 |
| uct-subprob, 10 | 361 / 242 | **320 / 274** | 346 / 273 | 353 / 270.15 |

HiGHS and SCIP each proved the network optimum on one ten-second seed. EdgeSolver proved it on all six original calls. The timetable seed-zero relative gap fell from 33.0% to 14.4% at ten seconds. Ten shuffled timetable calls returned costs of 317–325 with median 322.5 and bound 274 throughout.

The first two-second timetable run took **3.16 seconds**. Its overrun remains in the data. A separate [serial test](assignment77/strict.csv) allowed 1.75 seconds internally and imposed a two-second external cutoff including launch and output. All six calls finished in time. The timetable costs were 321, 322 and 323 with bound 274, each in under 1.79 seconds. External deadline enforcement was tested on these two models only.

| Seed-zero comparison, 12 development instances at ten seconds | Better | Tied | Worse | EdgeSolver only |
|---|---:|---:|---:|---:|
| Primal vs parent | 2 | 10 | 0 | 0 |
| Bound vs parent | 3 | 9 | 0 | 0 |
| Primal vs HiGHS | 10 | 0 | 0 | 2 |
| Bound vs HiGHS | 8 | 2 | 1 | 1 |
| Primal vs SCIP | 8 | 1 | 0 | 3 |
| Bound vs SCIP | 8 | 1 | 2 | 1 |

The third bound improvement over the parent occurred on mzzv11. Its algorithm did not change, so treat it as timing-sensitive. The remaining shared bound loss is trento1. SCIP also led on mzzv11. HiGHS lost ground on comp21 relative to the previous run, returning 278 instead of 121. This is another reason to avoid drawing general conclusions from a single timed panel.

**Regression control.** With both binaries fixed, a [second panel](assignment77/control.csv) reused all twelve assessment 69 models at two seconds. Both builds returned twelve incumbents. The candidate had one better primal, eleven ties and one slightly weaker bound on rmatr100-p10. [Four serial pairs](assignment77/repeat.csv) returned 423 every time. The candidate bound won once, tied once and lost twice. Its median was 367.7521 against 367.7698. The small negative median remains unresolved. The new methods did not target that model. Against either peer the candidate lost one primal on nu25-pr12. It also lost four comparable bounds to HiGHS and three to SCIP. Prior use of these instances limits what this control can establish about generalization.

**Evidence quality.** Two workers ran independent cases on a shared Apple M4 Max. Peers were requested to use four threads. EdgeSolver CLI times include input and output. Peer optimization times exclude model loading. The [replay](assignment77/README.md) verified **188 returned assignments from 210 measured calls** using SCIP on the original model and a separate HiGHS-reader/NumPy evaluation. This includes eight serial retests. The six fixed-work probe points are separate. Verification covers the two new lower bounds and the five development-panel optima. Other dual values are compared against feasible objectives for consistency. The Rust release suite passed 340 tests with three ignored. Clippy, Rust formatting and Ruff passed.

## Next experiments, in order

1. **Test transfer before further tuning.** Freeze a fresh sample from disjoint problem families, balance thread allocations and count every missed deadline. Keep model loading and certificate checking in the wall clock. Publish first-feasible time and the integral of the optimality gap. Investigate rmatr100-p10 at fixed iteration counts to distinguish lost work from weaker iterates.
2. **Address weak generic bounds.** On milo-v12-6-r2-40-1, the second panel gave 14,688 against 313,918 for HiGHS. Instrument relaxation progress and cut acceptance before tuning either target further. Test the same changes on trento1 and mzzv11. Keep the cheapest verified bound improvement per unit time and reject invalid or duplicate cuts.
3. **Attack the remaining timetable gap.** The last 2,000 sweeps improved the raw bound by less than 0.09. Identify pairs of groups whose joint choices disagree across several tables even when individual prices agree. Price only these pairs jointly and compare the new bound with 274 at the same wall time. Test coordinated exchanges against 317 over three seeds, with the reference of 314 as the next primal target.
