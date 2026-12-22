# 78 · Two independently verified MILP optima and a weak transfer result

[Previous report](77-terminal-cuts-and-patterns.md) · [Reproduction and raw data](relax78/README.md) · [Truss proof](relax78/truss.py) · [Facility proof](relax78/median.py)

**EdgeSolver closed both targeted gaps. On eight fresh models it found one incumbent and proved no optima.** The evidence supports two specific structural methods. General MILP performance remains the limiting factor.

## What to change and how to decide

Report 77 identified a weak truss relaxation, a timing-sensitive facility bound and a timetable plateau. We froze two new families per size band before inspecting their solver results. We chose the first two gaps because both models contained thousands of columns but far fewer independent choices. The working hypothesis was that pricing those choices could recover the information lost by relaxing their encodings.

| TRIZ principle | Conflict | Experiment and decision |
|---|---|---|
| Change dimensions | Equilibrium is cheap to enforce in forces. Compatibility is cheap in displacements. | Parameterize equilibrium once. Keep only the virtual work of each independent force mode. Accept a chain only after checking all implications and its graph. |
| Segmentation | Local designs are small. The set of complete designs is enormous. | Compare local minima, adjacent section prices and a propagated interface law. Require an independent lower bound at the cost of a reconstructed design. |
| Separation by function | An aggressive beam helps find designs. Dropping an inexpensive path can invalidate a proof. | Share the transition equations. Use one representative per bucket for discovery and enclose every surviving prefix for proof. Discard an interrupted proof pass. |
| Taking out | Thousands of continuous variables hide only ten facility choices. | Eliminate the prefixes, charge each column once and branch on sites. Check every leaf of a separate proof tree with integer arithmetic. |
| Feedback | Time-limited runs mix mathematical strength with throughput. | Test three seeds, five joint permutations per target and two budgets. Retest all comparable losses serially. Compare residual losses at fixed work. |

No model identifier, reference value, known solution or external solver is an input to either Rust algorithm.

## 1. Mechanics gives a one-dimensional interface

Let B be the signed incidence matrix including direction cosines. At fixed positive areas A and stiffnesses E, equilibrium requires Bq = f and compatibility requires σ/E = Bᵀd, with q = Aσ. The 210 bar forces have only 42 independent coordinates after imposing 168 independent equations. Write q = a + Nt with BN = 0. Then

    Nᵀ diag(1/E) σ = 0.

This is stationarity of the complementary energy Σ q²/(2EA) on the equilibrium subspace. It forces adjacent choices to agree on the stress of their shared member. Static strength alone cannot express that condition.

The [recognizer](../src/search/mip/construction/elastic/chain.rs) checks size increments, binary order, the four rows of each product, stress limits, buckling, geometry, Hooke's law and force balance. Sparse elimination uses outward intervals. A discarded small coefficient contributes an error interval to both the force and virtual work. A singular pivot, unsupported graph or ambiguous gate leaves the original heuristic available.

On a path, private bars give an affine work law. Including the previous interface gives g + mt. For shared force a + bt + ct′ and next section A, the current work equation is g + mt + bσ/E = 0. Eliminating t gives

    D = EAm + b²
    t′ = (−EAg − ba − Dt)/(bc)
    cσ/E = c(ma − bg)/D + (c²m/D)t′.

Only an admissible interval for t′ and the two coefficients of the last equation need cross the boundary. The proof pass merges by interval hull and minimum prefix cost. The grid affects precision and memory. No point needs to equal a grid center. A cap C only asks if any cheaper path remains. Even an infeasible beam proposal can supply a cap because the resulting bound never exceeds C. A separate displacement solve reconstructs the primal point.

| Instrumented stage, seed 0 | Value | Interpretation |
|---|---:|---|
| Parent at 2 s | 14,687.636354 | Reported dual |
| Independent local minima with minimum link costs | 315,457.164466 | Diagnostic sum |
| Neighbor consistency | 322,446.950186 | Lower bound |
| Beam and reconstruction | 326,481.142828 | Feasible upper bound |
| Complete interval pass | 326,481.14282798686 | Lower bound retained by the solver |

The [probe](relax78/stages.txt) spent about 202 ms on the new pricing and search after the old heuristic in one isolated call. The beam alone establishes no lower bound. Full CLI times below include reconstruction.

