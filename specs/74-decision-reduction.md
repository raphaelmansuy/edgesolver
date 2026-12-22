# Which decisions actually require search?

[Previous assessment](73-paths-and-covers.md) · [Reproduce the campaign](circuits74/README.md) · [EdgeSolver](circuits74/edge.csv) · [Frozen parent](circuits74/base.csv) · [HiGHS](circuits74/highs.csv) · [SCIP](circuits74/scip.csv)

## Starting hypothesis and decision

Five models had no incumbent in the previous assessment. Before adjusting branching scores or spending more time in the relaxation, ask which variables represent free choices. If a few choices force thousands of others, the cost of repeatedly solving the full relaxation may exceed the cost of complete enumeration. The useful measure is the number of reachable states times the work per state, including reconstruction and verification.

We chose three experiments with a way to disprove each claim. The acceptance criteria were a feasible original-model assignment, an independently checked matching bound, and survival under joint row and column shuffles. Each implementation recognizes matrix structure and runs inside the [normal MILP dispatcher](../src/search/mip.rs). There are no benchmark names, stored solutions or solver dependencies in the Rust search. The special search receives up to two thirds of the remaining requested time. Incomplete results can contribute a candidate or a valid relaxation bound to the generic search.

| Failure mechanism | TRIZ principle | Mathematical transformation | What could invalidate it |
|---|---|---|---|
| Thousands of continuous variables conceal few choices | Take out dependent parts | Compile guarded equalities into an acyclic circuit | Missing opposite inequality, unresolved cycle or partial enumeration |
| Searching routes duplicates work across demands | Move to the containing system | Price the paid network before routing commodities | Treating a failed routing heuristic as a proof |
| Searching signs and magnitudes together is expensive | Separate properties and stages | Price nonzero supports first, then assign signs | Missing product facet, missing zero guard or double-counted costs |

## Results

On the same 12 development models at ten seconds, the new build produced **10 incumbents and three optima**. The parent produced seven incumbents and no optima. The three gains concentrate in the targeted families. Two scheduling models still have no feasible assignment.

| Model | Parent bound, no incumbent | New primal and bound¹ | New CLI seconds | HiGHS primal / bound | SCIP primal / bound |
|---|---:|---:|---:|---:|---:|
| istanbul-no-cutoff | 46.352 | 204.08174924 | 0.318 | 207.830 / 70.428 | 257.261 / 100.681 |
| rococoC11-011100 | 12,517 | 20,889 | 0.156 | 30,199 / 14,897 | 23,556 / 14,931.22 |
| fastxgemm-n2r6s0t2 | 27 | 230 | 0.052 | 527 / 27.017 | 833.85 / 27 |

¹ The two integers match exactly. The circuit has a numerical gap below 2×10⁻¹¹ and a separate rational proof. All three also closed under a two-second allowance and on [nine joint permutations](circuits74/shuffle.csv). These repetitions test representation sensitivity. They add no independent problem families.

| Ten-second metric | New | Parent | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Feasible points | 10 | 7 | 10 | 9 |
| Reported optima | 3 | 0 | 1 | 0 |
| Finite bounds | 12 | 12 | 11 | 10 |
| Primals within 5% of reference | 6 | 3 | 3 | 0 |
| Bounds within 5% of reference | 7 | 4 | 5 | 4 |

| Ten-second paired comparison | Better | Tied | Worse | New only | Other only | Neither |
|---|---:|---:|---:|---:|---:|---:|
| Primal vs parent | 0 | 7 | 0 | 3 | 0 | 2 |
| Bound vs parent | 3 | 6 | 3 | 0 | 0 | 0 |
| Primal vs HiGHS | 6 | 0 | 3 | 1 | 1 | 1 |
| Bound vs HiGHS | 4 | 2 | 5 | 1 | 0 | 0 |
| Primal vs SCIP | 7 | 1 | 1 | 1 | 0 | 2 |
| Bound vs SCIP | 4 | 1 | 5 | 2 | 0 | 0 |

## How the proofs work

### 1. Budgeted affine circuits

[The compiler](../src/search/mip/construction/circuit.rs) matches pairs of opposite inequalities. One switch value selects a weighted sum, the other copies a value. A topological pass groups each gate by its last required decision. A change late in the search reuses earlier outputs. This is the same locality property that makes a circuit simulator efficient.

