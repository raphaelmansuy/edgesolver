# 79 · Three recovered MILP incumbents, one proof of optimality and a transfer test

[Previous report](78-elasticity-and-site-prices.md) · [Reproduction](transfer79/README.md) · [Final comparison](transfer79/shipping.txt) · [Hard deadline trials](transfer79/strict.csv)

**Decision.** Keep the three structural methods, the bound-card parser fix and the proof replays. Generalization remains the main weakness. On the seven misses from experiment 78 the final build recovered three solutions. On seven untouched families it recovered zero additional solutions. In a ten-second test on the old misses, EdgeSolver and HiGHS each found three incumbents on completely disjoint sets of models. Complementary strengths explain more of the evidence than a ranking does.

## Start from the contradiction

An exact-one choice can represent a color, a start time or an operating region. A solver can move one bit cheaply, but that move typically violates the defining equation. Preserve the equation and ask what information must cross the boundary of each choice. The smallest useful boundary differs by model. The implementation uses the [existing proposal interface](../src/search/mip/construction.rs), checks matrix structure and reconstructs coordinates in the original model. Unsupported shapes fall back to existing search.

| TRIZ principle | Conflict | Experiment and acceptance test |
|---|---|---|
| Segmentation and symmetry | A global palette couples many small blocks. Enumerating label permutations wastes search. | Pass one color through an articulation, rename labels and prove the minimum separately. Check all 1,024 graphs on five vertices. |
| Taking out and feedback | Time-indexed feasibility is global, yet most of the load stays unchanged on a move. | Move entire jobs. Update the exposed interval ends. Price congestion separately and replay the partition with integer arithmetic. |
| Separation by function | Tree flow is easy to construct. Real flows may split. | Restrict only the primal search. Prove a lower bound using conservation on the full network. |
| Local quality | Refining every pressure level increases memory and can change which topology wins. | Spend common downstream slack on the selected edges. Compare four grids before and after adjustment. |
| Preliminary action | A nominal two-second solve can miss a process deadline. | Reserve 350 ms for startup, cleanup and output. Kill late processes and count failures. Test five seeds in rotating order. |

The first four tests concern mathematical structure. The last concerns delivery. A time reserve for an experiment does not change the solver's default deadline handling.

## 1. The cost of a shared color

[Implementation](../src/search/mip/construction/coloring.rs) · [Obstruction checker](transfer79/bounds79.py)

After verifying the same packing families under every paid label, project each exact-one group to a vertex. Two groups sharing a packing row conflict. Every valid assignment gives a proper coloring. For any two blocks meeting at one vertex, a permutation of the child's palette makes that vertex agree without changing any internal conflict. Thus the maximum block chromatic number is a lower bound and is attainable for the projected graph. Extra original restrictions must still pass the primal check.

Iterative low-link traversal avoids recursion on the full graph. Inside blocks of at most 96 vertices, choose the smallest available domain with degree as a tiebreaker. Branch once on a previously unused color. A timeout discards the attempted proof. The unit test compares both price and reconstructed row feasibility against exhaustive search, including isolated vertices and disconnected graphs.

For chromaticindex1024-7, 73,728 binary columns describe 18,431 choices among four labels plus the four activation bits. A 17-edge fragment on twelve original endpoints independently rules out three colors. Ten endpoints use every color. Parity forces the two degree-two endpoints to miss the same color. Complete the missing edge. A three-color solution would decompose the resulting cubic graph into three disjoint perfect matchings. All eight perfect matchings intersect pairwise. The checked cost-four assignment therefore proves optimality. All seven final runs, including three simultaneous row and column permutations, returned 4 in 0.155–0.205 s of CLI time.

## 2. Scheduling as rectangular loads

[Construction](../src/search/mip/construction/cumulative.rs) · [Prices](../src/search/mip/construction/cumulative/price.rs) · [Certificate](transfer79/schedule.json.gz) · [Replay](transfer79/schedule.py)

Summing successive inventory equations turns each pair of opposite coefficients into a rectangular pulse of height w and duration d. A shift by Δ modifies only 2 min(|Δ|, d) entries. The search accepts moves according to the change in integrated excess plus weighted delay, with repeated cooling and restarts from the best feasible plan. A low penalty alone never qualifies a point. The accumulator uses 64 bits because the integrated load across a long horizon can exceed the 32-bit range even when every slot fits.

For any nonnegative integer time prices p, scale S = 100,000, capacity C and current allowed intervals I, every feasible plan has total cost at least

    [Σ_j min_{s in I_j} (S(s − release_j) + w_j Σ_{s ≤ t < s+d_j} p_t) − C Σ_t p_t] / S.

