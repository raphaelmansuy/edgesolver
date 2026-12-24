# Experiment 83 · Where stronger MILP bounds transfer

**Decision. Keep the new lower bound on the experimental branch. Hold a general release.** Five of 72 models acquired independently checked bounds stronger than the parent at two seconds. One was a new family. At ten seconds on the eight larger models, HiGHS beat Kortral on six comparable dual bounds, tied one and lost one. The experiment demonstrates a useful mathematical improvement and shows where its assumptions run out.

[Previous report](82-reversible-repair.md) · [Reproduction and raw data](transfer83/README.md) · [Paired results](transfer83/summary.txt) · [Isolated effects](transfer83/effects.txt)

## Start from the loss

Experiment 82 recovered more incumbents and lost five of seven dual comparisons on fresh families. For minimization a returned feasible cost U and a valid lower bound L bracket the optimum. A large gap can come from expensive feasible solutions, a weak relaxation, incomplete optimization of that relaxation, or all three. The remedy depends on which term dominates. A faster LP algorithm cannot recover an opening cost that the LP is free to fractionalize.

The plan was to freeze another panel, separate those mechanisms on the previous eight families, implement one shared mathematical relaxation, and measure its value with identical parent search results and in timed solves. After observing the first implementation, test representation changes, repair the failures and retest under process deadlines. The last two tests are exploratory. The fresh panel is now development data.

### Why the peers win

[Root controls](transfer83/controls.csv) used the original LP with HiGHS, then a one-node limit and two seconds per MIP configuration. The [parent traces](transfer83/traces) are separate two-second runs. Numbers below are lower bounds rounded for display.

| Instance | Original LP | First Kortral root | HiGHS default / presolve off | SCIP default / separation off | SCIP cuts applied |
|---|---:|---:|---:|---:|---:|
| b1c1s1 | 2,867 | 2,887 | 17,538 / 16,207 | 15,619 / 4,237 | 1,346 |
| lotsize | 348,385 | 348,385 | 1,192,179 / 1,101,407 | 1,139,455 / 352,485 | 2,963 |
| rococoB10-011000 | 8,350 | 3,483 | 11,631 / 12,154 | 12,864 / 8,439 | 425 |
| fast0507 | 172.15 | 80 | 22 / 13 | 16 / 16 | 0 |