**Independent check.** A second implementation takes the binary64 coefficients read by HiGHS as exact rationals. It checks a different, centered basis against all equilibrium rows and proves rank by rational elimination. It enumerates the local areas and propagates integer intervals at scale 10¹⁴, with 24,625 buckets at peak. It rules out cost below 326481.142827989. It then reconstructs displacements over the rationals from the saved areas and checks all 5,628 rows and all original domains. Every possible objective is 30 times an integer plus the diagonal price times another bounded integer. Enumerating the latter proves that the next attainable cost is exactly **179484906394485921 / 549755813888**. This exact claim applies to the parsed coefficients. The production result itself is numerical.

## 2. Price the missed prefixes

For a binary chain, each nonnegative auxiliary is at least the product of its prefix. With positive costs it is sufficient for a lower bound to charge that product. When ten of the 100 site bits are zero, each chain pays until the first selected site. Its cost is the minimum distance to an open site. The [reduction](../src/search/mip/construction/chains.rs) accounts for nonuniform site and auxiliary costs, including the expensive last entries.

For selected sites S, client i and any price λᵢ,

    min(j in S) cᵢⱼ ≥ λᵢ − Σ(j in S) max(λᵢ − cᵢⱼ, 0).

The right side subtracts at least the largest individual discount. Add the saved site costs and choose the largest remaining discounts consistent with fixed sites and cardinality. This is a valid bound for every price vector. Subgradient updates choose new prices. Every evaluation uses integers in units of 1/256. The relaxed minimum is integral, so rounding the resulting floor upward is valid.

The root alone reached **360.027344**, below the parent's 367.752095 at two seconds. Branching made the difference. Both children inherit the parent's lower bound and stopping uses the least open price. The [recorded tree](relax78/tree.json) contains 838 splits and 839 leaves. A separate checker rebuilds the prefixes in reverse from original rows, verifies the complete dichotomy and shows each leaf costs strictly more than 422 or directly evaluates its only remaining choice. The saved assignment satisfies every row at **423**. The CLI's generic node counter excludes this internal tree.

## 3. Measurements and limitations

Median primal / dual across seeds 0, 1 and 2 on original layouts. All are minimizations. Missing incumbents are excluded from the primal median and counted separately.

| Model and budget | Parent 77408a3 | Candidate | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| milo-v12-6-r2-40-1, 2 s | 328518 / 14688 | 326481 / 326481 | 331175 / 312977 | 1468764 / 238852 |
| milo-v12-6-r2-40-1, 10 s | 328518 / 211988 | 326481 / 326481 | 330807 / 315175 | 1468764 / 245260 |
| rmatr100-p10, 2 s | 423 / 367.75 | 423 / 423 | 429 / 363.53 | 763 / 363.61 |
| rmatr100-p10, 10 s | 423 / 385.03 | 423 / 423 | 425 / 368.15 | 425 / 363.61 |

HiGHS found two points in three short truss runs. All other cells had three. Candidate median CLI times at two seconds were **0.431 s** and **0.155 s**. All 22 candidate calls including permutations matched the two optima. Maximum measured harness times were 0.728 s and 0.233 s. Every accepted point was checked by SCIP on the original model and by a separate matrix evaluation. Only the two targets received new complete lower proofs.

| Seed 0, nominal 2 s | Points / 32 | Matched optima | Finite bounds | Solver times above 2.2 s | Full calls within 2 s |
|---|---:|---:|---:|---:|---:|
| Parent | 25 | 7 | 32 | 1 | 9 |
| Candidate | 25 | 9 | 32 | 6 | 10 |
| HiGHS | 18 | 0 | 27 | 5 | 1 |
| SCIP | 14 | 0 | 23 | 2 | 0 |

On nu25-pr12 HiGHS reported native Optimal at 53905 / 53900. This counts as a point at the reference and a tolerance stop in the matched-optimum comparison. We gave each solver its own two-second allowance before loading and checking overhead. Full calls include harness work and archiving, excluding later proof replay. These counts expose deadline risk. Strict service performance requires reserving overhead prospectively. The two-worker runs used a shared machine, separate batches, four requested peer threads and the default EdgeSolver CLI. There was no CPU pinning or GPU trial.

The 24 earlier models have guided development. The **eight fresh models** are a better warning about transfer. All four builds found a point only on cost266-UUE. EdgeSolver's 30,499,561 was the best returned cost and still about 21% above reference. Across the eight, EdgeSolver had three comparable dual losses to HiGHS and one to SCIP. Missing bounds and joint failures are recorded separately in the [replay](relax78/summary.txt).

