# 80 · Four new MILP optima and a test of generalization

[Experiment 79](79-energy-prices-and-separators.md) · [Reproduce](transfer80/README.md) · [Benchmark summary](transfer80/summary.txt) · [Candidate](transfer80/edge.csv) · [Parent and peers](transfer80/peers.csv)

**Result.** On the seven families that exposed the previous report's transfer problem, feasible coverage rose from 3/7 to 7/7 and four optima were independently confirmed. On eight further families frozen before development, coverage stayed at 7/8. HiGHS won all six comparable dual bounds there. The evidence supports keeping the new methods and prioritizing a general relaxation engine next.

## Design from first principles

For a minimization problem, a point is useful when it satisfies the original model. A bound is useful when it covers every feasible point, including points the search cannot construct. This distinction determines what a projection may discard. If a local variable is uniquely determined, substitute it. If different internal states have the same boundary, retain the least cost for that boundary. If a coupling is too expensive to enforce, price it with a multiplier whose sign makes the relaxed value a lower bound. A heuristic may restrict the domain and lose solutions. Any proof needs an independent justification for each restriction.

The [dispatcher](../src/search/mip/construction.rs) keeps the existing original-space acceptance checks. Five methods use matrix coefficients, domains and costs. No benchmark names, reference answers, external solvers or proof files enter the production path.

| TRIZ technique | Mathematical conflict | Implemented experiment |
|---|---|---|
| Taking out | Exact-one groups have thousands of columns but few external effects. | Substitute the group's affine outputs. Filter by the minimum contribution of every other group. |
| Inversion | A direction choice breaks conservation when flipped alone. | Begin with exact conservation. Close one directional gap at a time with a cycle. |
| Segmentation | Hundreds of local truth tables participate in one cyclic system. | Eliminate local auxiliaries, then solve only the shared Boolean variables together. |
| Symmetry | Interchangeable labels multiply equivalent search branches. | Enumerate unlabeled cuts once and order them by cardinality. |
| Separation by function and feedback | A globally feasible plan must pay shared setup charges once, but isolated subproblems cannot see one another. | Use one shortest-path recurrence with two cost functions. Repair with marginal costs and certify with shared prices. |

## Measured effects

Two-second nominal limit, seed zero, original order. A dash denotes no incumbent. Durations for the four closed models are medians over the original order at three seeds, the ten-second run and three simultaneous row and column permutations. Times include CLI startup. The interval model consumes the remaining generic solver budget after its construction.

| Model | Parent incumbent | New incumbent | New lower bound | Median CLI |
|---|---:|---:|---:|---:|
| graph20-20-1rand | −8 | −9 | −9 | 20 ms |
| bnatt400 | — | 1 | 1 | 60 ms |
| 30n20b8 | — | 302 | 302 | 69 ms |
| cbs-cta | — | 0 | 0 | 56 ms |
| cmflsp50-24-8-8 | — | 57,502,742.96 | 54,633,092.86 | 2.09 s |
| reblock115 | −32,195,663.11 | −32,284,078.97 | −38,981,100.54 | — |
| sct2 | 166.89 | 166.89 | −231.12 | — |

### Capacity choices

[Code](../src/search/mip/construction/choices.rs) · [Independent checks](transfer80/bounds80.py)

For fixed resource vector p, a remaining inequality is Σ fᵢ(sᵢ) ≤ b − a·p. Let mᵢ be the minimum of fᵢ over the current domain. Reject choice s in group i if

    fᵢ(s) − mᵢ > b − a·p − Σ mⱼ.

This is exact for one row and necessary for the conjunction. Missing zero coefficients matter when a minimum is negative. The sparse implementation explicitly retains these zeros. Repeat until stable, branch on a smallest nontrivial domain and search bounded resource combinations in increasing cost order. All proof arithmetic uses checked input magnitude limits and integer operations. An interrupted branch yields no claim of exhaustion.

For 30n20b8 the solver projects 18,380 columns onto 30 groups with start and completion outputs and two priced resources. Two units of each cost 2 × 100 + 2 × 51 = 302. An independent CP-SAT model built from the original rows found no feasible plan below 302. The unit test compares 128 small signed examples to enumeration.

### Balanced flow

[Code](../src/search/mip/construction/circulation.rs) · [Exact reconstruction](transfer80/exact80.py)

