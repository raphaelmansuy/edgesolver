# 13 · Job-shop search and optimality proofs

19 December 2026 · [Execution contract](03-engine.md) · [Earlier benchmark](12-published.md#job-shop-scheduling) · [Summary CSV](shop/summary.csv) · [Schedule search](../src/search/shop.rs) · [Proof search](../src/search/shop/proof.rs)

This is the pre-learning benchmark. [Spec 14](14-learning.md) updates the proof engine, scheduling policy in J5 and all 11 open cases. To restore this version, reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch), then the [industrial delta](dense/changes.patch), then the [bottleneck delta](bottleneck/changes.patch), then the [wide scheduling delta](wide/changes.patch), then the [learning delta](learning/changes.patch) in a scratch copy. [Spec 16](16-wide.md) supersedes the historical limits in J1 and J2.

## Results on all 53 instances

Under the same one-second request and seed 1, the single-worker Rust solver raised the number of proven optima from **15 to 37**. Four workers raised it to **41**, including every case with a closed bound in the published Hexaly column. Kortral found another six optimal schedules for which it could only report Feasible. The comparison covers all three Fisher–Thompson, 40 Lawrence and ten Applegate–Cook files in the pinned Hexaly archive.

| Run | Mean excess over optimum | Mean lower bound shortfall | Optimal schedules | Closed bounds |
|---|---:|---:|---:|---:|
| [Prior Kortral, one CPU worker, 1 s](published/comparison.csv) | 1.580% | unrecorded | 25 | 15 |
| [Published Hexaly 14, up to 600 s](https://github.com/fjyuraszeck/CP-Benchmark) | 0.377% | 2.181% | 38 | 28 |
| [Kortral, one worker, 1 s](shop/seed-1.csv) | 0.168% | 0.870% | 43 | 37 |
| [Kortral, four workers, 1 s](shop/seed-1.csv) | 0.063% | 0.454% | 47 | 41 |
| [Kortral, four workers, 5 s](shop/five.csv) | 0.047% | 0.266% | 49 | 42 |

For each minimization instance with reference optimum O, verified makespan U and certified bound L, average 100 × (U − O) / O and 100 × (O − L) / O separately. An objective hit requires U = O. A proof requires U = L. A missing timeout proof is never inferred from the reference. All primary rows use seed 1 for Kortral. The four-worker one-second run improved 28 earlier Kortral schedules and tied 25. Against the published Hexaly objectives it won 15, tied 36 and lost two, LA22 and ORB01. FT10 illustrates the difference between quality and proof. A single worker found 930 and certified 925. Four workers closed at 930. The published pair was 930 and 858.

[The 2026 paper](https://www.mdpi.com/2227-7390/14/12/2179) ran Hexaly 14.0 on an i7-10750H with all threads and up to 600 seconds. Kortral ran on an M4 Max, 16 CPU cores, 128 GB RAM, release Rust 1.95.0. This is an objective and bound comparison on 53 of the 332 study cases. The different machines, budgets and releases preclude a speed ratio or a claim about Hexaly 15. The corpus was also used during tuning. Generalization to other shops remains unmeasured.

### Sensitivity to search and time

The [first](shop/seed-1.csv), [second](shop/seed-2.csv) and [third](shop/seed-3.csv) one-second runs each contain both worker counts. Over 159 solves per configuration, the mean gap fell from 0.184% to 0.082% with four workers. Hits rose from 125 to 138 and proofs from 110 to 124. Single-worker proof counts ranged from 34 to 39. Four-worker counts ranged from 41 to 42. Timed parallel runs can vary at fixed seed. Four workers consume additional CPU time. Every measured solve includes end-of-search verification and map construction. Setup, model output, witness checking and process launch are outside the solve clock. Deadlines are cooperative.

At five seconds the [saved orders](shop/orders.json) matched the published makespan in 38 cases and improved it in 15. The Kortral lower bound was stronger on 20 cases and equal on 33. The four remaining makespan misses are below. Seven other instances reached their optimum without a closed proof, LA24, LA25, LA36, LA38, ORB01, ORB03 and ORB06. ORB06 is one unit from closure at [1009, 1010]. LA27 already has a tight lower bound. For LA29, both the search and proof need work.

| Five-second case | Kortral lower bound | Known optimum | Kortral makespan | Published Hexaly makespan |
|---|---:|---:|---:|---:|
| LA21 | 1033 | 1046 | 1047 | 1058 |
| LA27 | 1235 | 1235 | 1237 | 1249 |
| LA29 | 1119 | 1152 | 1171 | 1181 |
| LA40 | 1205 | 1222 | 1229 | 1242 |

## J1 · Recognition and arithmetic

The specialized search requires a single minimization of the maximum of every job terminal, full machine permutations with every adjacent non-overlap constraint, fixed integer durations, chain precedences, zero earliest starts and endpoint domains covering the sum of durations. The backward traversal must cover each operation exactly once. Each operation must belong to exactly one machine. Added unsupported constraints, nonterminal objectives, hints or initial values prevent specialization. The original evaluator validates every published incumbent. ORB07 includes a zero-duration terminal. A separate missing-duration sentinel allows this case. At equal starts the proof witness orders zero-duration terminals first. Internal zero-duration operations remain outside the recognizer.

All recognized durations fit the checked horizon below u32::MAX. For exact branching the sum may be at most floor(u32::MAX / 4), each machine may hold at most 32 tasks and the shop at most 1,024 operations. This permits bounded integer arithmetic and machine-local u32 masks. The DFS stores at most 2²⁰ saved windows (16 MiB of live window data per proof worker). Resource limits, time, interruption and excessive propagation work terminate an unfinished decision without raising its bound. Larger shops can retain a certified initial bound and schedule search.

## J2 · A bound from machine capacity

Let p be an operation's processing time, r the sum of preceding job work and q the sum of following job work. An operation cannot start before r and must finish at least q before the makespan. For any operation subset S on one machine,

    Cmax ≥ min(r in S) + sum(p in S) + min(q in S).

For every tail threshold Q, scan operations in decreasing release order, adding durations only for q ≥ Q. Each prefix gives a valid cut. The scan includes the full intersection for every distinct threshold pair. It costs O(k²) time for a machine with k tasks and O(k) scratch space. For k > 128 skip this refinement. Always keep maximum job length and maximum machine load. On a two-machine flow shop with jobs (1,1), (1,1), (2,2), the load gives 4 and the cut gives 5. The exact optimum is 6. This example drives a [threshold and interruption regression](../tests/cache.rs).

## J3 · Proving a cap impossible

Test whether any schedule has Cmax ≤ H for integer H below the incumbent. The initial job heads and tails are necessary bounds. Subsequent updates can only increase them within that decision.

1. If rᵢ + pᵢ + pⱼ + qⱼ > H, machine order i before j is impossible. Enforce the reverse. Reject a node when neither direction fits. Keep forced orders as predecessor and successor bit masks.
2. For the predecessors that must finish before j, scan by increasing r with completion = max(completion, r) + p. This yields the earliest completion on a dedicated machine ignoring intervening work. Use it to raise rⱼ. Run the symmetric computation in reverse time.
3. For each deadline D = H − Q, let Ω contain all tasks due by D on the machine. A release cut exceeding D for Ω rejects the node. If adding an outside operation j overloads D, j must follow **every** member of Ω. Otherwise j would finish before one of those members and the whole enlarged set would have to fit by D. Raise rⱼ to the earliest completion of Ω and record the forced arcs. Apply the same reasoning to tails. See [Vilím on unary resource filtering](https://vilim.eu/petr/nlogn.pdf). Here small, contiguous quadratic scans implement the filters.
4. A changed head or tail propagates directly along the job chain. Only affected machines return to the work queue. At a fixed point choose a machine overlap in the earliest-start schedule, ranking pairs by the product of their two order slacks plus one per factor. A reverse variant uses latest starts. Explore both orders with explicit saved states. If no overlap remains, rebuild the permutation and evaluate its longest paths. All feasible schedules must respect at least one child order. Exhausting both children therefore rules out their parent.

Only a completed negative decision raises the global lower bound to H + 1. A successful decision contributes a fully verified schedule. A partial tree contributes neither a proof nor its local bounds. The proof is internal search evidence. The exported machine orders independently certify feasibility and cost. Rechecking optimality requires replaying a bound computation or using a separate solver.

## J4 · Incremental schedule search

A schedule stores fixed job links, mutable machine links, earliest completions and reverse longest paths including each operation. A complete topological pass initializes both directions. Dispatch first prefers more remaining work within a machine conflict set. Subsequent starts mix randomized dispatch, restarts from the worker's best permutation and, during parallel timed runs, another worker's verified order.

A maximal run of tight machine arcs on a sampled critical path forms a block. Some starts try adjacent pairs at its boundaries. Others also move a boundary operation into the block or move an interior operation out to a boundary. The neighborhood draws on [Nowicki and Smutnicki](https://doi.org/10.1287/mnsc.42.6.797) and [Zhang et al.](https://doi.org/10.1016/j.cor.2005.12.002). Recently removed machine links are temporarily forbidden unless the estimated score beats the local incumbent.

Moving x later through y could introduce a cycle if x's job successor already reaches a crossed operation. Such a path would give that successor a reverse length at least as large as y's. The strict reverse-length test excludes it. Moving earlier uses the symmetric completion test. These sufficient tests can skip legal moves. They never prune the proof tree.

Rank a candidate by scanning the reordered segment with cached incoming completions and outgoing tails. This costs O(segment length), O(1) for an adjacent swap. The estimate omits bypass paths and is used only for ranking. A chosen insertion changes at most three machine links. Seed those endpoints in each direction, recompute labels and wake neighbors only on a change. A queue membership bit suppresses duplicate pending entries. Reconverging paths can require several visits. The cost is proportional to processed labels, with no constant-time claim for an accepted insertion. The `incremental_nodes` counter records those visits. Full expression evaluation checks improvements before sharing.

## J5 · Parallelism, deadlines and reporting

[Worker setup and reduction](../src/search.rs) share the immutable model, split the probe and start budgets and keep local schedule state. In a timed portfolio workers share a rising lower bound and a falling upper bound through atomic integers. They stop when the two meet. A mutex protects copying a better verified order and reading a restart. There is no mutex on trial moves. A worker keeps its own verified incumbent even if another worker closes the bound. Final reduction selects the lowest feasible cost and highest certified lower bound across all workers. Any inconsistency or full-evaluation mismatch is an error. With no time limit workers use private exchanges and reduce in deterministic worker order.

The first proof pass starts after at most three completed local trajectories, earlier for small start budgets or when a trajectory consumes a quarter of the probe budget. The proof phase may spend up to 5% of the worker’s requested probes, rounded down with a minimum of one if budget remains. A trajectory may consume the whole budget first. One worker uses a proof deadline at 36% of the wall limit. At four workers, one bisects the bound interval until 92% of the limit, one tests the incumbent minus one until 40%, one probes closer to the lower bound until 30%, and one concentrates on schedules. A fifth worker, when requested, can branch on latest-start conflicts. These are empirical policies. Proof workers return to schedule search when their proof phase ends. A proof node, a scored insertion candidate or a visited schedule consumes one probe. A witness leaf is charged once. JSON adds `lower_bound` and `proof_nodes` on this path only. The default 100,000 probes and 12 starts can stop well before an HXM time limit.

## J6 · Validation and reproduction

All 77 Rust tests passed in debug and release, along with all 33 vendor quality checks. The [Rust differential tests](../src/search/shop/tests.rs) enumerate job interleavings independently on 400 generated shops. They check the static cut and 2,400 decisions at optimum − 1, optimum and optimum + 7, using both earliest and latest schedules. They also interrupt branching decisions, test proof eligibility limits and compare both incremental label arrays with full topological passes after thousands of moves. The [HXM tests](../tests/cache.rs) cover objective coverage, terminal zeros, interrupted proofs, threshold-only stops, worker budgets and deterministic replay.

Across the seven configurations we checked all 371 schedules. The [benchmark](../scripts/shop.py) verifies the archive digest and exact set of 53 names against the [published join](published/comparison.csv). Only the model, instance, seed, seconds, output path and worker count go to the [Rust adapter](../examples/market.rs). It runs the original `jobshop.hxm` with a ceiling of 250 million probes and 10,000 starts. The [checker](../scripts/vendor.py) verifies every job duration, chain, permutation, non-overlap and makespan. The runner compares each output order with its decisions and checks L ≤ O ≤ U and the status. The [independent replay](../scripts/shop-check.py) uses just the archive and stored orders to reconstruct the five-second schedules. The [report](../scripts/shop-report.py) rejects incomplete or duplicate groups.

Use the [vendor cache instructions](05-validation.md) for `tmp/vendor/jobshop.zip`. Pinned SHA-256 is `9fe3edcaa05ee14eb456210e88f846de172e0ae6d634f27795b5cb7aa3030e01`. The previous and current source signatures under [11's hashing convention](11-frontend.md#reproduction) are `18b601c8fc2706410e2a5c475f4fb8197bfefd23560d1bdf1dc671653eb728be` and `29c397d8a98ea65965c8d9afce611f9b88b132747381c5b27cfd168713ac3efd`. Reverse the [source delta](shop/changes.patch) in a scratch copy as shown in [11](11-frontend.md#reproduction) to reproduce the earlier solver.

```sh
cargo test --offline --locked
cargo test --offline --release --locked
cargo build --offline --release --locked --bin kortral --example market
run=$(mktemp -d tmp/shop.XXXXXX)
for seed in 1 2 3
do
    python3 -B scripts/shop.py --seed "$seed" > "$run/seed-$seed.csv"
done
python3 -B scripts/shop.py --seconds 5 --threads 4 --orders "$run/orders.json" > "$run/five.csv"
python3 -B scripts/shop-check.py "$run/five.csv" "$run/orders.json"
python3 -B scripts/shop-report.py "$run"/seed-*.csv "$run/five.csv"
```