The inequality follows by adding the nonpositive priced excess to a feasible cost and minimizing each job independently. Delay variables can be continuous. The sum of integer start delays is itself an integral lower bound on the actual cost, so rounding the displayed floor upward is valid. For starts in [a,b], mandatory occupancy is [b,a+d). Remove a job's own mandatory demand when screening its options. Split a start interval where price iterations disagree most, weighting variance by squared demand. Floating steps influence which prices are tried. Only integer expressions support the bound.

[Fixed proposal counts](transfer79/stages.csv) gave costs 400/412/419 at 200,000 moves, 377/391/392 at two million, 362/391/374 at five million and 351/375/373 at twenty million for seeds 0/1/2. The plateau for seed 1 argues for coordinated moves. The production two-second tests reached 354/391/373. With ten seconds seed 0 reached the reference 351. The independent replay covers 12,129 nodes, including 5,757 priced leaves, proving 293. **The 58-unit gap remains.** The parent reached 294.43 without an incumbent at ten seconds. HiGHS and SCIP reached 304 and 303.88. The schedule proof strengthens the short-run parent floor of 283.50 but gives up some longer-run dual progress.

## 3. Conservation of hydraulic work

[Construction](../src/search/mip/construction/hydraulic.rs) · [Bound](../src/search/mip/construction/hydraulic/energy.rs) · [Independent exact arithmetic](transfer79/bounds79.py)

For a rooted tree serving equal demands, each branch carries demand times its descendant count. Slice each triangular pump patch at that flow and intersect the resulting segment with the speed envelope. A subset dynamic program partitions downstream destinations into branches and propagates discretized available pressure. Reconstruct true heads, then reduce pump gain by up to the minimum slack over the entire downstream subtree. Evaluate the original rows.

| Pressure step | Before adjustment | After adjustment |
|---:|---:|---:|
| 1 | 37,831.8981 | 37,412.6046 |
| 0.5 | 37,579.7221 | 37,412.6046 |
| 0.25 | 37,453.6340 | 37,412.6046 |
| 0.2 | 37,529.2868 | 37,412.6046 |

The production search tries steps 1 and 0.25. The smaller step 0.2 illustrates the risk of assuming monotone improvement on nonnested grids. Final cost 37,412.60459853 is within 0.000011 of the catalog reference. Maximum original residual in the polished probe was 2.85 × 10⁻¹⁴ or less.

For the bound, an active triangle has nonnegative weights λ summing to one. Let F, G and K denote vertex flows, gains and costs including installation. Multiplying K·λ by Σλ gives a quadratic. If for every pair of vertices

    K_i + K_j ≥ ρ (F_i G_j + F_j G_i),

then cost is at least ρ times flow times gain on the entire triangle. Check the support gates, flow links, installation implication and unique charge ownership. An inactive pump has zero gain. Multiply the open-pipe head inequality by its nonnegative flow and sum. Friction can only increase the required work. The head terms telescope by mass balance and every sink head is at least the source head. Shortest elevation rises give a potential whose difference is at most each arc's rise. Applying balance again gives a lower bound valid for **split flows**. Each sink also needs a paid inlet.

The independent checker uses rational arithmetic on the parsed binary64 data. Minimum work is 350.7, the common rate is 64.4518884 and inlets cost at least 2,850. The resulting lower bound is **25,453.27726116**. Production rounds terms conservatively. Relaxing a head link or removing integrality on a triangle selector in the probe disables the proof. At ten seconds the parent reached 9,284.01, HiGHS 11,592.47 and SCIP 8,830.11. The remaining gap relative to the incumbent is 31.97%. A tree alone cannot certify optimality.

## 4. What transferred

[Final rows](transfer79/shipping.csv) · [Comparison rows](transfer79/peers.csv) · [Initial run](transfer79/summary.txt) · [Final run](transfer79/shipping.txt)

The two-second panel combines 32 previously studied models with eight additional families. All 40 count in the table, including the failed parent parse. One seed per model, two worker processes per batch and four requested threads per external solver. EdgeSolver's time includes CLI startup. Peer timers start after loading. The builds ran in separate batches on a shared machine, with other verification or diagnostic work overlapping portions of the runs. This is a short-budget quality comparison. It cannot establish equal-resource speed leadership.

| Solver | Feasible points | Reported optimal with reference agreement | Finite bounds | Primal within 1% | Dual within 1% | Solve time over 2.2 s |
|---|---:|---:|---:|---:|---:|---:|
| Final EdgeSolver | 32 | 10 | 40 | 15 | 15 | 3 |
| Parent d670e44 | 28 | 9 | 39 | 12 | 14 | 2 |
| HiGHS 1.16.1 | 23 | 0 | 34 | 2 | 5 | 6 |
| SCIP 10.0.2 | 19 | 0 | 29 | 1 | 4 | 2 |