On the Istanbul model, the budget admits 98,947 of 2³⁰ masks. For each one, directed rounding encloses gate outputs. Pricing the remaining triangular equalities backwards gives a linear objective on those outputs. The implementation keeps the residual coefficients, so inaccurate prices only weaken the bound. The minimum over the entire enumeration is valid. Candidate evaluation uses ordinary arithmetic and checks all original rows.

The [independent verifier](circuits74/istanbul.py) interprets each chain as a cumulative distribution. For increasing costs, the expected cost is the last cost minus the sum of adjacent cost differences times prefix probabilities. Rounding the probabilities up in fixed-point arithmetic therefore gives lower bounds. The best mask was re-evaluated with exact fractions and checked against all 20,346 constraints. Its objective is **622808072636298521 / 3051757812500000**. All other masks cost at least 207.0591492. The historical panel reference of 204.08170701 is lower by about 0.00004223. We retain that reference for historical comparisons and use the exact value to check the new result. The cause of the discrepancy is unconfirmed.

[Eight fresh synthetic circuits](circuits74/new.csv) varied wiring, switch costs, capacities and objective weights. All eight matched separate exhaustive rational evaluations. Using interval midpoints for primal witnesses initially produced a tiny positive number on a zero-cost optimum. Recomputing the witness at round-to-nearest restored exact zero and eliminated measured violations on all eight.

### 2. Fixed-charge topology

[The network recognizer](../src/search/mip/construction/hop_design.rs) identifies equal activation switches, two directional capacities per link, and vertex identities shared by all commodities. Connecting every pair of terminals requires at least a spanning tree. Kruskal's algorithm on contracted components gives a completion bound. For a four-hop limit, each pair's two-hop neighborhoods must intersect. If removing a link disconnects the graph, all separated demand must use it. Overload on that bridge is conclusive. Overload on one chosen route through a cycle is inconclusive.

The implementation tries designs up to one sixth above the minimum spanning tree price, a work limit for this first search. It includes cyclic designs and keeps the best surviving relaxation price even when reconstruction fails. A tighter incumbent can reduce the ceiling. A timeout retains the spanning-tree bound. A completed search accounts for more expensive designs using integer fees.

The [separate checker](circuits74/rococo.py) reconstructs the traffic from the raw matrix. A [Prim traversal](circuits74/check_network.cpp) enumerates all 1,261,609 connected networks cheaper than 20,889, including additional unused chords. The directional capacity cut inequalities alone reject every one. The production solver constructed a feasible network at 20,889. This also suggests a future improvement for larger networks — cache separating cuts before building full topologies.

### 3. Signed products

For a pair of bits whose sum is at most one, their difference is ternary. Modulo two, its sign disappears. A cubic product becomes the AND of its support bits. Each odd mismatch in the sum of products forces at least one unit of residual. The [production method](../src/search/mip/construction/ternary.rs) checks both zero guards and all eight signed product facets before relying on this property.

A stochastic prototype found 230 by accepting occasional uphill moves while reducing temperature. That supplied no matching lower bound. The final method evaluates all 16,777,216 supports with a subset transform. A 64-bit word represents 64 equations. Splitting the transform into 4,096-word blocks keeps its working array at 32 KiB, versus 128 MiB for a full table. This is a storage calculation. No cache-hit, GPU or energy claim is implied. Only the sign reconstructions count as search nodes. The method caps the retained best supports at 128 and never uses that truncation to infer a bound.

The [independent checker](circuits74/products.py) tabulates all local sign cases, then counts mismatches over bit-parallel truth tables. Fewer than nine active pairs violate the magnitude requirement. Nine pairs force at least three odd errors, costing at least 27 + 300. Ten or more force at least two, costing at least 30 + 200. A fully reconstructed point attains 230.

## Latency, repeatability and verification

At two seconds the incumbent / optimum counts were 10 / 3 for EdgeSolver, 7 / 0 for its parent, 10 / 0 for HiGHS and 8 / 0 for SCIP. No EdgeSolver run on the two- or ten-second panel exceeded the requested limit by more than 10%. This observation does not extend to very short requests.

The [sequential sweep](circuits74/limits.csv) used independent invocations with allowances of 50, 100, 250, 500 and 1,000 ms. Entries are the smallest tested allowance that returned the result, with measured CLI wall time in parentheses. These are sampled outcomes, not internal times to first discovery.