Kirchhoff conservation defines a linear subspace. A cycle lies in its null space. The direction gates in cbs-cta impose a union of two intervals on each signed flow. Multiply selected balance equations by −1 to orient the incidence matrix, start at zero in the interval hull, and attempt to move each flow to a permitted interval. Send the change back through residual paths. Once a direction is locked, update the residual endpoints so later cycles preserve the lock. Failure to find a path is a heuristic failure.

All objective coefficients and lower bounds are nonnegative, so the zero-cost point proves optimality. The independent reconstruction keeps only the returned support and binary choices. It intersects the exact original bounds, subtracts mandatory flows, scales dyadic endpoints to arbitrary-precision integers and solves a separate transshipment problem. All four distinct supports admitted exact zero-cost solutions meeting every row. At two seconds HiGHS returned 10,364,883.21 and SCIP 908,924,466.66.

### Binary feedback and disjoint cuts

[Projection](../src/search/mip/construction/logic.rs) · [Clause learning](../src/search/cdcl.rs) · [Cut packing](../src/search/mip/construction/cut_packing.rs)

For bnatt400, 3,200 local auxiliary bits can be reconstructed from 400 shared bits. Enumerate the small local relations, keeping the ambiguity checks conservative. For each forbidden partial assignment, retain a clause only if dropping any literal permits a local witness. These prime clauses are equivalent to the projected table. The existing CDCL engine first tries the cheaper objective value, then the other value only after a contradiction. A timeout remains unresolved. All 256 three-bit relations passed exhaustive equivalence tests. An independent CP-SAT check scaled the original rows by 1,000 and ruled out cost zero. The verifier bounds each row's total scaling error below one integer unit.

For graph20-20-1rand, the four local inequalities defining an edge exclude exactly the odd-parity triples of two vertex bits and a crossing flag. Every active copy needs a nonempty cut, and each edge can be used once. Match the copies by their vertex incidence masks. Hold one side bit fixed to remove complementation symmetry and toggle one vertex per Gray-code step. If k more cuts must use at most r unused edges, the smallest remaining cut has at most floor(r/k) edges. This gives a sharp early cutoff. The independent check reconstructs every required inequality, evaluates all 524,287 nontrivial anchored partitions in parallel and excludes ten disjoint cuts. All 63 nonempty four-vertex graphs also matched a subset dynamic program. SCIP reached −9 with a proof at ten seconds. HiGHS and the parent still had −8 at that budget.

### Interval production and shared charges

[Code](../src/search/mip/construction/intervals.rs) · [Measured stages](transfer80/stages.csv) · [Saved multipliers](transfer80/prices.json.gz)

Two-row supports identify paths of adjacent exact-cover rows. Check that every longer column covers a consecutive interval. In cmflsp50-24-8-8, the 1,096 cover equations split into 50 paths competing for 24 capacity rows. An arc simultaneously covers the rows between two path positions. Dynamic programming replaces a whole path at a time, preserving the exact covers. The construction tracks current gate users and residual capacity. It penalizes incremental overload, updates congestion prices and perturbs costs during repeated cooling cycles.

For the lower bound, price capacity with λ ≥ 0. Each shared gate z can distribute a total charge c_z + λ·w_z to local setups y. Raise the charges on used setups and project back onto a nonnegative simplex. For arc costs including local charges, compute suffix distances D. The differences Dᵢ − Dᵢ₊₁ telescope across each interval and sum to at most its arc cost. They become prices for the original cover rows. The original LP's outward-rounded bound calculation handles residuals, avoiding any assumption that an integral path dominates every fractional plan.

| Repair sweeps | Best feasible cost | Pricing iterations | Best lower bound |
|---:|---:|---:|---:|
| 100 | — | 1 | 50,267,705 |
| 500 | — | 101 | 53,912,443 |
| 1,000 | 58,772,028 | 501 | 54,348,303 |
| 2,500 | 58,194,808 | 2,501 | 54,627,906 |
| 5,000 | 57,502,743 | 6,000 | 54,633,093 |

The checker recomputes the row constant and every reduced cost using rational arithmetic on the original binary64 coefficients. It establishes 54,633,092.8573688. At two seconds the parent had 48,325,416.53 and HiGHS 54,643,182.13. The latter remains about 10,089 higher. No parent, HiGHS or SCIP run returned an incumbent on this instance even at ten seconds. Candidate cost varied from 57,248,008 to 58,464,842 in the seven main trials. The seed-zero gap remains 4.99%. The ten-second incumbent did not improve after the fixed work limit.

## What the comparison establishes

