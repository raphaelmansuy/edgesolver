# 14 · Conflict learning, adaptive repair and the LA29 proof

19 December 2026 · [Engine](03-engine.md) · [Independent checks](05-validation.md) · [Prior results](13-job-shop.md) · [Coverage by instance](learning/coverage.csv) · [Reproduction](#reproduction)

**All 11 open cases from the previous five-second run now have solver proofs.** Nine closed within the new five-second run, LA38 closed in the 30-second run, and LA29 required a separately discovered order and a partitioned search. The fixed-budget results stand on their own. The evidence covers the pinned 53 instances, with no assumption that these times will transfer to unseen shops.

[Spec 15](15-frontier.md) measures the same build against CP-SAT and published commercial results on 242 classical shops, including 189 outside this study.

[Spec 16](16-wide.md) replaces the fixed-width engine described here and adds sparse repair. These results refer to the earlier build.

## Matched comparison

| Configuration | Schedules at optimum | Proven | Mean excess | Mean bound shortfall | Sum of solve times |
|---|---:|---:|---:|---:|---:|
| [Previous 5 s](shop/five.csv) | 49 | 42 | 0.046786% | 0.266189% | 61.126 s |
| [Learning 5 s](learning/five.csv) | 52 | 51 | 0.021292% | 0.071282% | 23.022 s |
| [Learning 30 s](learning/thirty.csv) | 52 | 52 | 0.016378% | 0.042584% | 49.988 s |

All rows use four CPU workers, seed 1 and unchanged `jobshop.hxm`. The budgets are per instance. For each reference optimum O, compute 100 × (U − O) / O and 100 × (O − L) / O, then average over instances. A hit requires U = O. Proof requires a validated schedule and L = U. The [adapter](../examples/market.rs) passes no reference or target into search. The [runner](../scripts/shop.py) checks them afterwards. The `prior` columns in the raw data and [summary](learning/summary.csv) refer to [spec 12](12-published.md). The comparison here uses the later [spec 13](13-job-shop.md) as baseline.

The [published study](https://www.mdpi.com/2227-7390/14/12/2179) and [workbook](https://github.com/fjyuraszeck/CP-Benchmark) supply the external comparison detailed in [spec 12](12-published.md#job-shop-scheduling). On the same subset Hexaly 14 reported 38 optimal schedules and 28 closed bounds at up to 600 seconds, including [1119, 1181] on LA29. Both primary learning runs tied 38 published objectives and improved 15. Hardware, solver versions, timing protocols and tuning differ. This establishes neither a speed ratio nor a comparison to Hexaly 15. No Hexaly executable was used.

### Where the gains came from

Each interval is [proved lower bound, verified makespan]. The last three columns describe the 30-second run. Conflicts are analyzed contradictions in global learning. Repairs are restricted search attempts.

| Instance | Previous 5 s | Learning 5 s | Learning 30 s | Elapsed s | Conflicts | Repairs |
|---|---:|---:|---:|---:|---:|---:|
| LA21 | [1033, 1047] | [1046, 1046] | [1046, 1046] | 3.349 | 68984 | 415 |
| LA24 | [929, 935] | [935, 935] | [935, 935] | 0.913 | 18339 | 100 |
| LA25 | [966, 977] | [977, 977] | [977, 977] | 1.687 | 31194 | 246 |
| LA27 | [1235, 1237] | [1235, 1235] | [1235, 1235] | 2.442 | 25911 | 144 |
| LA29 | [1119, 1171] | [1121, 1165] | [1126, 1162] | 30.000 | 268741 | 803 |
| LA36 | [1246, 1268] | [1268, 1268] | [1268, 1268] | 0.359 | 5128 | 29 |
| LA38 | [1164, 1196] | [1183, 1196] | [1196, 1196] | 7.250 | 79925 | 326 |
| LA40 | [1205, 1229] | [1222, 1222] | [1222, 1222] | 1.673 | 21158 | 112 |
| ORB01 | [1048, 1059] | [1059, 1059] | [1059, 1059] | 0.609 | 22377 | 64 |
| ORB03 | [992, 1005] | [1005, 1005] | [1005, 1005] | 0.461 | 15980 | 50 |
| ORB06 | [1009, 1010] | [1010, 1010] | [1010, 1010] | 0.323 | 12221 | 32 |

LA27 needed a better schedule alone. Seven cases already had optimal schedules and needed stronger proofs. LA21, LA29 and LA40 needed both. At five seconds global decision nodes fell from 2,191,422 to 819,432 despite more completions. Each learning node can do more work. This comparison changes the search policy, propagation, learning and neighborhoods together, so it cannot isolate an individual technique’s effect.

## LA29 at 1152

LA29 has 20 jobs and ten machines, hence 200 operations and 1,900 unordered machine pairs. [Applegate and Cook](https://math.uwaterloo.ca/~bico/papers/jobshop.pdf) provide historical context for this instance. Two distinct computations produced the result.

1. **Discovery.** A [development build](learning/discovery.patch) found [these orders](learning/la29-discovery.json) in a 264.631 s solve with ten workers, seed 1 and a 480 s ceiling. That build used four repair choices and a smaller proof budget. It reported Feasible at [1140, 1152] after 227,982,790 probes, 8,740 starts and 2,183 repairs. This is elapsed solve time, not the first time the order was reached. Selection took place during tuning. Rediscovery at fixed wall time is not guaranteed. The final 30 s benchmark found 1162.
2. **Exclusion.** The [certifier](../src/search/shop/certify.rs) reads only the permutations from the saved result. It checks dimensions and uniqueness, rejects cycles, evaluates earliest completions and validates the schedule on the original graph. With integer processing times, any feasible set of orders admits the integral longest-path schedule. Thus disproving a makespan at most 1151 proves optimality. It derives this target from the actual cost. No published optimum enters the solver.

The [first run](learning/la29-proof.json) took **212.644 s** and the [replay](learning/la29-replay.json) **168.952 s** with 12 workers and a 900 s ceiling each. Both exhausted 64 regions with 7,897,824 nodes and 3,688,065 conflicts including 1,110 scout conflicts. All individual region counts agree with the [first log](learning/la29-regions.log). Region 11 required 546,117 conflicts and finished last on the first run. The elapsed difference includes machine load. Neither run time includes HXM compilation. These independent executions use the same proof algorithm. The files record replay evidence. A separate program can verify feasibility directly, while checking the negative decision requires search or an independent proof system.

### Why the partition is exhaustive

A 3,000-node scout ranks machine pairs by activity. Each triple below gives the machine and the two jobs in guide order using zero-based indices. Region bit k reverses the kth order when set, starting at the least significant bit.

    [(2,13,17), (2,14,19), (2,13,14), (0,3,10), (0,19,5), (8,10,1)]

Every feasible permutation has exactly one bit pattern. Even inconsistent patterns are submitted for exclusion. Each worker draws an unused index from an atomic counter, starts a fresh engine and fixes only these six orientations. It inherits the scout’s activity and uses the guide as a branching preference. No scout or sibling clauses cross a region boundary. Each region can conclude by a root contradiction, by finding a witness, or by interruption. Only completed contradictions count as exclusions. A witness stops the search and leaves the supplied schedule Feasible. The general API also accepts a direct initial bound meeting the incumbent, or a scout refutation covering every region. Depth is limited to 16. Remaining nodes are divided among workers. A budget, time or storage interruption cannot certify a missing region.

## L1 · Explain the disjunction

The [learning engine](../src/search/shop/learn.rs) uses the [recognition, static cuts and arithmetic limits of J1–J3](13-job-shop.md#j1--recognition-and-arithmetic), with strictly positive durations and at most 64 machines. There are at most 1,024 operations, 32 tasks per machine and total processing time at most floor(u32::MAX / 4). The previous [decision tree](../src/search/shop/proof.rs) still handles supported terminal zeros such as ORB07 and fast root tests. Larger instances retain schedule search and safe static bounds.

For cap H, duration p, release r and work after completion q, every possible start lies between r and H − p − q. Each positive-duration machine pair has exactly two orientations. Store the two literals adjacently. XOR with 1 selects the opposite. Each orientation sets a predecessor bit in forward time and a successor bit in reverse time.

* **Pair and transitive inference.** If rᵢ + pᵢ + pⱼ + qⱼ exceeds H, j must precede i. Two time events support this implication. When u precedes v, every predecessor of u precedes v and every successor of v follows u. Each new order cites the two arcs that imply it. Detect an attempted opposite assignment immediately.
* **Forced workload.** Sort predecessors by release and scan their earliest possible completion. The last suffix without idle time suffices to justify the new head. Carry the same computation out backwards for tails. Job chains propagate immediately. A queue coalesces repeated machine updates.
* **Overload and edge finding.** For a set Ω due by D, any release suffix at R must satisfy R + sum of processing in the suffix ≤ D. If including an outside task j violates a cut, then j cannot precede any member of Ω. Otherwise j would finish by D as well. To explain a forced arc from a member outside the overloaded suffix, include that member’s own deadline too. The expensive scans wait until the cheaper implications settle.
* **Not-last and not-first.** Suppose tasks S other than j are released at or after R. If R + Σpᵢ over S exceeds H − pⱼ − qⱼ, at least one of them must follow j. Raise qⱼ to at least min(pᵢ + qᵢ over S). A suffix scan includes only candidates that strengthen qⱼ. Apply the symmetric rule in reverse time. Workers 1, 5 and 8 use this additional filter. The dedicated regions use the other filters with order-only learning.

These small-machine scans use fixed 32-entry scratch arrays, bit masks and quadratic passes before accounting for emitted implications and their explanations. Per-worker storage includes O(Σ k²) pair data for machine widths k, reversible events, reasons and learned clauses. There is no constant-time claim for full propagation. See [Vilím on unary resources](https://vilim.eu/petr/nlogn.pdf) for an alternative asymptotic design.

## L2 · Learn from failures

[Schutt’s work on learning in scheduling](https://www.a4cp.org/sites/default/files/andreas_schutt_-_improving_scheduling_by_learning.pdf) and [Disjunctive Scheduling in Tempo](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.CP.2025.13) motivate explanations and activity-based branching. The Rust implementation keeps an event trail with decision levels and contiguous antecedents. A forbidden conjunction means that at least one of its facts must be false.

1. Resolve the contradiction backward through recorded reasons until one order fact remains at the highest contributing level. Root facts are implicit in this decision. If no non-root fact contributes, the cap is impossible under the current root assumptions. Lower-level facts may be removed only when their reasons follow from the cut. An 80-event minimization budget leaves an unresolved fact in place.
2. Jump to the highest remaining lower level, restore times and order bits, and force the opposite of the unique highest fact. Two watches per non-unit conjunction track when all but one fact hold. Antecedents live on the trail, allowing cold clauses to be reclaimed safely.
3. Some workers retain lower-level time facts. The complement of start ≥ b is start ≤ b − 1, encoded by tail ≥ H − p − b + 1. Allocate thresholds lazily. A changed cap invalidates this encoding. Only order clauses can be reused when H decreases, because all schedules allowed by the tighter cap were allowed before. Widening H always resets the engine.
4. Increase activity for orders in the explanation. Break low-activity choices using the reciprocal product of the two order slacks plus one per factor. Prefer the incumbent orientation. Restart after 100 conflicts and grow the interval by 10% up to 2,000. At restarts above 16,000 clauses keep short clauses and those used in the last 5,000 conflicts. Safety checks interrupt at excessive trail, antecedent, threshold or clause counts.

In a timed four-worker portfolio, worker 0 bisects the interval, worker 1 probes U − 1, worker 2 probes the lower endpoint and worker 3 concentrates on schedules. The first three use proof deadlines at 98%, 88% and 92% of the limit after initial schedule search. Additional workers diversify cap selection, activity decay and filtering. Timed parallel proof phases may use up to half of each worker’s probe allocation. The private policy retains 5% and a 36% proof deadline where timed. Only a fully refuted global cap raises the shared lower bound. Checked schedules lower the shared upper bound. These settings supersede [J5](13-job-shop.md#j5--parallelism-deadlines-and-reporting).

## L3 · Adaptive repair

The [repair search](../src/search/shop/lns.rs) runs every fourth start on eligible shops. It takes a verified order, selects a random critical operation and always frees that operation. The alternatives are a time window around it, whole jobs, slack-biased removal, uniform removal and preservation of orders shared with a second good schedule. The fifth option uses a pool of up to eight different costs. Frozen tasks retain their relative order, allowing free tasks to cross them. This follows the adaptive selection idea of [Røpke and Pisinger](https://researchprofiles.ku.dk/en/publications/an-adaptive-large-neighbourhood-search-heuristic-for-the-pickup-a/).

Each arm starts at a removal fraction of 0.32. Increase by 0.02 after a witness and 0.035 after full exclusion, decrease by 0.055 after interruption, and clamp to [0.10, 0.80]. Credit becomes 0.88 × old credit + 0.12 × reward, with 6 for improvement, 0.4 for a tie and 0.1 otherwise. After initial exploration, 80% of draws are credit-weighted and the rest rotate. Try a strict improvement except every third attempt, when a tie may diversify the order. The local node budget is 120 or 900 every eighth attempt, subject to the remaining common budget.

Each repair engine owns its assumptions and learned clauses. Only an acyclic schedule within the requested cap can escape. The original evaluator checks improvements before sharing. No neighborhood failure can raise a global bound. This distinction also applies when the neighborhood happens to include most operations.

## Validation and variability

* The [Rust tests](../src/search/shop/tests.rs) compare 1,500 learning decisions on 500 generated 3×3 shops with exhaustive job interleavings. On another 160 shops of size 5×5 or 6×5 the previous decision tree determines the optimum. Tightening with order reuse and fresh temporal learning with the additional filter are checked around that optimum. The tests require actual failures, nonchronological jumps and unit propagation. The earlier 400-shop tests remain.
* On 45 generated shops, the union of 16 regions accepts the optimum and rejects one less. The [API tests](../tests/cache.rs) cover malformed, cyclic, suboptimal and optimal permutations and a zero deadline. A [100-attempt repair test](../src/search/shop/lns.rs) exercises all five choices, re-evaluates scheduled paths, checks an improvement and verifies that the shared bounds remain untouched. All 83 Rust tests passed in debug and release. All 33 [vendor quality checks](../scripts/vendor.py) passed.
* At five seconds [seed 2](learning/seed-2.csv) also found 52 optima and proved 51. [Seed 3](learning/seed-3.csv) found 51 and proved 49, leaving LA21 and LA27 open in addition to LA29 and LA38. Across the three runs that gives 155 objective hits and 151 proofs in 159 trials. A separate development trial during heavy concurrent proof work closed 50 at seed 1. Parallel timings and incumbent arrival order vary.
* The primary runs used an M4 Max with 16 CPU cores and 128 GB RAM, Rust 1.95.0 release. These are development machine measurements. The 30-second and initial five-second measurements overlapped some dedicated proof work. The extra seeds ran after proof replay. The solver checks clocks cooperatively. The sum counts solve calls including final evaluation and result construction. HXM setup, process launch, output rendering and external checking are separate. Each benchmark process requests 250 million probes and 10,000 starts in total. A job can return before its deadline.
* The [independent checker](../scripts/shop-check.py) rebuilds the precedence graph from the raw instance and orders, then computes earliest finishes by topological traversal. The [coverage check](../scripts/learning-report.py) joins the previous run and both primary tables, checks LA29 independently, verifies every split against the guide, requires all 64 IDs exactly once, and reconciles all conflict totals across runs. It checks the integrity of recorded evidence. The search itself remains trusted for the lower bounds.

## Reproduction

Use the [pinned example cache](05-validation.md) and run from the repository root. The SHA-256 of `tmp/vendor/jobshop.zip` is `9fe3edcaa05ee14eb456210e88f846de172e0ae6d634f27795b5cb7aa3030e01`. The adapter uses the original model and all 53 data files. External archives are excluded from the crate.

```sh
cargo test --offline --locked
cargo test --offline --locked --release
cargo build --offline --locked --release --bin zz-solver --example market --example certify
run=$(mktemp -d tmp/learning.XXXXXX)
python3 -B scripts/vendor.py --check-quality > "$run/quality.csv"
python3 -B scripts/learning-report.py > "$run/coverage.csv"
diff specs/learning/coverage.csv "$run/coverage.csv"
for seed in 1 2 3
do
    python3 -B scripts/shop.py --threads 4 --seconds 5 --seed "$seed" \
        --orders "$run/$seed.json" > "$run/$seed.csv"
    python3 -B scripts/shop-check.py "$run/$seed.csv" "$run/$seed.json"
done
python3 -B scripts/shop.py --threads 4 --seconds 30 \
    --orders "$run/thirty.json" > "$run/thirty.csv"
python3 -B scripts/shop-check.py "$run/thirty.csv" "$run/thirty.json"
python3 -B scripts/shop-report.py "$run/1.csv" "$run/2.csv" "$run/3.csv" "$run/thirty.csv"
unzip -p tmp/vendor/jobshop.zip jobshop/jobshop.hxm > "$run/jobshop.hxm"
unzip -p tmp/vendor/jobshop.zip jobshop/instances/la29.txt > "$run/la29.txt"
target/release/examples/certify "$run/jobshop.hxm" "$run/la29.txt" \
    specs/learning/la29-discovery.json 900 12 6 > "$run/proof.json"
```

The [certificate example](../examples/certify.rs) takes MODEL DATA SCHEDULE SECONDS THREADS DEPTH. Its JSON input needs only an `orders` array of model-local permutations. It requests one billion search nodes. Inspect `status`, `lower_bound`, `makespan`, `excluded` and `completed` in the output. For a shorter test of the ordinary search use `scripts/shop.py --only la29 --threads 4 --seconds 5` after building the adapter.

First reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch), then the [industrial delta](dense/changes.patch), then the [bottleneck delta](bottleneck/changes.patch), then the [wide scheduling delta](wide/changes.patch) in a scratch copy to recover this study’s final source. Under the [signature convention](11-frontend.md#reproduction) the final source is `3528be50a1ea02b4d65f4787ec764bad2acc950d5d48a42f396d2584cdf85471`. Reverse [changes.patch](learning/changes.patch) in a scratch copy to get spec 13. Alternatively reverse [discovery.patch](learning/discovery.patch) directly from the final source to recover the earlier search implementation. Its formatted source, excluding an unused development diagnostic, hashes to `03ae10d8235516b5db80bd4a853da89a9dcf667aee8a28fcff2bb770ef37fa0b`. To repeat the discovery *attempt* without supplying the saved orders, continue with the same temporary directory.

```sh
mkdir -p "$run/discovery/examples"
cp -R Cargo.toml Cargo.lock src "$run/discovery/"
cp examples/market.rs "$run/discovery/examples/"
(cd "$run/discovery" && git apply --no-index -R ../../../specs/congestion/changes.patch)
(cd "$run/discovery" && git apply --no-index -R ../../../specs/relaxation/changes.patch)
(cd "$run/discovery" && git apply --no-index -R ../../../specs/exchanges/changes.patch)
(cd "$run/discovery" && git apply --no-index -R ../../../specs/dense/changes.patch)
(cd "$run/discovery" && git apply --no-index -R ../../../specs/bottleneck/changes.patch)
(cd "$run/discovery" && git apply --no-index -R ../../../specs/wide/changes.patch)
(cd "$run/discovery" && git apply --no-index -R ../../../specs/learning/discovery.patch)
cargo build --offline --release --locked --example market \
    --manifest-path "$run/discovery/Cargo.toml" --target-dir "$run/discovery/target"
"$run/discovery/target/release/examples/market" "$run/jobshop.hxm" "$run/la29.txt" \
    1 480 "$run/orders.txt" 10 > "$run/discovery.json"
```
