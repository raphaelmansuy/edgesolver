# 91 · MILP regression repair and transfer

All [seven historical comparisons](transfer91/historical.txt) passed twice. The final solver also had no primal or dual losses against the remeasured parent on these three models across seeds 0, 1 and 2. On eight fresh models, the parent found two more plans. The evidence supports the targeted repairs. General MILP leadership remains unproven.

## What changed

The common question was which mathematical information survives a change in representation. The three changes use the TRIZ principles of separation, segmentation and use of an intermediary.

* **Preserve the LP basis when cuts are still useful.** A constant shift in the objective does not change a single feasible decision. It can change a relative cut acceptance test. For a single continuous cost variable defined by a wide equality in a moderately sized reduced model, allow small positive gains with a usable basis for up to eight rounds. Give the root up to three fifths of the remaining deadline and retain its bounded cut pool. The first trial repeatedly deleted slack rows and rebuilt the basis. That trial passed the historical gate but lost on two new Test3 primal comparisons. Keeping the basis recovered both, at the cost of a slightly weaker best bound than the best trial seed. The model size and budget thresholds are empirical. See [root scheduling](../src/search/mip.rs) and the [incremental patch](transfer91/warm.patch).
* **Project private integer choices onto attainable amounts.** In a fixed-charge group, the shared constraints see only the quantity. Enumerate its exact reachable levels once. If zero is possible, a fee F over quantities up to U is bounded below by Fq/U. Otherwise charge the full fee. Round the relaxation down, branch over disjoint ranges, retain the minimum of live and unresolved lower bounds, and lift every plan back to the original variables. A numerical infeasibility status alone never discards a branch. This reduces blend2 from 353 columns and 274 rows to 89 columns and 10 shared rows. See [batch projection](../src/search/mip/batches.rs).
* **Separate site choice from client assignment.** For a fixed number k of sites, greedy additions and single-site swaps evaluate assignment costs plus a common radius. Additional constraints can invalidate a proposed plan, so it must pass the original model check. Independently, give each client a price and subtract the k largest site discounts. Each site discount is the sum of positive differences between price and assignment cost. This follows by charging each assigned client its price minus a sufficient discount. Discarding the nonnegative radius term is safe but weak. Costs round down on a grid of 1/4096. See [location pricing](../src/search/mip/service/location.rs).

The production paths use coefficients, integrality and incidence. They receive no instance names, reference objectives, external prices or saved decisions. [Exhaustive tests](../src/search/mip/oracles.rs) vary recipes and charges, interrupt the frontier at seven node limits, permute site links and reject a shared gate or missing implication.

## Direct results

The table gives the median primal and lower bound for the two Kortral builds over three seeds. The peers ran once at seed zero. All are minimizations. See [raw calls](transfer91/runs.csv) and [extra runs](transfer91/reverse.csv).

| Model | Parent | Kortral | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Test3 | 2,673,936.48 / 2,671,516.92 | 2,673,853.35 / 2,672,944.62 | 2,673,545.50 / 2,673,517.29 | 2,743,497.21 / 2,673,489.13 |
| blend2 | 7.964075 / 7.462899 | 7.598985 / 7.598985 | 7.598985 / 7.598430 | 7.598985 / 7.598985 |
| neos-4760493-puerua | 36,641.79 / 0 | 2,841.35 / 635.05 | — | — |

Kortral solved blend2 in a median 0.267 seconds wall time across 4,385 nodes per call. HiGHS and SCIP used 1.400 and 1.099 seconds. HiGHS stopped within its configured gap tolerance. HiGHS still led on both Test3 metrics. Kortral's puerua incumbent is 6.60% above the frozen reference, and the online gap remains 77.65%. Neither peer returned a plan or finite lower bound for puerua in this run.

**Time is a material limitation.** Two seconds was a requested solver budget. Median end-to-end times for Kortral were 2.818 seconds on Test3 and 2.604 seconds on puerua. HiGHS and SCIP used 14.61 and 7.66 seconds on puerua. The historical criteria compare returned quality. They do not establish hard two-second performance.

## Fresh transfer

[Selection](transfer91/panel.csv) excluded prior panel names and sampled two models in each of four matrix-size bands before tuning. Three have no detected family overlap. The other five may share families. None was used to set the production parameters. This is a small transfer check. The second candidate was evaluated on the same panel after the initial results were visible.

| Seed zero, eight models | Plans | Optimal within scoring tolerance | Finite bounds | Plans within 2.2 s wall | Mean clipped primal error | Mean clipped dual error |
|---|---:|---:|---:|---:|---:|---:|
| Kortral | 5 | 1 | 8 | 3 | 0.6797 | 0.4381 |
| Parent | 5 | 1 | 8 | 3 | 0.6797 | 0.4366 |
| HiGHS 1.16.1 | 5 | 1 | 6 | 4 | 0.6743 | 0.5014 |
| SCIP 10.0.2 | 5 | 2 | 6 | 3 | 0.7500 | 0.6182 |

Error is the absolute difference from the frozen reference divided by the larger of one and its absolute value. It is capped at one, with missing values scored as one. This can conceal serious losses. See [uncapped comparisons](transfer91/regressions.txt) and [scores](transfer91/results.txt).

* Across 24 fresh pairs Kortral found 15 plans versus 17. It lost two bmoipr2 objectives and both nurse scheduling plans on seeds 1 and 2. Dual comparisons had three wins, one loss on nurse scheduling and 20 ties. Both builds exceeded 2.2 seconds wall time in 12 calls. These are observed differences under time limits. Causation has not been isolated.
* Across 18 development pairs there were 11 primal wins and no losses, plus 14 dual wins and two losses on rentacar and dg012142 at seed zero. The median bound on rentacar tied. The dg012142 median improved.
* Next, measure time to the first checked plan separately from parsing and postsolve. Reproduce scheduling misses under fixed work limits, then test propagation over overlapping assignment rows. The offline proofs below also identify potential improvements from rounding independently priced components and cutting fractional integer bases.

## Independent verification

The final comparison contains 112 rows. All 80 returned plans and the nine additional target plans passed original-space SCIP checks and NumPy reconstruction from the HiGHS import, including objective, integrality, bounds and row activity. All 42 final Kortral lower bounds have independent offline coverage for the imported binary64 data. External solver bounds were screened for contradictions. Offline proof time is excluded from solver performance.

* [Exact blend2 proof](transfer91/proof.txt) uses a separate tree discovered by HiGHS. Exact arithmetic prices 2,217 leaves and checks equality to all three lifted primal costs.
* [Test3 proof](transfer91/rounding.txt) reconstructs 263 mixed-integer rounding inequalities and checks eight branches. The weakest exact lower bound is approximately 2,672,992.43. This supports the online lower bound and leaves an optimality gap.
* [Original matrix prices](transfer91/bounds.txt) cover 30 further claims including puerua at 1,908.24 and a binary split tree for f2gap40400. [Component rounding](transfer91/components.txt) proves −13,164 on manna81. [Integer cuts](transfer91/integer.txt) prove 24,994 on neos-820879. These last two proofs and the Test3 tree replace weaker plain LP witnesses.
* 393 release tests passed with three ignored. Formatting and release Clippy passed with warnings denied. [Reproduction and proof details](transfer91/README.md) include both candidate builds.
