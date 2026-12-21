# Four unseen MIPLIB instances and a schedule for ns1208400

[Reproduction](unseen/README.md) · [Two seconds, seed 0](unseen/check20.csv) · [Seed 1](unseen/check21.csv) · [Feasible points](unseen/repeat.json) · [Independent verification](unseen/verify.py)

## Selection and outcomes

Starting from 40d3f5d, remove the 31 previous models from the [MIPLIB 2017 benchmark set](https://miplib.zib.de/set_benchmark.html). Retain finite reference objectives, sort by rows plus columns and take the first four. The totals were 81, 126, 317 and 568. This excludes infeasible neos859080 at 324. The list was fixed before any solve. Only the [first](unseen/before0.csv) [two](unseen/before1.csv) baseline runs measure performance on previously unseen inputs. All further runs use these models for development. The small-model selection does not estimate performance on the whole library.

The baseline found 6 of 8 incumbents. It lost twice to HiGHS and once to SCIP on comparable primals, and four times to HiGHS and twice to SCIP on duals. Both missing incumbents were timtab1. The final solver found 8 of 8. Each table entry lists the minimization objective followed by its lower bound. A single value in a field means both seeds agreed at the shown precision. Limits were two seconds.

| Instance | Baseline before tuning | Final EdgeSolver | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| markshare2 | 61 or 73 / 0 | **33 / 0** | 58 / 0 | 63 or 51 / 0 |
| neos5 | 15 / 14 | **15 / 14** | 15 / 13.75 | 15 / 13.67 or 13.92 |
| assign1-5-8 | 212 / 190 | **212 / 210** | 212 / 198 or 197 | 223 or 218 / 186.35 or 186.36 |
| timtab1 | missing / 368,759 | **781,973 or 783,292 / 665,494** | 1,006,652 or 799,665 / 645,965 or 661,623 | 1,031,054 or 1,149,786 / 465,530 or 517,160 |

Wins / ties / losses compare only finite pairs, within relative or absolute tolerance 1e−6. The one-second run has fewer comparable primals because peers sometimes returned no point.

| Budget | Primal vs HiGHS | Dual vs HiGHS | Primal vs SCIP | Dual vs SCIP |
|---|---:|---:|---:|---:|
| 2 seconds | 4 / 4 / 0 | 6 / 2 / 0 | 6 / 2 / 0 | 6 / 2 / 0 |
| 1 second | 4 / 3 / 0 | 6 / 2 / 0 | 6 / 0 / 0 | 6 / 2 / 0 |

The audit also checks the strongest peer endpoint recorded on each model and seed across the two-second development panels. EdgeSolver did not prove optimality on these four instances. In particular, the reference costs of 1 for markshare2 and 764,772 for timtab1 leave significant work. A [longer HiGHS solve](unseen/reference.json) confirmed the neos5 optimum of 15.

## Regression panel

[Seed 0](unseen/all0.csv) · [Seed 1](unseen/all1.csv) · [Matched nodes](unseen/repeat_nodes.csv)

The final build delivered feasible points in 62 of 62 runs across the previous 31 cases. HiGHS delivered 53 and SCIP 56. Primal comparisons were 41 / 12 / 0 against HiGHS and 45 / 11 / 0 against SCIP. Dual comparisons were 50 / 12 / 0 and 52 / 10 / 0 respectively. On ns1208400, the two EdgeSolver times were 0.052 and 0.055 seconds. Neither peer produced a point on this case within the budget.

The comparison against 40d3f5d includes one timed primal decline on neos-3083819-nubu seed 1 and three timed bound declines on mas74 both seeds and mas76 seed 1. The revised solver reached fewer nodes in each case. Replaying each at equal node limits tied both endpoints. This controls for node throughput and does not establish equal wall-clock speed. The maximum measured time on the final two-second regression panel was 2.070 seconds for EdgeSolver, 3.264 for HiGHS and 2.052 for SCIP. The four-model serial tests and three-worker regression panel are reported separately.

## Why ns1208400 needs two interpretations

The [original instance](https://miplib.zib.de/instance_details_ns1208400.html) has 2,880 binary choices and three continuous counters. The solution has cost **2**, matching the published objective, with a maximum row violation of **1e−10**. The original solver tolerance is unchanged. This is a numerical optimum. The literal decimal model is infeasible.

**Matching lower bound.** Use zero-based team labels and one-based dates. Each team plays every opponent in the other division once and each divisional rival twice. The 20 slot equations per team therefore leave four byes. Each cross-division match must occur by date 16 because a cover requires the match or five byes in that prefix. On chargeable date 18 the four teams {0, 2, 3, 5} cannot play one another. Only teams 1 and 4 are available to them. At least two of the four must be idle. In general the [solver](../src/search/mip/league.rs) maximizes |S| − |N(S)| over team sets for each charged date. Any active subset has to match distinct opponents. Removing additional restrictions only increases the possible neighborhood, so the deficiency remains a lower bound.

**Construction.** A round-robin rotation supplies the required meetings. Exchanging the two colors on a connected component of two rounds preserves each team's slot occupancy including byes and every pair's game count. Reversing the venues of a pair preserves the orientation quotas. Incrementally rescore the affected teams for venue windows, idle dates, forbidden matches and late first meetings. Publish a matching optimum only after checking the full vector on the original rows and matching the lower bound.

**Exact decimal contradiction.** A row limits team 9 to three byes by date 14. In each of five coverage rows, the greatest possible contribution from those byes is 3 × 0.3333333333 = 0.9999999999. With exact decimals all five opponents {0, 1, 2, 3, 5} must therefore play team 9 by date 14. The exclusion rows allow only dates 3, 6, 9 and 12. Five distinct games cannot fit in four slots. The [checker](unseen/verify.py) verifies these row supports directly. Interpreting just those rounded one-third coefficients as the rational 1/3 gives zero residual on the saved point. No input was changed in any benchmark.

## From structure to search

### Periodic equations

For timtab1, write the bounded durations as x. Each equality has one integer wrap variable multiplied by a common period P. Eliminate the wraps modulo P. Integer row operations and unit pivots generate congruences without dividing by a nonunit. Abandon a basis if an intermediate duration coefficient leaves {−1,0,1}. This supplies both search directions and valid inequalities in [one implementation](../src/search/mip/congruence.rs).

* For a free column, change it by an integer step and compensate each pivot by its signed coefficient. Reduce durations modulo P. This preserves the modular equations. Use the distance around the circle to each allowed interval as a penalty, then recover all wraps and check the unmodified model. Restricting this primal heuristic to integer steps has no role in the lower bound.
* Complement durations near their upper bounds. Projecting an unpriced interval of length w leaves a signed sum A − B congruent to an interval [r − w, r] modulo P. For r > w, every feasible point satisfies A − B ≥ r − w or B − A ≥ P − r. Nonnegative A and B imply A/(r − w) + B/(P − r) ≥ 1. If bounds rule out a branch, use the other branch directly. The separation applies to continuous durations too. This follows the split-cut approach studied for [periodic timetables](https://doi.org/10.1007/s10107-025-02220-5).
* An input RHS of −2.84217e−14 needs explicit error handling. Track the sum of input error bounds through row operations, reject a basis above 1e−8 and weaken cut RHS values outward by P × 1e−8. Use the existing conservative LP dual evaluation. The independent verifier combines the original decimal equations with [116 signed row combinations and multipliers](unseen/cycles.json), recomputes branch distances exactly, and minimizes the remaining reduced costs over the variable box. It certifies 665,493.9636, slightly above the reported 665,493.9564.

Discarding every zero-price cut gave 659,194.77 and lost to a HiGHS run at 661,623.28. Degenerate LPs can assign zero price to a useful constraint. Retaining the latest 28 cuts alongside all positively priced cuts, with 80 additions per round and priority for fully priced rows, raised the bound above that peer result.

### Assignment and residual search

For assign1-5-8, each task pays at least the sum of its interactions with other members of its assigned group. Enumerate groups by size, subtract task prices from group costs, minimize each group's reduced cost, then add the price of covering every task once. This relaxes disjointness. Round the resulting lower bound up because the charged interactions are integral. The [independent enumeration](unseen/prices.json) uses a different price vector and keeps the four cheapest distinct groups of size five. It also certifies 210.

Reserving time for group pricing reduced the one-second incumbent from 212 to 216. A [swap search](../src/search/mip/groups.rs) preserves exact sizes, updates two group loads per task and evaluates the full maximum over all epigraph rows. It restored 212 and raised the one-second bound from 209 to 210. On markshare2, targeting a small positive slack in the [quadratic residual search](../src/search/mip/minimax.rs) moves the energy minimum inside the feasible orthant. Every published vector must still satisfy the original bounds and improve the actual objective.

### Hardware and scope

The [2026 Land–Doig competition](https://www.mixedinteger.org/2026/competition/) and [cuOpt's separation of primal and dual work](https://docs.nvidia.com/cuopt/user-guide/latest/introduction.html) motivated measuring feasible points independently of bounds. These tests use CPU release builds. The hot loops use packed bit sets, contiguous arrays, sparse modular directions and an active cut pool small enough for the existing dense simplex implementation. Temperature controls acceptance of temporary energy increases. It never enters an optimality proof. No GPU performance was measured.

The next independent test should freeze a second panel before inspecting any results, include larger models and multiple time limits, and compare progress over time. The main outstanding mathematical gaps are stronger lower bounds for multidimensional packing and closing the remaining timetable relaxation gap.
