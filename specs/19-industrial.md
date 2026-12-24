# 19 · Dense industrial job shops

19 December 2026 · [Prior results](18-bottleneck.md) · [All 332 inputs](dense/comparison.csv) · [Group statistics](dense/scale-summary.csv) · [Rust search](../src/search/shop/dense.rs) · [Replay](#reproduction)

[Spec 20](20-exchanges.md) supersedes this search and compilation study with three seeds on all 332 cases. To rerun the historical builds below, first reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch) in a scratch copy. The archived orders remain directly replayable.

**All 30 dense schedules improved over the preceding build.** These are all ten instances of each of three shapes, 100 × 100, 100 × 1,000 and 1,000 × 100 jobs × machines. At a one-second solve budget, revised schedules were 4.09% shorter on average than the preceding build’s schedules, weighting each case equally. The mean difference from the published Hexaly 14.0 finishing time moved from 3.46% longer to 0.79% shorter. Three 100,000-operation schedules reached a valid lower bound. Across the other 20 large shops with only ten jobs or machines, all finishing times tied the previous build.

The full suite now runs through the unchanged [Hexaly job-shop model](https://www.hexaly.com/templates/job-shop-scheduling-problem-jssp), including ten shops with one million operations each. This required an explicit expansion budget for those ten. The largest square shops still favor Hexaly. The specialization requires fixed job routes, mandatory fixed-duration intervals, complete machine sequences and a makespan objective. It does not implement flexible assignments, calendars, setups or arbitrary HXM programs. The [flexible model issue](15-frontier.md#a-real-failure-at-the-hxm-boundary) remains separate.

## Results by shape

A percentage is the arithmetic mean of 100 × (Kortral finishing time / published Hexaly finishing time − 1), giving each case equal weight. Negative means shorter. This measures schedule quality. Bound gaps and solver runtime are different measures. [Inputs](https://github.com/SchedulingLab/jsp-instances) and [workbook](https://github.com/fjyuraszeck/CP-Benchmark) are joined by original name and dimensions.

| Group | Cases | Previous vs Hexaly | Revised vs Hexaly | Revised shorter / ties / longer vs Hexaly | Revised proofs |
|---|---:|---:|---:|---:|---:|
| Classical | 242 | −0.823% | −0.832% | 142 / 79 / 21 | 94 |
| 100 × 100 | 10 | +5.821% | −0.144% | 5 / 0 / 5 | 0 |
| 100 × 1,000 | 10 | +1.040% | −1.803% | 10 / 0 / 0 | 0 |
| 1,000 × 100 | 10 | +3.526% | −0.432% | 9 / 0 / 1 | 3 |
| All 10,000 and 100,000 operations | 50 | +2.078% | −0.476% | 24 / 19 / 7 | 21 |

The three new large proofs were LTA72 (528,088), LTA75 (531,216) and LTA77 (527,093). Their [saved permutations](dense/scale.jsonl.gz) attain the total required processing time on machines 64, 6 and 100 respectively, counting from one. Since those machines can process only one task at a time, each proof can be checked independently by summing durations and replaying the order. All 30 dense cases together averaged 1.044 seconds of solving before and 1.025 seconds after. Preparation averaged 357 and 364 ms respectively. Counts of probes cannot be divided into a speed ratio across these kernels because the evaluated moves changed. Most workers still spent their whole budget improving a single start. The main gain came from better first orders and cheaper improvement steps.

For the [242 classical pairs](dense/summary.csv), proofs changed from 92 to 94, with 54 shorter schedules, 144 ties and 44 longer ones. These cases remain below the new dispatch threshold. Wall-clock scheduling, build layout and concurrent worker timing affect their outcomes. TA73 closed at 5,568 in both runs. The change in the classical totals is weak evidence for a search improvement.

## Where the time went

[Instrumented worker timings](dense/profile.csv) isolate three cases from the old build, using the [profiling delta](dense/profile.patch). Each ran alone, four workers, seed 1, one second. Counters are truncated milliseconds per worker, so columns need not sum exactly. The intervals overlap across workers.

| Case | Construct and evaluate | Save, export and verify improvements | Propagate labels | Accepted moves per worker |
|---|---:|---:|---:|---:|
| LTA41, 100 × 100 | 2 ms | 404–517 ms | 459–574 ms | 2,519–2,658 |
| LTA51, 100 × 1,000 | 23–34 ms | 585–633 ms | 338–356 ms | 90–96 |
| LTA71, 1,000 × 100 | 275–305 ms | 190–337 ms | 364–539 ms | 29–52 |

The old LTA51 worker with 96 moves saved 94 improving schedules. Evaluating the entire expression graph 94 times for changes to a few links was costly. LTA71 spent more than a quarter of its budget looking for a first order. The difference in geometry explains why simply increasing the number of restarts had little effect.

## Search design and invariants

The new branch applies above 8,192 operations, where [exact tree search](16-wide.md) was already disabled. On timed portfolios a per-solve OnceLock holds the immutable recognized shop, remaining work and lower bound. Fixed-work workers remain independent. There is no shared mutable schedule in this branch.

**1. Dispatch by events.** Only the earliest possible completion on each machine can trigger a conflict. Keep a min-heap of completion time and machine, plus a waiting list and current key per machine. Appending a job successor may lower one key. Discard obsolete heap entries and rescan just the winning machine to pick a task and compute its next key. The conflict rule admits starts before the earliest completion and handles a zero-duration task at equality. Workers try both directions. When queues are wide, some workers subtract a fraction of estimated downstream waiting work from remaining job duration to avoid starving lightly supplied machines. The scale uses the mean duration, so it follows the input units.

For N tasks and waiting set sizes wᵢ on the selected machines, work is O(N log N + Σwᵢ) with lazy heap entries. Concentrated queues can still cost quadratic time. Heap, labels, links and scratch take O(N + machines) space per worker. There is no matrix of operation pairs. Dispatch and restart buffers can allocate. Individual conflict steps and ordinary pair scores use fixed state.

**2. Improve queues together.** For a machine arc x → y, the longest path using it is finish(x) + tail(y), where the latter includes y. Consider arcs near the current finish time. For y → x compute the two earliest finishes using fixed external predecessor times. Append job tails and the next machine tail. Use the [constant-size segment formula](16-wide.md) to propose exchanges with a smaller local estimate. A changed arc excludes overlapping proposals. Interactions between separate exchanges can create cycles or longer schedules, so apply them to a private copy and reconstruct the entire graph. Reject cycles. A worse acyclic batch may guide further search, while the best reconstructed order stays saved. Each round takes O(N) time. Longer rotations and tabu refinement remain available afterward.

**3. Repair long routes in time coordinates.** If machines outnumber jobs by at least three to one, every duration is positive and each job visits each machine at most once, try [bounded delays](../src/search/shop/dense/delay.rs). This draws on the fixed-horizon search in [the November 2026 preprint, section 6](https://arxiv.org/pdf/2611.17682). Our implementation uses linked machine orders, incremental penalties on adjacent pairs and intermediate order recovery. No external schedules are loaded.

Let rᵢ be job work before i and Rᵢ the remaining job duration including i. At trial finish T every start must lie in [rᵢ, T − Rᵢ]. Start each job with slack spread proportionally to elapsed processing. For a conflicting adjacent pair, test moving either task before or after its neighbor. Propagate a delay forward or an advance backward along its job. Reject a move outside the interval or requiring more than 64 operations. Score the change in the sum of positive adjacent overlaps. Only the removed and added arcs matter. The no-revisit guard ensures affected operations touch distinct machines, making these changes additive. The scan to find an insertion point depends on the number of crossed tasks.

A vector plus inverse positions supports constant-time conflict sampling and deletion. Random choices occasionally escape a local minimum. Workers try horizons at 26%, 35%, 48% or 60% of the distance from the lower bound to the incumbent, with a direct lower-bound attempt on very thin shops. At checkpoints even an incomplete repair may induce a useful machine order. Only a complete acyclic reconstruction supplies a cost. Failure at T proves nothing. The published 525,515 specialist result on LTA51 in [the preprint](https://arxiv.org/abs/2611.17682) still beats this run's 533,467, which improved on the workbook's 542,479.

**4. Bound propagation and delay materialization.** Job and machine paths may reconverge after different numbers of edges. Stop incremental work after N queue visits across both directions of a rotation and rebuild both labels topologically if needed. This bounds one propagation by O(N), even when a naïve queue would repeat work. A worker retains link arrays on improvement, checks its final order against fresh labels and exports only that order. The common [result check](../src/search.rs) verifies the selected assignment against the full original model, including permutations, timing and makespan, before returning it. A mismatch is an error. No tentative user-visible solution or proof is published. Only a static bound matching the feasible schedule establishes optimality in this branch.

## CPU and GPU experiment

The [Metal prototype](../accelerators/metal/examples/swaps.rs) and [shader](../accelerators/metal/examples/swaps.metal) compute the same adjacent swap estimates on [packed rows](../scripts/swap-rows.py) from the archived schedules. Every output matched the checked Rust calculation. The table shows median microseconds after dropping the first of 11 alternating trials. The CPU reads packed input and reuses its output. The GPU includes creation of shared buffers, command submission, waiting and result copy. Both exclude offline row generation. Pipeline initialization is separate in the CSV.

| Frozen order | Adjacent pairs | CPU µs | Metal µs |
|---|---:|---:|---:|
| [LTA41](dense/gpu-lta41.csv) | 9,900 | 10.75 | 566.90 |
| [LTA51](dense/gpu-lta51.csv) | 99,000 | 89.96 | 817.88 |
| [LTA71](dense/gpu-lta71.csv) | 99,900 | 90.65 | 851.27 |

The production implementation keeps scoring on CPU. Every candidate needs only two max-plus updates. The GPU round trip cost outweighed that arithmetic. A GPU design keeping many orders and their labels resident across multiple rounds would require a different experiment. No end-to-end GPU speed claim follows.

## Million-operation search and remaining gaps

Each of these jobs has 1,000 required operations. The original two-million-visit HXM expansion guard stops before completing the model. The opt-in [binding API](../src/hxm/mod.rs) and CLI flag `--expansion-limit 10000000` raise only that cumulative budget for trusted inputs. The default stays at two million. Ordinary loops, dense declarations, fused constraints and output charge the same binding. The [industrial adapter](../examples/industrial.rs) uses the verified declaration-order vector and writes the complete original HXM output, avoiding serialization of three million named decisions.

In the first pass, too many attractive exchanges combined into worse critical paths. On LTA81 an exploratory batch made over 90,000 simultaneous changes. For shops of at least 250,000 operations, the [revised policy](dense/thinning.patch) focuses each worker on a different range of near-critical arcs, samples one proposal in three to seven initially, then one in six to twelve after round 32, and allows 50 stale rounds. Each worker keeps the best order across rounds. These constants are empirical choices. On all ten shops at the same two-second solve budget the mean finish fell from 992,159 to 945,413. Mean excess over Hexaly 14.0 fell from 13.14% to 7.81%. Each of the ten improved. The [first pass](dense/first-summary.csv) and [entire replacement cohort](dense/million-2-summary.csv) are preserved separately. The change affects none of the other 322 inputs.

Mean preparation took 5.344 seconds, solving 2.238 and output 0.425. The two-second budget is cooperative. Initial construction, a batch, graph reconstruction and final verification can overrun it. For this workload, setup now costs more than twice the short solve. Improving the compiler's indexed bindings, interval representation and decision-name storage is the next end-to-end opportunity. A useful search experiment would partition arcs by time and job dependencies, screening out changes whose effects interact before a full pass. This remains a hypothesis.

At a [30-second budget](dense/million-30-summary.csv), the ten LTA81–90 schedules averaged 877,857.6 time units against 876,518.9 in [Hexaly 16.0’s published results](dense/vendor.csv). The [mean per-instance excess](../scripts/compare-million.py) fell from 7.860% at two seconds to **0.153%**. LTA81 and LTA90 were shorter. Eight were longer, with the largest deficit on LTA88 at 0.519%. None reached a proven optimum. Mean setup, solve and HXM output took 5.605, 30.377 and 0.490 seconds respectively, or 36.472 seconds combined.

The longer run allowed three concurrent solves with four workers each. The last solve could run alone. Some offline checks ran concurrently on this host. A [standalone pilot](dense/long.json) reached 870,926 on LTA81 compared with 876,917 in the full run. This variation exceeds the mean gap to the published results. The comparison keeps the full run and counts the pilot separately. Both the time budget and concurrency changed between the short and long experiments.

**Scope.** The [independent study](https://www.mdpi.com/2227-7390/14/12/2179) used Hexaly 14.0 on an Intel i7-10750H with 12 threads and a 600-second limit. Hexaly’s [own million-operation comparison](https://www.hexaly.com/benchmarks/hexaly-vs-cp-optimizer-vs-or-tools-on-the-job-shop-scheduling-problem-jssp) lists version 16.0 on a Ryzen 7 7700 with a ten-minute budget. The two sets of published makespans differ slightly. The [332-case join](dense/comparison.csv) consistently uses the study. Kortral returned 166 shorter schedules, 128 equal and 38 longer, with 145 matching bounds compared with 116 in the workbook. The combined mean difference was −0.44%. These are cross-machine comparisons of schedule lengths. No licensed solver ran locally, and these results cannot establish a speed ratio. All primary runs use seed 1. The development pilots included LTA41, LTA51, LTA71 and LTA81. One timed seed and public development data limit generalization.

## Reproduction

Use an Apple M4 Max, 16 cores, 128 GB, Rust 1.95.0 release for the closest hardware match. Follow [spec 15](15-frontier.md#reproduction) for Python, openpyxl and the pinned input archives and workbook. Run from the repository root with Python assertions enabled. The [loader](../scripts/bottleneck.py) checks SHA-256, dimensions and complete routes. The [classic runner](../scripts/wide.py) and [industrial runner](../scripts/industrial.py) alternate old and new binaries in three lanes with four workers per solve, 10,000 starts and 250 million probes as ceilings. Cases through 100,000 tasks use one second, including the original [market adapter](../examples/market.rs) result construction. Million-operation cases run sequentially at two seconds in the primary experiment. Their separate adapter times setup, solve and HXM output. The old release could not compile these ten, so the previous-build columns are blank.

The archived evidence covers [484 classical results](dense/runs.csv) with [orders](dense/orders.jsonl), [170 scale results](dense/scale.csv) with [orders](dense/scale.jsonl.gz), [ten revised short runs](dense/million-2.csv) with [orders](dense/million-2.jsonl.gz), a [standalone pilot](dense/long.json) with [order](dense/long.json.gz) and [ten 30-second runs](dense/million-30.csv) with [orders](dense/million-30.jsonl.gz). Each replay checks machine permutations, traverses job and machine edges, rejects cycles and recomputes the earliest finish. Verification of small-instance search exclusions still relies on the Rust implementation. All 103 Rust tests passed in debug and release. [Additional tests](../src/search/shop/dense/delay.rs) compare 1,800 proposed shifts with full penalty checks. [API tests](../tests/cache.rs) exercise budgets, zero time, fixed-work replay and thresholds. [Frontend tests](../tests/frontend.rs) check limit accounting, including output. The [33 original-file regressions](dense/quality.csv) passed.

```sh
set -e
d=specs/dense
python3 -B scripts/wide.py "$d" | diff - "$d/summary.csv"
python3 -B scripts/industrial.py "$d" | diff - "$d/first-summary.csv"
python3 -B scripts/million.py "$d" | diff - "$d/million-2-summary.csv"
python3 -B scripts/industrial.py "$d" --final | diff - "$d/scale-summary.csv"
python3 -B scripts/industrial.py "$d" --final --join | diff - "$d/comparison.csv"
python3 -B scripts/long-shop.py "$d" | diff - "$d/long.json"
python3 -B scripts/million.py "$d" --seconds 30 | diff - "$d/million-30-summary.csv"
python3 -B scripts/compare-million.py "$d" | diff - "$d/vendor.csv"
```

For fresh measurements, build the historical control, the first industrial version and the final version in separate target directories. The [source delta](dense/changes.patch) restores spec 18. Following the [signature convention](11-frontend.md#reproduction), the baseline is `b625592db4bd77d2a2e3191cc9adb2c0da1e5f9b3212fbb7388c7ab7d8f4e8c8` and the revised source is `9b9cff97019a3f126c19b275e11ffd17cfefb1315d57fcdae58c5a062327500b`. The environment variable KORTRAL_EXAMPLES_DIR selects the build to measure. CPU contention changes timed runs.

```sh
set -e
cargo fmt --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --locked --offline
cargo test --locked --offline --release
run=$(mktemp -d tmp/dense.XXXXXX)
for name in old first
do
    mkdir -p "$run/$name/examples"
    cp -R Cargo.toml Cargo.lock src "$run/$name/"
    cp examples/market.rs "$run/$name/examples/"
done
cp examples/industrial.rs "$run/first/examples/"
(cd "$run/old" && git apply --no-index -R ../../../specs/dense/changes.patch)
(cd "$run/first" && git apply --no-index -R ../../../specs/dense/thinning.patch)
cargo build --release --offline --locked --manifest-path "$run/old/Cargo.toml" \
    --target-dir "$run/old/target" --example market
base="$run/old/target/release/examples/market"
cargo build --release --offline --locked --manifest-path "$run/first/Cargo.toml" \
    --target-dir "$run/first/target" --example market --example industrial
export KORTRAL_EXAMPLES_DIR="$run/first/target/release/examples"
python3 -B scripts/wide.py "$run" --before "$base" > "$run/summary.csv"
python3 -B scripts/industrial.py "$run" --before "$base" > "$run/first-summary.csv"
cargo build --release --locked --offline --example industrial --example market --bin kortral \
    --target-dir "$run/final"
export KORTRAL_EXAMPLES_DIR="$run/final/release/examples"
python3 -B scripts/million.py "$run" --run > "$run/million-2-summary.csv"
python3 -B scripts/industrial.py "$run" --final > "$run/scale-summary.csv"
python3 -B scripts/industrial.py "$run" --final --join > "$run/comparison.csv"
python3 -B scripts/long-shop.py "$run" --run > "$run/long.json"
python3 -B scripts/million.py "$run" --seconds 30 --lanes 3 --run > "$run/million-30-summary.csv"
python3 -B scripts/compare-million.py "$run" > "$run/vendor.csv"
unset KORTRAL_EXAMPLES_DIR
```

On a Mac with a visible Metal device, the optional scoring experiment can be repeated independently.

```sh
python3 -B scripts/swap-rows.py specs/dense/scale.jsonl.gz tmp
cargo build --manifest-path accelerators/metal/Cargo.toml --release --locked --offline --example swaps
for name in lta41 lta51 lta71
do
    target/release/examples/swaps "tmp/$name.bin"
done
```