* **Relaxation strength.** On lotsize, production can pay for a tiny fraction of a setup and the stock balance includes both inventory and backlogs. Kortral reached the continuous objective and seven cut rounds lifted it to 479,272. The existing [chain separator](../src/search/cuts.rs) restricts the number and kinds of incoming and outgoing inventory terms. Reversing stock across time can evade that pattern. Disabling SCIP separation erased almost the entire lift over the LP. On b1c1s1, continuous intermediate switches lead to shared binary decisions. The parent trace records no cut round. The primary parent processed hundreds of nodes on both models. HiGHS returned much stronger bounds before completing a node. More nodes per second alone would be a poor target.
* **Relaxation convergence.** On rococo, the first Kortral bound was only 42% of the independently optimized LP objective. Even recovering that LP value would leave a second gap to SCIP. On fast0507 the peer solvers also struggled to get through initial work. The first Kortral bound already exceeded both short peer bounds. Size and aspect ratio change the answer to which solver leads.
* **Presolve and coupling.** Disabling HiGHS presolve helped on rococo and produced a finite bound on app1-2 where default did not. It hurt on both fixed-charge examples. HiGHS [propagates and resolves during separation](https://github.com/ERGO-Code/HiGHS/blob/v1.16.1/highs/mip/HighsSeparation.cpp) and [accounts for heuristic LP work against total LP iterations](https://github.com/ERGO-Code/HiGHS/blob/v1.16.1/highs/mip/HighsMipSolverData.cpp#L640-L700). Kortral normally gives the first relaxation and separation a shared quarter of remaining time in [solve_tree](../src/search/mip.rs). A costly first solve can leave little opportunity to strengthen it. SCIP 10 also supports [linear-constraint conflict analysis and network-based implied integrality detection](https://scipopt.org/doc/html/RN10.php). The latter plugin is disabled by default. Feature availability does not establish causality. The switches above change entire trajectories including LP work, propagation and heuristic opportunities. They cannot assign credit to a particular cut or implementation.
* **Finding a point and proving its quality are distinct.** On b1c1s1 the primary candidate cost 42,099 beat HiGHS at 74,111 and SCIP at 69,334 while both peers had better bounds. On lotsize only SCIP found a feasible point in the primary comparison. On larger physiciansched6-2 HiGHS reached 49,324 and proved optimality at ten seconds. Kortral had no point and a bound of 13,070.5. The current mechanism leaves that problem untouched.

## TRIZ design choices

| Contradiction | Principle and action | Falsification test |
|---|---|---|
| A model-specific dynamic program can be strong but misses alternative formulations | Segmentation and an intermediary. Reduce multiple representations to demands, paths and one-time costs | Require gains in both pure binary cover and mixed flow models |
| Aggregate demand to expose setup costs, yet never spend a shared setup twice | Inversion. Start at each demand and price all reachable sources backward | Check every supplier's total charge independently, including shared and free sources |
| A better proof should leave search time available | Prior action and separation in time. Use a small, interruptible pass with a final independent arithmetic check | Compare a fixed-parent counterfactual with actual deadlines and count timeouts |
| Recognition should survive changes of units and storage order | Parameter change. Normalize row magnitudes and test equivalent representations | Rescale rows, rename variables, reverse columns and reverse rows separately |

### Derivation and safety boundary

A flow balance has the same conservation law as mass transport. In a nonnegative network, a feasible flow decomposes into paths carrying supply to demand, surplus and circulations. With nonnegative costs, discarding surplus and cycles gives a lower estimate of transport cost. We can discard capacity restrictions, too. An input does not need to be a time series or even acyclic.

The [implementation](../src/search/mip/service.rs) keeps lower sides with nonnegative demand, equal coefficient magnitudes and no binary flow variables. Each flow enters at most one retained balance positively. We can drop negative occurrences since doing so increases the left side. Keeping at most one creates a directed graph. Cutting an upstream requirement creates a source. A positive flow can imply a binary opening along a chain of two-term inequalities. The most expensive proved switch is one valid choice. Unproved activation becomes a free source. These choices weaken the result safely. Repeated positive occurrences cannot be copied because that would invent independent demand for the same flow.

For each demand i, compute the cheapest path from any source associated with switch j. Multiply by the rounded-down demand to obtain service cost dᵢⱼ. Splitting a demand between open sources cannot beat the cheapest open path per unit. For a binary covering row with a positive lower side, at least one positive term must be on. This is the same service problem with zero distances. A row that requires several openings loses information in this relaxation.

Let Fⱼ be the one-time opening cost. Raise nonnegative prices pᵢ subject to

    sum_i max(0, p_i − d_ij) ≤ F_j   for each supplier j.

Assign each demand to its cheapest open supplier. Its price is at most service cost plus its excess over that cost. Sum by supplier. The excess fits in its opening cost even if every reachable demand uses it. Thus **sum of prices is a lower bound**. Flow and binary costs are disjoint. A free supplier has zero allowance. This adapts [Erlenkotter's facility-location dual ascent](https://ideas.repec.org/a/inm/oropre/v26y1978i6p992-1009.html). The contribution here is the automatic projection and its checked use across formulations.

Costs round down to multiples of 1/4096. Whole demand rounds down after checking division with a fused product residual. For example, floating division of 0.5 by the stored value of 0.1 gives 5, but five copies of that exact binary coefficient exceed 0.5. The safe demand is 4. The pass uses checked integer sums, caps work, and rechecks all charges before returning an exactly representable value. The result is combined by maximum with other original-space bounds. It never supplies reduced costs, an incumbent or a branch decision. That isolation also limits its upside. It cannot by itself accelerate the tree. Negative objectives, nonzero offsets, negative lower bounds, large mixed matrices and other unsupported cases fall through.

## Measurements and attempts to disprove transfer

The [frozen sample](transfer83/panel.csv) used history through ab4a1a1. All eight new names came from 350,001–750,000 nonzeros after smaller strata ran out of unused prefixes. Size and family effects are confounded. [Checking actual columns](transfer83/overlap.txt) found all 63,009 fast0507 columns with identical cost and covering support inside rail507. Excluding it reduces one known leakage risk. Other related models may remain.

| Model | Parent | New certificate | Returned Kortral | HiGHS | SCIP |
|---|---:|---:|---:|---:|---:|
| b1c1s1 | 5,487 | 13,867.66 | 13,867.66 | 17,914 | 16,034 |
| lotsize | 483,288 | 824,460 | 824,460 | 1,230,125 | 1,162,420 |
| fast0507 | 92 | 144.42 | 145 | 22 | 16 |
| exp-1-500-5-5 | 62,563 | 65,053 | 65,053 | 65,596 | 65,735 |
| nw04 | 1,371 | 4,304.03 | 4,304.03 | — | — |

These are the five improvements over frozen parent bounds from [ten applicable certificates](transfer83/certified.txt), seed zero, nominal two seconds. Dashes mean no finite reported bound. Integer objective rounding explains the final fast0507 value. The isolated pass took about 25 ms **in total across 72 already parsed models** in one measurement, including rejected cases. No runtime speedup is inferred.

Clipped error is min(1, absolute distance from the catalog reference divided by max(1, absolute reference)). Missing values score 1. The reference can be a best known feasible value. This measures distance to that reference, not a proven optimality gap.

| Cohort | Parent mean dual error | Parent plus only certificate | Timed candidate | Timed median, parent → candidate |
|---|---:|---:|---:|---:|
| All 72 | .3827 | .3676 | .3698 | .2613 → .2383 |
| Previous 8 | .6929 | .5837 | .5972 | .7250 → .6015 |
| New 8 | .7900 | .7682 | .7717 | .9108 → .8238 |
| New 7 excluding rail507 | .8558 | .8310 | .8350 | .9187 → .9029 |

The middle column replaces each parent bound with its maximum against the raw certificate at unchanged search work, before objective rounding. It omits the additional CPU cost. **All isolated improvement on the new panel comes from nw04.** Its bound repeated across three seeds, still far short of 16,862. Removing nw04 leaves zero direct improvement on the other seven. This is evidence of transfer across matrix sizes inside one structure. It is weak evidence for broader family transfer.

* On 72 primary calls per solver, Kortral returned 57 points and 15 reported optima, parent 55 and 15, HiGHS 36 and 1, SCIP 35 and 1. Prior panels have received extensive development attention. On comparable bounds Kortral won/tied/lost 21/5/26 against HiGHS and 28/5/15 against SCIP. Missing peer bounds count separately. The two extra points cannot be attributed to a lower-bound-only pass.
* Against the parent, dual comparisons were 8/55/9. [AB then BA repeats](transfer83/retests.txt) covered all ten models with a primary loss on either metric. Median bounds remained worse on dano3_3, opm2-z10-s4, rocII-5-11 and roll3000. The median primal on opm2-z10-s4 also worsened. None of these four produced a service certificate. Timing variation and screening overhead are possible explanations. Two repeats per build do not distinguish them.
* On the eight larger models, two-second Kortral coverage was 4/8, 3/8 and 4/8 over three seeds. Neither primal nor dual was within 10% of reference on any of the eight at seed zero. At ten seconds coverage was 3/8 for both Kortral builds, 5/8 for HiGHS and 4/8 for SCIP. Mean dual error was .7242 for Kortral, .7197 for parent, .4045 for HiGHS and .5364 for SCIP. The longer runs were independent restarts. On nw04 HiGHS reached 16,314 while Kortral reached 4,915.
* All eight primary Kortral CLI times exceeded 2.2 seconds. The nominal campaign includes different interfaces and timing boundaries. In [hard process tests](transfer83/strict.txt) of the final normalized build with 1.65 internal seconds and a two-second kill, the candidate returned 10 points in 24 calls with four timeouts. Parent returned 11 with three. One of two candidate nw04 runs missed the deadline. The new bound is valuable only when delivered.

[Representation tests](transfer83/layout.csv) showed that row scaling erased six of ten bounds in the first implementation. The normalized build restored all six. All ten survived positive power-of-two row rescaling and column reversal with renaming. Row reversal changed nine prices, sometimes sharply. The chosen flow subgraph and greedy allocation remain order dependent. Original-input projections and prices matched across both builds on the full panel. The primary and repeat campaigns used the initial build. The final build was tested separately under strict deadlines.

[Independent replay](transfer83/certificate.py) checked all ten prices against HiGHS-parsed matrices with exact rational row normalization, graph reachability and a separate queue-based path algorithm. Across the main, repeat and strict campaigns, 275 assignments from 472 calls passed SCIP original-space and separate numeric matrix checks. Other solver bounds received consistency checks against known feasible objectives. These checks do not independently prove every branch-and-bound optimality claim. The release suite passed 365 tests with three ignored. The [new tests](../src/search/mip/service/tests.rs) include 128 signed binary systems checked over all subsets and 128 cyclic transport models checked over all gate openings.

## Next experiments in order

1. **Make delivery predictable.** Reserve measured parse and output time by bytes and nonzeros. Track remaining work before starting another root solve. Preserve the best independently feasible point across budget extensions. Require no additional process misses relative to parent and report primal integral as in the [2026 MIPfeas protocol](https://gams.com/blog/2026/03/expanding-the-focus-introducing-the-mipfeas-benchmark/). Include paired solver runs under identical external clocks.
2. **Recover the LP gap first where it dominates.** Log residuals, time to a usable basis, bound per matrix traversal and time to first verified incumbent. Compare sparse simplex, CPU first-order iterations and warm crossover at equal work. Test GPU batching only for many repeated matrix products after charging transfer and synchronization. [2026 fix-and-propagate research](https://link.springer.com/article/10.1007/s12532-026-00312-7) motivates using low-precision LP points for reversible decisions with continuous recovery. A low residual alone cannot certify a discrete bound. No GPU experiment was performed here.
3. **Feed structure back into search.** Compare a small family of valid source selections and simultaneous price raises. Expose individual violated flow inequalities to the root LP. Measure marginal bound improvement per reoptimization iteration and basis fill. The [October 2026 interpretable cut-selection preprint](https://arxiv.org/abs/2610.29311) tests transfer to harder instances and supports evaluating policies separately from cut generation. Start with a deterministic baseline. Reject a policy that improves only familiar families.
4. **Strengthen the holdout.** Cluster by normalized incidence, objective and shared column signatures before splitting. Hold out whole generators and test both larger and smaller instances within each structure. Report leave-one-family-out effects, independent seeds, equivalent formulations, fixed-work ablations and paired time budgets. Require improvement after removing the largest contributor, stable primal coverage, no invalid certificates and no worse strict deadline reliability before promoting a general default.