The panel combines 40 previously studied models and eight new families selected by the [frozen rule](transfer80/panel.csv). The solver was frozen before inspecting the new results. One run per model at seed zero, nominal two-second limits, two simultaneous workers per batch and up to four threads per peer. EdgeSolver's timer includes CLI startup and peer timers start after loading. Batches ran separately on a shared machine with some overlapping development work. The comparison measures short-budget solution quality and does not establish speed leadership.

| Build | Feasible | Optimal status with reference agreement | Finite bounds | Primal within 1% | Dual within 1% |
|---|---:|---:|---:|---:|---:|
| EdgeSolver 80 | 42 | 14 | 48 | 19 | 19 |
| Parent 9143df0 | 37 | 10 | 48 | 14 | 16 |
| HiGHS 1.16.1 | 29 | 1 | 40 | 3 | 7 |
| SCIP 10.0.2 | 23 | 0 | 33 | 1 | 4 |

Four additional incumbents came directly from the new methods. The fifth was blp-ic98, which has been sensitive to the time limit. Among comparable values, the candidate won/tied/lost 23/1/4 primals and 20/5/15 duals against HiGHS. Against SCIP these counts were 19/2/2 and 21/4/8. Missing incumbents and bounds are tabulated separately in the [summary](transfer80/summary.txt).

**Untouched families.** EdgeSolver and its parent found seven points each, HiGHS six and SCIP five. Neither EdgeSolver build solved any of the eight to optimality. HiGHS proved drayage-25-23. Across the six common finite bounds HiGHS won six times. On h80x6320d the candidate returned 16,863.78 versus the parent's 8,236.32. Together these results argue against a broad performance claim. The new set becomes development data after this report.

**Regressions.** We alternated two pairs for each observed two-second loss against the parent. [Retest medians](transfer80/retests.txt) tied on the h80x6320d primal and satellites2-60-fs dual. The cost266-UUE dual improved from 21,486,696 to 21,492,870. The initial losses remain in the comparison. Two pairs do not establish an absence of regressions. Both builds missed leo2 during this panel despite an earlier success. The other missing points were momentum1, traininstance2, dano3_3, satellites2-60-fs and sing44.

**Timing.** Only 15/48 candidate calls fit inside two seconds of harness wall time including point validation and storage. In a [separate process deadline test](transfer80/strict.csv), five seeds rotated across the five new methods. A 1.65 s internal allowance left headroom for startup and output. All 25 finished by 1.744 seconds and 20 returned the proven optima. This test covers selected targets only.

**Verification.** The archive contains 297 main calls, 12 serial retests and 25 deadline trials. All 239 returned assignments from these 334 calls were replayed against original-space constraints with SCIP and HiGHS plus NumPy. The five new mathematical claims have the additional checks above. For other models, bounds passed consistency checks against references and feasible points, which do not constitute independent proofs. The serial release suite passed 351 tests with three ignored. Clippy with warnings denied, cargo fmt and Ruff passed. The release binary hash matched the measured executable after testing.

## Next experiments and decision rules

1. **General LP bounds first.** The six common dual losses on unseen families are more informative than another solved development case. Separate presolve, relaxation, separation and reconstruction time. Save a valid row-price vector after every improving pass. Compare at equal matrix passes as well as elapsed time. Require no deterioration of the retained bound with a longer uninterrupted run. Start with sct2, whose reported lower bound deteriorated from −231.12 at two seconds to −483.30 at ten seconds.
2. **Learn which subsets to reoptimize.** Production pricing gained only about 5,187 after iteration 2,501. Redirect late work to pairs of paths sharing a tight bin. Permit a fractional repair on fixed gate supports. Keep a method only if its median incumbent improves across five seeds while the certified lower bound and coverage survive.
3. **Reuse projections beyond full-model matches.** Extract connected components after temporarily removing high-degree coupling rows. Let exact tables, domain filters and path sweeps return both local decisions and residual resource vectors. Price the common rows and repair only violated components. Freeze another family sample first. Score missing solutions as failures and measure the integral of primal and dual errors over time.
4. **Measure before moving to accelerators.** The four closed models already spend under 80 ms each in these CLI trials. Focus profiling on the long sparse LP passes. Compare contiguous CPU batches and warm-started sparse simplex against the current solver. Test GPU batches only when the available parallel work amortizes transfers and synchronization, including an independent CPU check of every proposed bound. No GPU acceleration was measured in this experiment.