Compared with the parent, the full panel had one comparable primal win, three losses and seven joint misses. Dual counts were two wins, 26 ties and four losses. The mean clipped relative dual distance fell from 0.3190 to 0.2862. Primal distance worsened from 0.3524 to 0.3555. Four alternating pairs per loss removed five median losses. Two remain under the clock.

| Model | Parent median dual | Candidate median dual | Fixed nodes | Both builds at fixed work |
|---|---:|---:|---:|---:|
| csched007 | 284.6024 | 283.6310 | 96 | 287.877311, 29,652 LP iterations |
| dws008-01 | 7532.5769 | 7490.2646 | 208 | 7532.576936, 21,496 LP iterations |

Identical work counters and bounds under node limits support a throughput explanation. They do not establish its cause or resolve either timed loss. Neither new construction fired on those models. Fixed-work timings included compiler contention and are unsuitable for speed comparisons.

## 4. A failing routing test exposed a separate pricing problem

The existing X-n106-k14 test requires a lower bound of at least 90% of 26,362 in two seconds. Two isolated parent runs reached 21,712 and 21,383. The MILP-only candidate reached 22,564 and 21,569. A first experiment mixing the restricted master with the geometric center priced the root very poorly. The center alone immediately gave 21,409, but repeating that price cannot add information.

For an existing route of cost C with visit vector v, a dual vector π overcharges it by δ = max(0, vᵀπ − C). The smallest Euclidean displacement to that half-space subtracts δv/(vᵀv). The [root loop](../src/search/vrp_cg.rs) sweeps recent routes first and clips negative coordinates. This supplies trial prices for eight rounds on large dense roots without input tours or cuts. The complete route oracle still evaluates every bound. The first version covered bidirectional pricing only. A remaining failure on X-n115-k10 exposed the same issue with the forward oracle. Both now use this initialization.

| Set X instance | Geometric center | Best raw bound in eight rounds | Independent integer lower bound |
|---|---:|---:|---:|
| X-n106-k14 | 21,409.25 | 24,501.58 | 24,509 |
| X-n115-k10 | 9,367.53 | 11,357.05 | 11,358 |

The [independent evaluator](relax78/routes.py) recomputes integer distances, scales a saved vector by one million and prices all permitted walks with a forward load dynamic program. It uses no bidirectional joins, dominance tests or solver code. Every elementary route is in this relaxation. Adding the worst negative reduced cost per load unit times total load gives a conservative bound. This independently establishes the two test thresholds. These are lower bounds only. The earlier MILP panel predates the routing change, which is isolated to the vehicle-routing engine. The [final timed test](relax78/routing.txt) returned 24,500 and 11,356. The final binary then matched the two MILP optima on [six additional runs](relax78/strict.csv) with a 1.75 s internal allowance and a hard two-second process cutoff. The slowest took 0.781 s rounded up.

**Verification total.** We replayed 178 assignments from 240 MILP calls including the retests and strict runs. Eight additional fixed-node diagnostics had no assignment. The final serial Rust release suite passed 342 tests with three ignored. Clippy, cargo fmt and Ruff passed. Earlier builds showed contention-sensitive routing tests and an overlapping parent build invalidated a documentation test artifact. We rebuilt the candidate and reran all tests. Use separate target directories for reproduction.

## Next experiments in priority order

1. **Deadline control.** Instrument time per LP refactor, feasibility batch and node. Reserve the measured high percentile of output and checking time. Compare serial external two-second cutoffs, first-point times and gap integrals across five rotated runs. Require no loss of matched optima or timely points.
2. **General feasibility.** On the seven joint misses, distinguish root LP failure, rounding failure and reconstruction failure. Extract exact-one row blocks first. Price only the shared resources and repair the smallest conflicting set by a restricted integer solve. Test on a new frozen family sample after this panel becomes development data.
3. **Broader decompositions.** The scalar truss law suggests a two-coordinate separator with a symmetric 2×2 Schur complement. Reject a wider representation when interval growth defeats the local floor. Test the same idea of pricing shared choices on the unresolved timetable pairs. Compare with the existing 274 floor under fixed work.
4. **Hardware.** Measure bytes touched and cache misses per surviving state. The serial dependency is between layers. Within one layer, try contiguous arrays and batched intersection tests before considering GPU work. Charge transfer, synchronization and verification. Keep the proof pass on the CPU until directed rounding and identical coverage have independent tests.
