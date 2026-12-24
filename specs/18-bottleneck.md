# 18 · Finding the last five units on TA73

19 December 2026 · [Previous comparison](17-hexaly.md) · [Rust search](../src/search/shop.rs) · [Ordering policy](../src/search/shop/bottleneck.rs) · [All 292 unique comparisons](bottleneck/comparison.csv) · [Reproduction](#reproduction)

[Spec 19](19-industrial.md) supersedes the large-shop path. To repeat the historical measurements below, first reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch), then the [industrial delta](dense/changes.patch) in a scratch working tree. The archived results remain directly replayable.

**TA73 reached its proven optimum of 5,568 in 0.483 seconds of solve time.** Its model took another 0.011 seconds to prepare. The preceding build returned 5,573 after a second. Across ten additional seeds, the new build proved TA73 ten times and the previous build five times. On the ten largest classical shops, the new build reduced average distance to the published Hexaly schedules from 0.865% to 0.016% at seed 1. TA71 accounted for the remaining nine units.

The result changes with scale. The new build tied the published schedules on 19 of 50 additional large shops and fell behind on 31. The clearest remaining weakness was the 100-job, 100-machine group. Its schedules averaged 8.97% longer.

## What changed in the factory

Machine 9 on TA73 needs 5,552 units to do all its work. One job finishes with a 52-unit operation there. Each of the other 99 needs at least 68 more units elsewhere. Those 99 occupy the machine for 5,500 units. Even if the machine starts immediately and never stops, the last of those jobs cannot finish before **5,500 + 68 = 5,568**. This is a lower bound on every possible schedule.

The [two machine orders](bottleneck/orders.jsonl) both put job 25 last on this machine. Jobs here use zero-based indices. The older order put job 3 immediately before it, leaving 73 units elsewhere. The new order put job 87 there, leaving 68. Both schedules attain their respective lower limits for those orders. The last 52 units of machine work fit entirely inside the remaining processing time. The new order also satisfies every constraint on the other 19 machines, so it proves the global optimum. [Replay code](../scripts/bottleneck.py) checks the 99-operation cut directly from the data.

This explains why a better machine order can matter even when utilization is already perfect. Merely moving job 87 on one machine could create a cycle or delay its next step. The search can relocate downstream work with it. The control experiment below separates how a good order looks from which algorithm found it.

## Paired results

