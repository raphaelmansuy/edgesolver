# MILP bounds from network structure

[Reproduce the experiments](capacity/README.md) · [Previous study](58-milp-dual-progress.md) · [Final seed 0](capacity/final0.csv) · [Final seed 1](capacity/final1.csv)

The main result is on `n5-3`. EdgeSolver found an objective of **8,325** and a lower bound of **7,975.28** on both seeds. The remaining gap was **4.20%**. HiGHS returned bounds of 7,832.32 and 7,791.54 and objectives of 11,140 and 12,325 in the paired runs. The [reference objective](assessment/reference.csv) is 8,105. The [saved plan](capacity/network.json) is feasible and costs 220 more than that reference.

General MILP performance still trails HiGHS. On a fixed subset of 21 models with reference values and complete results across both seeds, the pooled median gap decreased from **10.14% to 6.81%**. HiGHS achieved **4.94%** and SCIP **19.90%**.

## What the paired runs measure

The baseline is `903f6fb`, [merged into main](https://github.com/raphaelmansuy/edgesolver/commit/74c5a108f7fbfe48700fb88258fef2c7e02790d3). All four solvers ran on the same 31 MPS files on an Apple M4 Max, with a nominal two-second limit per solver and three concurrent instance jobs. As in the earlier study, the general panel excludes `markshare_4_0`, `tr12-30` and `p200x1188c`. These are development results on a small, reused panel. Seed variation and competition for CPU time matter. Some benchmark jobs overlapped separate diagnostic runs on the host.

| Measure on the 28 general cases | Seed 0 | Seed 1 |
|---|---:|---:|
| New vs merged lower bounds, wins / ties / losses | 9 / 17 / 2 | 10 / 16 / 2 |
| New vs HiGHS lower bounds | 9 / 7 / 12 | 9 / 7 / 12 |
| Merged vs HiGHS lower bounds | 8 / 7 / 13 | 8 / 7 / 13 |
| New vs merged objectives | 3 / 22 / 1 | 3 / 22 / 0 |
| New vs HiGHS objectives | 6 / 2 / 15 | 6 / 3 / 15 |
| Feasible results, merged / new / HiGHS / SCIP | 26 / 26 / 23 / 25 | 25 / 26 / 24 / 25 |
| Cases with four finite objective and bound pairs | 23 | 24 |
| Median gaps on those cases, merged / new | 10.86% / 6.77% | 9.18% / 6.93% |
| Median gaps on those cases, HiGHS / SCIP | 4.00% / 19.90% | 5.07% / 17.96% |

For minimization, smaller feasible objectives U and larger lower bounds L win. Comparisons use finite pairs and absolute and relative tie tolerances of 10⁻⁶. Gap is 100 max(0, U − L) / max(1, |U|). On the fixed 42 runs, median distance from L to the reference R, measured as 100 (R − L) / max(1, |R|), fell from 3.44% to 2.68%. HiGHS reached 2.06% and SCIP 2.81%.

We also measured how far each solver fell behind HiGHS, giving no credit for beating it. Across 52 comparable bounds with references, mean 100 max(0, L_HiGHS − L) / max(1, |R|) fell from **3.216% to 0.585%**. Removing `n5-3` gives 1.359% and 0.608%. This measure is sensitive to unusually weak baseline runs. In particular, `neos-3024952-loue` returned a baseline bound of 17,701 on the second seed, compared with 22,882 on the first. The [earlier paired campaign](capacity/panel1.csv) with the new cuts and no path construction measured a smaller baseline shortfall of 2.794% and a revised shortfall of 0.596%. The large average improvement does not imply broad solver dominance.

## Derivation and implementation

### Separate two different questions

For every feasible plan, how much equipment has to be installed, and how much does routing through it have to cost? The [network detector](../src/search/mip/capacity.rs) checks positive flow coefficients, nonnegative costs and variables, integer equipment, unique column ownership, opposite signed flow endpoints and balanced demands. For multiple commodities it reconstructs a common graph from the signed incidence of capacity groups. It checks connected components of actual flow variables before associating an origin and destination with each commodity. Names and input order have no role.

Consider a shore S. For each commodity that starts outside and ends inside, summing conservation over S cancels internal arcs and leaves its demand dₖ as net inflow. Dropping outgoing flows and summing these demands proves

```text
Σ Cⱼ yⱼ ≥ d,    d = Σ dₖ
```

Here j indexes equipment on entering arcs. Different commodities share the same equipment. When opposite directions share a single link, summing the signed net balance instead gives an absolute demand. The shared-capacity detector verifies the two reversed endpoints and charges that link once. It also derives finite upper bounds on flows from the equipment boxes.

For any integer scale u > 0 write d = q u + r with 1 ≤ r ≤ u. Write Cⱼ = aⱼ u + bⱼ with 0 ≤ bⱼ < u. Then

```text
Σ min((q+1)r, aⱼ r + min(bⱼ,r)) yⱼ ≥ (q+1)r.
```

To see this, expand installed units into individual copies. If the sum A of their aⱼ reaches q+1 the result follows. Otherwise their remainders total at least (q−A)u+r. Truncating each remainder at r leaves at least (q−A+1)r. Indeed, either that many are at least r or each of the at most q−A truncated copies loses at most u−r. Nonnegative integer multiplicities allow capping each final coefficient at the right-hand side.

The [covering dynamic program](../src/search/mip/capacity.rs) gives an additional cost inequality. With equipment prices pⱼ, compute P(0)=0 and P(t)=minⱼ(pⱼ+P(max(0,t−Cⱼ))). Ignoring inventory limits can only decrease P. The sum of equipment expenditure across this cut is at least P(d). The directed model considers connected bipartitions of at most 20 vertices, with a bounded pool. The shared model grows connected shores of up to three vertices. Missing an inequality weakens the relaxation without excluding a feasible plan.

### Price paths with potentials

Deleting flow cycles preserves conservation and cannot increase equipment use or nonnegative routing cost. In the relaxed model we can therefore use each commodity's demand as a flow bound. On arc e, the resulting flow is bounded by Σ min(Cⱼ,dₖ)yⱼ over equipment on that arc. This follows by considering separately whether any installed unit covers the entire demand. The argument requires integral unit counts.

Let p be any vertex potential, cₑ the unit routing cost and tₖ the cost variable for one commodity. Multiplying its balances by p yields a valid inequality

```text
tₖ + Σₑ max(0, p_head − p_tail − cₑ) Σⱼ∈ₑ min(Cⱼ,dₖ)yⱼ ≥ dₖ(p_sink − p_source).
```

Residual shortest paths choose useful potentials. Validity does not depend on obtaining an optimal path price. The [shared cut pool](../src/search/mip/cut_pool.rs) repeatedly solves a finite-box LP, adds violated rows and reuses its basis. Only the conservatively evaluated dual bound can improve the global proof. The projected point never replaces the original incumbent. The previous [flow separator](../src/search/mip/flow_mir.rs) uses the same reoptimization code.

### Construct a feasible plan

The first network relaxation fixed the bound but a timed run lost primal progress when tree time was reserved for separation. The [path constructor](../src/search/mip/capacity/paths.rs) reuses the equipment recurrence. With all other routes fixed and load f on an arc, the marginal cost of routing demand d along it is

```text
d cₑ + Pₑ(f+d) − Pₑ(f).
```

This is nonnegative. A shortest path is optimal for one unsplit commodity given the remaining routes and the relaxed inventory model. The solver varies commodity order, removes one existing route at a time and accepts strict cost reductions. The unsplit assumption is confined to finding candidates. After reconstructing equipment and auxiliary columns it requires zero violation on the original model. The entire network refinement shares a budget of up to 10% of remaining time capped at 180 ms. The separate shared-link relaxation uses up to one sixth capped at 315 ms.

### Eliminate disconnected routes

The [route projection](../src/search/mip/ordered_routes.rs) checks disjoint exactly-one incoming assignments, conservation within each layer and a common order variable at each endpoint. A row −M x − pᵤ + pᵥ ≥ b with b > −M implies pᵥ > pᵤ when the arc is used. A selected cycle inside the assigned vertices would have to continue through the same layer at each vertex. Its order would strictly increase on returning to the starting point. Every nonempty customer subset must therefore have an exit. A directed minimum cut separates violated exits on a projection that uses the cheapest cost among parallel copies. The budget is at most 2.5% of remaining time capped at 40 ms.

On `neos-1456979`, the bound rose from 154 to 163 on both seeds. HiGHS reached 166 and 170. Neither native build produced an incumbent on this model in the final runs. The next challenge is to bring vehicle capacities and time windows into the projection without assuming that the cheapest arc copies can be combined into a feasible route.

### Account for work explicitly

On small dense integer models with a deadline and at least 24,000 allowed nodes, [neighborhood search](../src/search/mip/neighborhood.rs) now runs before the tree. The tree receives the actual time and nodes left after local search. Its local bound and cutoff are never applied globally. The revised lower bounds improved on both seeds for `gen-ip054` and `gen-ip002`. The objectives remained 6,852.67873462 and −4,771.464937, independently verified by [rational replay](capacity/final-witness.json).

The [equal-work comparison](capacity/prelimit.csv) exposed a separate accounting defect in both the baseline and the first integrated build. On `mas74` and `mas76` a restart reused the full node allowance and subsequently added the parent node, exceeding the limit by one. The [search engine](../src/search/mip.rs) now subtracts the root before restarting and shares a single node budget across lazy-cut rounds. A rejected solution is discarded if no time or nodes remain to solve the tightened problem. A zero node limit returns unknown without entering the tree.

## Independent checks

The [independent LP builder](capacity/check.py) reads the MPS separately with HiGHS. It checks the matrix blocks used in the two network instances, recovers all original flow columns and solves expanded formulations. It also replays the saved `n5-3` plan with Python integers on all 2,550 columns and 1,062 original rows. All flows in that candidate are integral despite the continuous flow domains.

| Instance | Merged lower bound, seed 0 | Delivered bound | Independent LP | What the LP includes |
|---|---:|---:|---:|---|
| n5-3 | 3,688.19 | 7,975.2810 | 7,975.2876 | Explicit flows, per-commodity capacities, projected cover family |
| n5-3 | 3,688.19 | 7,975.2810 | 7,984.5998 | All original rows plus links and a larger shore family |
| 50v-10 | 3,040.49 | 3,171.7755 | 3,171.9990 | All connected shores with at most three vertices |
| neos-1456979 | 154 | 163 | 163 | Original vehicle copies and SciPy minimum-cut separation |

The [largest reconstructed residual](capacity/expanded.json) was below 2 × 10⁻¹³. These are independent floating-point checks. The larger formulation shows that restoring shared capacity rows and adding more shores buys about nine further objective units on `n5-3`. Closing the rest of the distance to 8,105 needs a tighter formulation or tree search. For `50v-10`, fully solving this cut family leaves a substantial gap to the HiGHS MILP bounds of 3,231.48 and 3,223.15.

The [native oracle tests](../src/search/mip/oracles.rs) enumerate equipment plans, split flows and route assignments on small inputs, reject malformed models and exercise the budget limits. On [120 generated MILPs](capacity/final-exact.csv), both native builds matched all independently enumerated objectives and bounds within 10⁻⁶. SCIP had no consistency flags. HiGHS crossed the strict absolute tolerance by floating-point rounding on cases 38, 52 and 62, as in the baseline study. The [VIPR replay](capacity/final-proof.json) independently certified the exact optimum of 1,201,500 on `flugpl`. None of these checks constitutes an optimality certificate for every large model.

The release suite passed 269 tests and all three normally ignored campaigns. Strict Clippy, formatting, C ABI, Python CSR and IIS checks passed. A concurrent run missed the two-second vehicle-routing quality threshold on `X-n106-k14`. The full rerun passed with the same threshold after separating the other solver workloads. That sensitivity is a limitation of using short wall-clock tests as regression gates.

## What still regressed

The final paired panel recorded one weaker incumbent and four weaker lower bounds against the merged build. We repeated the losses one instance at a time with the build order reversed ([seed 0](capacity/standalone0.csv), [seed 1](capacity/standalone1.csv)). We also repeated `n5-3` to measure the route constructor. The isolated results are diagnostics. They do not replace the original scores.

| Instance and seed | Measure | Paired merged → revised | Isolated merged → revised |
|---|---|---:|---:|
| mas76, 0 | Objective | 40,005.05 → 40,515.58 | 40,005.05 → 40,005.05 |
| neos-3083819-nubu, 0 | Bound | 6,249,645 → 6,243,777 | 6,269,265 → 6,269,172 |
| qap10, 0 | Bound | 328 → 323 | 331 → 331 |
| mik-250-20-75-4, 1 | Bound | −54,146.51 → −54,170.65 | −54,098.22 → −54,098.22 |
| qap10, 1 | Bound | 327 → 322 | 331 → 330 |

Both isolated `n5-3` runs improved the objective from 9,360 to 8,325 and the lower bound from 3,992.93 to 7,975.28. The isolated MILP competition also shows how different short runs can be. HiGHS reached 9,273 on seed 1 in isolation, compared with 12,325 in the full run.

Two small bound losses persisted with the same nominal wall time. The revised solver completed 19,565 LP iterations on `neos-3083819-nubu` versus 20,365 in the merged build, and 9,632 on `qap10` versus 9,760. Both pairs had equal node counts. This is consistent with a difference in how much of the last LP completed. It does not establish the cause.

The [fixed-node campaign](capacity/final-matched.csv) covered all 12 distinct instance and seed pairs that lost either comparison in the initial, intermediate or final general panels. With the wall clock removed and equal actual node counts, **all 12 objectives tied and lower bounds improved twice and tied ten times**. The two isolated bound losses above disappeared. In particular, both builds reached 6,299,864 after 25,850 LP iterations on `neos-3083819-nubu` and 333 after 24,000 LP iterations on each `qap10` seed. The revised solver honored all 12 requested limits. Where the baseline exceeded its allowance, the extra comparison used the baseline's observed count. Fixed work is useful for identifying search changes. A time-limited deployment can still see the losses in the table.

On [four perturbations of the dense costs](capacity/jitter.csv), every objective tied and all four bounds improved against `903f6fb`. The older `adfe038` build still had slightly stronger bounds by 0.12 to 0.57 objective units on those perturbations. It also lacked the repair that recovered both original dense incumbents. The remaining tradeoff is how much work to spend on primal repair when it is unlikely to change the objective.

All 37 vendor quality cases passed. The next general MILP experiment should target `neos-3024952-loue`, which accounts for the largest remaining normalized bound deficit on both seeds. Its many two-variable difference inequalities suggest measuring whether aggregation along chains can strengthen the initial relaxation. Another priority is preserving the strongest valid intermediate LP certificate when an iteration batch runs out of time. Progress should be checked with both elapsed-time and fixed-work comparisons.