Distances use the absolute difference divided by max(1, absolute reference). HiGHS reported native optimal status on nu25-pr12 at 53,905 against 53,900. Its stopping tolerance permits that gap. The archive preserves the raw status and the comparison counts it as a gap stop. The original-space checker accepts every reported point. It tests generic bounds against upper limits. Independent mathematical proof in this experiment covers the three new floors only.

The [parser](../src/mps.rs) now accepts unambiguous named BOUNDS records with canonical numeric padding on FR, MI, PL and BV cards. Wrong padding is rejected. The parent exited on leo2, so we inspected the input before the freeze of the implementation. The final build found a valid point at 1,070,486,463.04 against a reference of 404,077,441.12. Count this as restored coverage. On the **seven untouched models** EdgeSolver and its parent tied on every comparable result, with 3/7 incumbents each, versus 4/7 for each peer. No EdgeSolver incumbent there came within 10% of reference. This is the strongest reason to resist extrapolating the headline numbers.

Against HiGHS the final build won/tied/lost 19/1/2 comparable primals and 18/7/9 comparable duals. Edge alone had ten additional points and HiGHS alone had one. Against SCIP the analogous counts were 14/2/2 and 18/5/6 with fourteen Edge-only and one SCIP-only point. At ten seconds HiGHS found points on traininstance2, satellites2-60-fs and sing44. SCIP found one on sing44. EdgeSolver missed all three and dano3_3.

### Timing, regression checks and evidence

* Only 11/40 final two-second calls fit in two seconds of total harness wall time including point checks and storage. A separate [hard process cutoff](transfer79/strict79.py) covered three new targets plus two controls from experiment 78. With 1.65 seconds requested internally, all 25 returned valid points within two seconds including CLI I/O. The slowest took 1.7481 s. The graph and both controls returned optimal status on all five seeds. These selected results cannot establish deadline compliance on the full panel.
* The first build had six comparable primal and three dual losses against the parent. [Four alternating pairs per model](transfer79/retests.txt) left worse medians on cost266-UUE, uct-subprob, blp-ic98 and rocII-5-11. We widened the scheduling accumulator and repeated the full candidate batch. The final two-second panel still had five primal losses (cost266-UUE, uct-subprob, nu25-pr12, rocI-4-11, atlanta-ip) and one dual loss (blp-ic98). Changes in short runs cannot be attributed to the accumulator.
* An uncapped two-node diagnostic exceeded a minute on uct-subprob and was stopped. [Sixteen capped diagnostics](transfer79/work.csv) used five seconds, 24 nodes for cost266-UUE and two for the others, alternating parent/candidate/candidate/parent. All four lower bounds matched across builds. LP iterations, repair moves and objective matched on cost266-UUE and uct-subprob. The other two had different iteration counts. On blp-ic98 the parent reached 4,765.99 and 4,859.25, the candidate 4,863.01 and 4,859.25. This loss remains unresolved. Equal node counts alone do not control effort.
* The [replay scripts](transfer79/README.md) checked **273 assignments from 444 distinct calls** across the initial, final, peer, repeat and strict batches. Each of the 183 shared parent and peer calls is counted once. The 16 in-process diagnostics expose counters and residuals without exporting vectors and are excluded. Release tests passed 346 with three ignored. Rust formatting, Clippy with warnings denied and Python formatting and lint passed.

## Next experiments in order

1. **Make the incumbent and bound compete for time.** For scheduling, retain the strongest valid bound from generic LP and interval prices. Use the price trajectory to select jobs for a small exact repair around congested slots. Compare at equal move counts and hard deadlines. Require a floor of at least 304 on csched007 while retaining a feasible plan across all five seeds. Measure time to first incumbent and the integral of the remaining gap, so late wins cannot hide a slow start.
2. **Price the discontinuity in the water model.** One global work rate discards fixed purchase costs and differences in pump efficiency. For each arc derive a family of verified inequalities K ≥ ρ qG + α q + β z on every operating patch, accounting separately for the off state. Couple the linear terms through a capacitated flow relaxation. Reject any improvement lacking independently replayable coefficient checks. First target a 10% stronger floor on the full split-flow formulation.
3. **Test transfer before adding another recognizer.** Extract exact-one components with arbitrary shared sparse rows. Use the very same residual vector for a multi-choice repair and for nonnegative prices on shared inequalities. Start on the four unresolved misses. Freeze new families before implementation and report failures as well as wins. Require higher unseen coverage and no new invalid bounds.
4. **Separate arithmetic throughput from decision quality.** Instrument refactorizations, moves, touched slots, memory traffic and output latency. Batch independent price-vector evaluations on contiguous CPU arrays first. GPU exploration earns a trial only if measured batching savings exceed transfer and synchronization time. Keep certificate replay independent. No GPU speedup was measured here.