Both local builds used the same unchanged [job-shop HXM](https://www.hexaly.com/templates/job-shop-scheduling-problem-jssp), input, seed 1, four requested workers and one-second solve budget. The control is the exact [spec 16](16-wide.md) source rerun here. These are all runs, including regressions. [Individual results](bottleneck/runs.csv) and [summary](bottleneck/summary.csv) include preparation and solve times separately.

| Group | Cases | Proofs before → after | Mean excess before → after | Shorter / tied / longer |
|---|---:|---:|---:|---:|
| All classical | 242 | 84 → 91 | 2.209% → 2.136% | 65 / 126 / 51 |
| Original HXM inputs | 53 | 45 → 45 | 0.054% → 0.060% | 1 / 51 / 1 |
| More than 32 jobs | 80 | 34 → 41 | 2.657% → 2.386% | 31 / 34 / 15 |
| Wide Taillard | 30 | 18 → 24 | 0.639% → 0.187% | 10 / 18 / 2 |
| Wide Demirkol | 40 | 11 → 12 | 4.568% → 4.387% | 18 / 10 / 12 |
| Wide SWV | 10 | 5 → 5 | 1.070% → 0.980% | 3 / 6 / 1 |
| Open reference bounds | 60 | 0 → 0 | 6.150% → 6.179% | 22 / 17 / 21 |

Each row averages 100 × (finish − reference) / reference with equal weight per case. The [December reference](frontier/joined.csv) is the best recorded feasible schedule. Its optimum is known on 182 of 242 cases. Groups overlap. Wide cases account for all seven net extra proofs. Across the other 162, wall-clock variability still changed results. On the wide group total solve time fell from 58.31 to 44.76 seconds, largely because matching a bound permits early termination. The wide cases that lost a proof were DMU39 and TA66. None of the 60 open reference intervals closed.

The [published study](https://www.mdpi.com/2227-7390/14/12/2179) used Hexaly 14.0 on an Intel i7-10750H with all threads and up to 600 seconds. In the [workbook](https://github.com/fjyuraszeck/CP-Benchmark), Hexaly proved 66 of the 242 cases. The new run produced 141 shorter schedules, 75 ties and 26 longer schedules. Averaging 100 × (Kortral − Hexaly) / Hexaly gives −0.796%. For the 80 wide cases the counts were 39 / 34 / 7 and proofs 41 versus 37. The only published proofs missing from this one-second classical run are DMU39, TA51 and TA71. Hexaly proved all ten 100 × 20 cases. Kortral proved nine, up from five. The [joined table](bottleneck/comparison.csv) preserves workbook identifiers and reported times. These measurements compare returned schedules across different machines, versions and budgets. They cannot establish a speed ratio or performance against Hexaly 15.0. No licensed binary ran here.

## Reliability and control

The [repeat study](bottleneck/extra-summary.csv) used seeds 7–16, outside the development pilots on seeds 1–6. It covers TA71–80 and the other three historical misses from [spec 17](17-hexaly.md). The instances informed development. The ten seeds measure sensitivity on those instances and do not represent ten independent factories.

| One-second proofs | Previous | New | Mean solve time before → after |
|---|---:|---:|---:|
| TA73 | 5/10 | 10/10 | 812 → 353 ms |
| TA71 | 0/10 | 4/10 | 1,001 → 927 ms |
| TA75 | 0/10 | 8/10 | 1,001 → 778 ms |
| TA80 | 1/10 | 10/10 | 987 → 383 ms |
| TA71–80 | 55/100 | 92/100 | 739 → 353 ms |
| All 13 | 60/130 | 110/130 | 791 → 442 ms |

The ten largest shops produced 45 improvements, 55 ties and zero regressions across those seeds. Mean excess over the published optima fell from 0.787% to 0.046%. Across all 13 cases there were two regressions, both on TA64. A [separate ten-second trial](bottleneck/ten.csv) at seed 1 closed 13/13 for the new portfolio versus 11/13 previously. TA71 and TA75 were the difference. The slowest new proof was TA51 at 1.118 seconds. The [summary](bottleneck/ten-summary.csv) and [orders](bottleneck/ten.jsonl.gz) retain that trial separately. A different deadline changes the search allocation and the order of worker events.

**How much did the endpoint heuristic contribute?** A [second paired experiment](bottleneck/ablation-summary.csv) compiled the new portfolio with only the call that reorders and locks job paths removed. All other worker roles, restart rules and move extensions remained enabled. In this table only, “before” means that control. Re-enabling the call raised proofs from 100 to 108 of 130, with 25 shorter schedules, 96 ties and nine longer ones. TA75 rose from one to eight proofs. TA73 reached ten in both builds, averaging 493 ms without ordering and 399 ms with it. The combined portfolio explains the improvement over the historical baseline. Endpoint ordering alone was unnecessary for these ten TA73 proofs. Results vary across timed batches even for the same build. The control does not independently measure the other components.

## How the Rust search works

The [scheduler](../src/search/shop.rs) activates this policy when any machine has over 512 unordered pairs or the shop exceeds 1,024 tasks. No case names, reference costs or stored orders enter the solver. The [recognizer and proof limits](16-wide.md) still apply.

1. **Rank machines.** For each task compute processing time p, work preceding it in its job r and work remaining after it q. Start with machine load plus minimum r and minimum q. Dropping a uniquely short tail can raise this estimate by the difference between the two smallest tails minus the omitted duration. Compute the symmetric head adjustment and add only the larger positive adjustment. This inexpensive ranking uses two minima per direction. The full [release and delivery bound](16-wide.md) remains responsible for certification.
2. **Find positions that matter.** Sort a candidate machine by increasing q. For each position subtract all processing time at smaller positions from q. A job left near the end can hide that much of its downstream work behind subsequent machine processing. The largest positive remainder identifies the restrictive boundary. On TA73 the first three tails are 0, 68 and 73. The first two durations are 52 and 88. The second position needs 16 extra units and the third needs none. Keep through that boundary, sometimes one extra task, capped at 12. Vary ties. Apply the same construction in reverse time to reserve a prefix. After two unproductive starts sample among the three highest-ranked machines.
3. **Move complete paths.** Remove selected operations and their job suffixes from the linked machine orders. Preserve relative order among survivors. Reappend the selected paths in a single common job order, merging overlapping paths when jobs revisit a machine. Every crossing job edge points from the retained set into the suffix. The retained order is a subsequence of an acyclic schedule, and the suffix has an explicit topological order. Time reversal gives the prefix case. Lock these contiguous machine ends for this start only. Recompute both sets of path lengths and reject a cycle before local search.
4. **Diversify the starts.** Four workers on mixed routes begin with forward conflict dispatch, time-reversed dispatch, a forward plan with a reserved suffix, and a split plan with a reserved prefix. The split assigns each job's operations starting before 45% of its own processing load to the front. Grow the front forward and the remainder backward, then join front before back on every machine. Workers vary tabu tenure and rotate among new dispatches, local best orders and shared best orders. Shops with disjoint first and second machine stages retain stage-aware construction and skip endpoint reservations.
5. **Adapt to progress.** Patience starts at 1,500 stale steps. A new worker best adds 400 up to 4,200. Failure multiplies patience by ¾ down to 450, with a 4,000-step retry every sixth failure. After three failures workers randomize most restart choices. Near-best improvements within 1% reset the stale count. In timed mixed-route runs a worker checks every 256 steps and can abandon a stagnant start more than about 1.43% above the shared best. The 20,000-step cap per start remains. These constants are heuristics.
6. **Allow movement across gaps.** Selected workers extend a critical block rotation through up to 20 adjacent machine positions beyond the block in each direction. Reuse the two existing [segment summaries](16-wide.md) and compose one more task per position. A strict longest-path test excludes possible cycles. Every scored move consumes a probe, uses the same tabu checks and allows an improving exception. Incremental propagation updates labels after insertion. Only a fully rescored solution can enter the shared pool. Fixed-work runs keep workers independent for replay.

For N operations, M machines and a selected queue of length J, ranking costs O(N + M log M) per worker. A guided restart costs O(N + J log J) for selection, splicing and evaluation, plus any initial dispatch. Scratch space is O(N + M), with reusable job masks, path buffers and machine endpoints. The extension adds at most 40 constant-size score compositions per critical block, plus tabu scans and propagation. Initial dispatch still scans ready jobs and can cost O(N × jobs). Each estimate, temporary restriction and failed start affects search only. A proof requires a verified feasible schedule matching a valid global bound or completed global exclusion.

## Larger real instances

We also ran all [Da Col–Teppan cases](https://github.com/SchedulingLab/jsp-instances) with 10,000 or 100,000 operations in the pinned archive. The [runner](../scripts/bottleneck.py) checks dimensions, verifies each route, converts machine numbering, and joins by the original published name. The same HXM and one-second budget were used. Each row has ten cases. The final column is the mean percentage by which the new schedules exceed the published Hexaly 14.0 schedules.

| Jobs × machines | Local shorter / tied / longer versus previous | New proofs | Mean preparation | Mean solve | Excess over Hexaly |
|---|---:|---:|---:|---:|---:|
| 10 × 1,000 | 0 / 9 / 1 | 8 | 71 ms | 207 ms | 0.002% |
| 100 × 100 | 7 / 0 / 3 | 0 | 98 ms | 1,007 ms | 8.975% |
| 1,000 × 10 | 0 / 10 / 0 | 10 | 74 ms | 90 ms | 0.000% |
| 100 × 1,000 | 9 / 0 / 1 | 0 | 874 ms | 1,100 ms | 1.156% |
| 1,000 × 100 | 3 / 0 / 7 | 0 | 706 ms | 1,192 ms | 3.563% |

The two 100,000-operation groups produced **four starts per run**, one per worker, in both builds. No adaptive restart ran there. The solver still pays for constructing, propagating and checking a first schedule. Deadline checks are cooperative and the maximum observed new solve time reached 1.347 seconds. The 1,000 × 100 mean improved despite seven individual regressions. A useful next experiment would measure ready-queue selection, time propagation and incumbent verification separately, then test whether a second construction fits. The tree's 8,192-operation guard leaves only static bounds for these 50 cases. We did not test the million-operation group or flexible routing here.

## Reproduction

Hardware was an Apple M4 Max with 16 cores and 128 GB, using Rust 1.95.0 release builds. The [adapter](../examples/market.rs) limits work to 10,000 starts and 250 million probes. Each pair runs sequentially with alternating build order, in three concurrent lanes. The setup clock covers HXM preparation, the solve clock includes verification and result construction, and file export occurs afterward. Wall-clock stopping, worker exchange and contention produce variation. No best-of-seeds substitution was made.

The [live verifier](../scripts/vendor.py) checks start and finish decisions, duration, precedences, permutations, nonoverlap and makespan. The independent replay computes earliest finishes from only the input and machine orders. The extra study uses a queue that visits each precedence edge once. The archives contain [484 classical orders](bottleneck/orders.jsonl), [360 repeat and scale orders](bottleneck/extra.jsonl.gz), [26 ten-second orders](bottleneck/ten.jsonl.gz) and [260 control orders](bottleneck/ablation.jsonl.gz), corresponding to the [main](bottleneck/runs.csv), [extra](bottleneck/extra.csv), [longer](bottleneck/ten.csv) and [control](bottleneck/ablation.csv) records. Replaying all 1,130 validates feasible schedules. Search-based exclusions still rely on the Rust proof implementation. The TA73 cut above is independently checkable.

All 97 Rust tests passed in debug and release, with formatting, Clippy and [33 original-file checks](bottleneck/quality.csv). [Policy tests](../src/search/shop/bottleneck.rs) cover phase changes, pressure ordering, forward and reversed locks, repeated machine visits, terminal zero durations and incremental labels versus recomputation. Every extended score in test builds is compared with direct simulation. [Fixed-budget integration](../tests/cache.rs) checks deterministic four-worker replay and probe limits on a generated mixed-route HXM.

Use Python 3.11+ with openpyxl and assertions enabled. Follow [spec 15](15-frontier.md#reproduction) for the pinned job-shop ZIPs and workbook. Replay from the repository root without rebuilding.

```sh
set -e
d=specs/bottleneck
python3 -B scripts/wide.py "$d" | diff - "$d/summary.csv"
python3 -B scripts/bottleneck.py "$d" | diff - "$d/extra-summary.csv"
python3 -B scripts/bottleneck.py "$d" --ten | diff - "$d/ten-summary.csv"
python3 -B scripts/bottleneck.py "$d" --ablation | diff - "$d/ablation-summary.csv"
python3 -B scripts/bottleneck.py "$d" --join | diff - "$d/comparison.csv"
```

For a fresh paired run, keep the scratch build separate. Under the [source signature convention](11-frontend.md#reproduction), the current Rust source is `b625592db4bd77d2a2e3191cc9adb2c0da1e5f9b3212fbb7388c7ab7d8f4e8c8`. Reversing the [Rust delta](bottleneck/changes.patch) recovers `057bfb7400d106bc3ccb4dcc411f6b9e116364872664606a5368cf57320d62d0`. The [control script](../scripts/bottleneck-control.sh) builds the single-call ablation in another scratch directory.

```sh
set -e
cargo fmt --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --offline --locked
cargo test --offline --locked --release
cargo build --offline --locked --release --bin kortral --example market --example certify
run=$(mktemp -d tmp/bottleneck.XXXXXX)
old="$run/base"
mkdir -p "$old/examples"
cp -R Cargo.toml Cargo.lock src "$old/"
cp examples/market.rs "$old/examples/"
(cd "$old" && git apply --no-index -R ../../../specs/bottleneck/changes.patch)
cargo build --locked --offline --release --example market \
    --manifest-path "$old/Cargo.toml" --target-dir "$old/target"
base="$old/target/release/examples/market"
python3 -B scripts/wide.py "$run" --before "$base" > "$run/summary.csv"
python3 -B scripts/bottleneck.py "$run" --before "$base" > "$run/extra-summary.csv"
python3 -B scripts/bottleneck.py "$run" --before "$base" --ten > "$run/ten-summary.csv"
sh scripts/bottleneck-control.sh "$run"
python3 -B scripts/bottleneck.py "$run" --join > "$run/comparison.csv"
python3 -B scripts/vendor.py --check-quality > "$run/quality.csv"
```