| Model | First feasible, ms | First optimal, ms |
|---|---:|---:|
| istanbul-no-cutoff | 50 (114) | 500 (319) |
| rococoC11-011100 | 50 (74) | 250 (141) |
| fastxgemm-n2r6s0t2 | 100 (49) | 100 (49) |
| lectsched-5-obj | None | None |
| academictimetablesmall | None | None |

A 50 ms request on academictimetablesmall took 483 ms. The deadline is cooperative. File loading, startup and work between deadline checks matter at this scale. The machine was shared with development work during parts of this campaign. The [measurement protocol](circuits74/README.md) also times the peer solvers after file loading. These experiments measure outcomes under requested limits, with one seed. They cannot establish hardware speedups or population-wide rankings.

Three ten-second lower bounds fell against the parent. The [follow-up](circuits74/alternating.csv) ran three models concurrently in each of four batches, alternating build order to reduce time drift. All repeat incumbents were unchanged. Higher bounds are better here.

| Model | Main parent → new | Repeat parent | Repeat new | Repeat new | Repeat parent |
|---|---:|---:|---:|---:|---:|
| beasleyC3 | 641 → 640 | 640 | 640 | 640 | 640 |
| trento1 | 5,181,770.844 → 5,181,734.091 | 5,181,770.844 | 5,181,762.848 | 5,181,762.848 | 5,181,770.844 |
| mzzv11 | −26,219 → −26,227 | −26,227 | −26,227 | −26,214 | −26,227 |

Only trento1 repeated the decline in both comparisons. The size changed and the cause remains unresolved. The other two results are sensitive to run conditions. Two repeats do not establish equivalence.

[Independent replay](circuits74/verify74.py) checked **114 assignments across 150 calls** using SCIP and a second matrix evaluation in NumPy. The counts include all builds, peers, permutations, synthetic inputs, budget sweeps and repeats. The three new optima and the eight synthetic cases have independent mathematical checks. The remaining bounds were checked for contradictions with known feasible values where available. Those checks cannot certify arbitrary branch-and-bound conclusions. The release test suite passed 331 tests with three ignored. Formatting, Clippy with warnings denied, and Ruff passed.

## Next experiments in priority order

1. **Separate time from work on trento1.** Run the parent and candidate on one idle worker with identical iteration caps. Record elapsed time, pricing iterations and the best conservative bound after each block. Then repeat ten paired wall-clock trials with randomized order at two and ten seconds. Carry the strongest verified bound through restarts. Require identical fixed-work bounds, no median bound loss and no lost incumbent on either the original or the redundant-row deletion.
2. **Recover the two missing schedules.** In lectsched-5-obj, more than 18,000 binary variables sit among 21,805 columns with repeated 1,320 and 120 disjunction coefficients. Test whether time assignments determine their order bits. Propagate earliest and latest times and use a resource calendar to price conflicts. Reconstruct the bits and replay every original row. In academictimetablesmall, 28,926 binaries meet 11,200 rows with lower side −1 and 8,945 rows with upper side 1. Group choices by identical conflict neighborhoods where costs and side constraints permit. Repair a conflict by exchanging a chain of choices. Require a checked point by two seconds on the original and three permutations of each. Report absolute errors at a zero reference.
3. **Close the shared bound losses.** The same five models lose to both peers at ten seconds. In addition to trento1 and lectsched-5-obj, test clique and cover inequalities on beasleyC3, and resource-based pricing on uct-subprob and comp21-2idx. Start with comp21-2idx, where the solver returned 619 / 2 and HiGHS returned 121 / 42. Record the gain per millisecond for each cut family and independently evaluate the prices on original columns. Reject a change that loses an incumbent, weakens the median bound or fails a proof check.
4. **Test transfer before claiming leadership.** Freeze code and a family-disjoint, previously unseen panel before running it. Compare all solvers under equal process and thread budgets. Publish per-instance results, missing outputs, primal and dual gap integrals, and shifted geometric means over paired runs. Separate detection overhead on unrelated models from gains on recognized ones. For GPU work, benchmark batches of independent support blocks including dispatch, transfers and reconstruction. Only add a device path if end-to-end time beats the CPU at a batch size that actually occurs.

This iteration demonstrates that three seemingly large searches admit small exact reductions. It leaves general MILP competitiveness open. A transferable gain requires the next holdout and an explanation for the remaining regressions.
