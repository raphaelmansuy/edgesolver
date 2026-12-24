# 20 · Dependency-aware exchanges on million-operation job shops

19 December 2026 · [Previous build](19-industrial.md) · [All 332 comparisons](exchanges/comparison.csv) · [Timings](exchanges/summary.csv) · [Raw runs](exchanges/runs.csv) · [Reproduction](#reproduction)

[Spec 21](21-relaxation.md) revisits these results with stronger bounds and square-shop search. To rebuild the historical version below, first reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch) in a scratch copy.

**Kortral returned shorter schedules in all 30 comparisons with Hexaly 16.0.** A thousand jobs each require a thousand operations. We ran each of the ten public inputs with three seeds. Even the longest Kortral schedule for each input finished at least 1.56% earlier than the corresponding published schedule. The mean reduction across all 30 was 1.991%. No run proved optimality on this group.

## What the comparison measures

The target is the ten-minute column of [Hexaly’s published benchmark](https://www.hexaly.com/benchmarks/hexaly-vs-cp-optimizer-vs-or-tools-on-the-job-shop-scheduling-problem-jssp). Its hardware was an AMD Ryzen 7 7700 with 32 GB RAM. The [transcription](../scripts/compare-million.py) maps LTA81–90 to tai_j1000_m1000_1 through _10. We checked each value and used the original [Hexaly HXM template](https://www.hexaly.com/templates/job-shop-scheduling-problem-jssp) on the corresponding [Da Col–Teppan data](https://github.com/SchedulingLab/jsp-instances/tree/729a14c47a1cbe6aacbd2d75bdee069e566cbd95).

The values below are the time at which the last operation finishes in the schedule. Smaller is better. The last column gives 100 × (1 − largest Kortral makespan / published makespan). Each of the 30 observations counts, including ties across seeds.

| Input | Hexaly 16 | Kortral seed 1 | Kortral seed 17 | Kortral seed 43 | Smallest reduction |
|---|---:|---:|---:|---:|---:|
| LTA81 | 877,025 | 857,220 | 859,351 | 859,762 | 1.968% |
| LTA82 | 876,904 | 856,913 | 858,034 | 858,542 | 2.094% |
| LTA83 | 878,270 | 857,481 | 860,945 | 859,023 | 1.973% |
| LTA84 | 876,534 | 859,198 | 859,657 | 861,452 | 1.721% |
| LTA85 | 877,537 | 857,992 | 859,249 | 861,474 | 1.830% |
| LTA86 | 875,830 | 857,788 | 858,685 | 860,317 | 1.771% |
| LTA87 | 876,140 | 857,390 | 857,390 | 857,390 | 2.140% |
| LTA88 | 875,842 | 859,601 | 858,942 | 862,128 | 1.566% |
| LTA89 | 876,086 | 858,819 | 858,570 | 860,771 | 1.748% |
| LTA90 | 875,021 | 858,119 | 858,899 | 860,906 | 1.613% |

Kortral ran on a 16-core Apple M4 Max with 128 GB RAM. The ten-second budget is cooperative. For the 30 solves, average HXM preparation took 0.401 seconds, solving 10.306 seconds and output 0.395 seconds. The adapter process averaged **11.229 seconds** from launch to exit, including input reads, output writes, verification and teardown. The parent prepared files before timing and replayed outputs separately. The timing differences between machines preclude a speed ratio. No licensed Hexaly executable ran locally. We have a single published schedule length per input and no distribution of Hexaly outcomes.

## Matched local comparison

The [previous build](exchanges/control.csv) and the revised build used the same seed 1, executable interface, ten inputs, solve budget and requested parallelism. The control ran separately after the new build. The [prior 30-second study](dense/million-30-summary.csv) used a different budget and is excluded from the following ratios.

| Mean over LTA81–90 | Previous | Revised |
|---|---:|---:|
| HXM setup | 5.561 s | 0.449 s |
| Solve | 10.437 s | 10.276 s |
| Output | 0.584 s | 0.361 s |
| Process wall time | 16.719 s | 11.390 s |
| Makespan | 908,254.0 | 858,052.1 |
| Passes across four workers | 373.1 | 1,338.8 |

The ratio of mean setup times is **12.38×**. Mean process wall time fell 31.9%. All ten makespans improved. Averaging each case’s relative change gives a 5.523% reduction. The two builds count different neighborhoods per pass. Timing variation includes cache warmth, allocator behavior, background load and worker scheduling. Other local builds and tests overlapped parts of the primary run. The old and new adapters are identical. Setup measures parsing, input, binding, model construction and parameters. It excludes the later search-specific graph recognition.

**How much did sharing matter?** With [peer ranking disabled](exchanges/no-guide.patch), [four independent workers](exchanges/independent/control.csv) still beat every published Hexaly 16 makespan at seed 1. The [guided portfolio](exchanges/guide.csv) won nine local comparisons, lost LTA90 by 395 units and averaged 0.310% shorter schedules. Independent workers completed 973 passes on average versus 1,339 for the guided run. The independent run overlapped the offline replay. Different throughput and a single timed seed make the marginal effect of sharing uncertain. The evidence supports the dependency-aware sweep even without communication.

## All 332 inputs

The other 322 instances have no corresponding entries in Hexaly’s ten-case table. This separate comparison uses the Hexaly **14.0** column throughout the [independent 332-case study](https://www.mdpi.com/2227-7390/14/12/2179) and [workbook](https://github.com/fjyuraszeck/CP-Benchmark). The study used an Intel i7-10750H, 12 threads and a 600-second cap. Each percentage below averages 100 × (Kortral / published − 1). Each run is weighted equally. The [CSV](exchanges/summary.csv) also reports shapes and separate budgets. For these percentages a negative value indicates a shorter Kortral schedule.

| Seed | Shorter | Equal | Longer | Mean difference | Kortral proofs |
|---|---:|---:|---:|---:|---:|
| 1 | 179 | 125 | 28 | −0.732% | 146 |
| 17 | 163 | 125 | 44 | −0.604% | 143 |
| 43 | 163 | 123 | 46 | −0.568% | 144 |
| All 996 runs | 505 | 373 | 118 | −0.635% | 433 |

Across unique instances, 139 proved optimal on all seeds, four on two seeds, eight on one and 181 on none. TA73 reached the proven 5,568 on each seed. Seeds share deterministic initialization and one worker uses a deterministic exchange policy until peer guidance affects ties. These are repeated observations on the same public inputs. The LTA81 and LTA88 development pilots are excluded.

For the 322 smaller cases, seed 1 compared with the [archived prior seed](dense/comparison.csv) gave 46 shorter, 209 equal and 67 longer schedules. The mean change was +0.013%. All ten 100 × 1,000 shops were longer by 0.151% on average. These cases use the earlier search code, with a different result adapter and a timed portfolio. That historical comparison cannot isolate a search regression. The million-operation improvement does not generalize to these smaller jobs.

## Dependency-aware exchanges

The [previous batch search](19-industrial.md#search-design-and-invariants) judged swaps using one snapshot. Machine-disjoint changes can still interact along a job. If an earlier change delays the job arriving at the next machine, the old estimated saving can disappear. The [Rust implementation](../src/search/shop/dense/wave.rs) rebuilds a topological order while making the decisions. The [dispatcher](../src/search/shop/dense.rs) selects this path from 250,000 tasks through the 32-bit index limit, after checking eligibility for the specialized long-route delay search.

**Feasibility invariant.** Each operation has at most one job predecessor and one machine predecessor. The ready queue contains tasks with zero outstanding predecessors. When removing x, consider its machine successor y. Exactly one remaining dependency at y means that only the machine arc from x is unresolved. Both job releases are therefore known. If another path from x to y existed, the final predecessor on that path could not have completed yet. A parallel job arc from x to y also counts separately and blocks the swap.

If y wins, replace p → x → y → z by p → y → x → z and emit y in this queue position. The incoming machine edge of z still contributes one. The edge from y now releases x. Every emitted job and machine successor loses exactly one incoming edge per completed arc. This preserves a topological prefix, including when x moves past several tasks. Reverse sweeps apply the same argument with all edges reversed. The readiness test is repeated for every exchange.

**Score.** Let F be the current machine availability, R the job release and P the duration. For an order (x,y), compute

```text
X = max(F, R[x]) + P[x]
Y = max(X, R[y]) + P[y]
score(x,y) = max(X + job_tail[x], Y + max(job_tail[y], machine_tail[z]))
```

The opposite direction’s tails come from the last completed pass. The current releases include all moves already committed in this pass. Compare the two scores and prefer a strict decrease. The order from a peer with a shorter schedule may break equal scores. This is a heuristic because later changes can affect the tails. The reverse traversal computes exact complementary labels on the new order. Only the best complete order survives, with a fresh ordinary topological evaluation and the common full HXM check before publication.

**Parallelism and storage.** Four private workers alternate directions and vary dispatch, near-critical cutoffs and sampling rates. Every 16 passes a timed worker tries a nonblocking lock to share a better vector of finish times or import a stronger one by original task index. Fixed-work runs skip sharing. Each worker serializes dependent edits within its own sweep. The implementation never mutates a common machine order. A missed or stale snapshot influences tie-breaking only.

Each pass takes O(N) work and O(N) space. A 32-byte vertex packs two job links, two machine links, two labels, duration and outstanding count. Index zero supplies the empty boundary. Initial topological numbering groups tasks that become available together. The best compact successor array costs four bytes per operation. Only the winning array needs conversion to the full bidirectional links. The model, dispatch, verification, worker copies and auxiliary arrays have additional costs. The [earlier Metal measurement](19-industrial.md#cpu-and-gpu-experiment) concerned frozen scores. This implementation stays on CPU.

## HXM compilation

The [matrix compiler](../src/hxm/dense/matrix.rs) specializes syntax and array shapes without looking at instance IDs, known solutions or file hashes. The previous interpreter repeatedly formatted indexed names, looked up the same endpoints and allocated temporary values for each scalar operation.

1. Recognize the rectangular read-and-scatter loop. Read route keys once, convert from one-based indices and scatter processing times into a contiguous array. A repeated or out-of-range key restores the reader position and loop charge before scalar interpretation.
2. Sum the known rectangle in scalar row order. For invariant mandatory intervals, reserve graph space, retain the original decision labels and address each [interval pair](../src/hxm/dense.rs) by a base index and stride. A later write can materialize the indexed environment.
3. Emit the same difference, equality and precedence nodes in declaration order. Check route indices before fast lowering. Resolve a [machine column](../src/hxm/machine.rs) by stride while keeping the native permutation constraint and all graph dependencies.
4. Charge both outer and inner loop visits, including the shorter precedence loop. The default two-million-visit budget is unchanged. These trusted million-task examples use `--expansion-limit 10000000` or `Template::bind_with_limit`. The per-list cap remains 100,000.

Unsupported patterns retain the interpreter. Flexible assignments, calendars and general HXM compatibility remain outside this fixed-route search specialization.

## Reproduction

Follow [spec 15](15-frontier.md#reproduction) for the pinned archives, workbook and Python dependencies. Run from the project root with assertions enabled. The [runner](../scripts/exchanges.py) uses the same [industrial adapter](../examples/industrial.rs) on every instance. All primary solves request four workers, 10,000 starts and 250 million probes as ceilings. Three solves can run concurrently. The ten 1,000 × 1,000 instances get ten seconds, all others one second. Timed reruns can differ.

The [primary orders](exchanges/runs.jsonl.gz), [previous orders](exchanges/control.jsonl.gz) and [independent worker orders](exchanges/independent/control.jsonl.gz) store the actual model output. The Python [checker](../scripts/bottleneck.py) verifies permutations, reconstructs job and machine edges, rejects cycles and recomputes the earliest makespan. The audit requires complete case and seed coverage, consistent status, plausible bounds and matching published identities. The replay independently establishes feasibility and schedule length. It relies on the Rust proof engine for search exclusions.

[Wave tests](../src/search/shop/dense/wave.rs) compare both labels with a fresh reconstruction after each of 320 passes, including zero durations, random peer rankings and truncated work. They also test an alternate path that forbids a swap and translation between worker numberings. [Compiler tests](../tests/frontend.rs) compare filtered scalar execution, cursor recovery, visit limits, mutable arrays and variant bounds. All 109 Rust tests passed in debug and release, along with [33 original HXM checks](exchanges/quality.csv).

```sh
set -e
cargo fmt --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo test --locked --offline --release
cargo build --release --locked --offline --example industrial --bin kortral
python3 -B scripts/vendor.py --check-quality
python3 -B scripts/exchanges.py specs/exchanges
python3 -B scripts/guide-check.py specs/exchanges | diff - specs/exchanges/guide.csv
```

For new measurements build two scratch controls with the [source delta](exchanges/changes.patch) and [guide switch](exchanges/no-guide.patch). The [source signatures](11-frontend.md#reproduction) for the Rust 1.95.0 builds are `9b9cff97019a3f126c19b275e11ffd17cfefb1315d57fcdae58c5a062327500b` for the preceding build and `5c0ddfe03be98816c043084c11eec28920ee5b1f29cecb38835e89aea2a0d0bd` for this one.

```sh
set -e
run=$(mktemp -d tmp/exchanges.XXXXXX)
for name in old independent
do
    mkdir -p "$run/$name/examples"
    cp -R Cargo.toml Cargo.lock src "$run/$name/"
    cp examples/industrial.rs "$run/$name/examples/"
done
(cd "$run/old" && git apply --no-index -R ../../../specs/exchanges/changes.patch)
(cd "$run/independent" && git apply --no-index ../../../specs/exchanges/no-guide.patch)
for name in old independent
do
    cargo build --release --locked --offline --example industrial \
        --manifest-path "$run/$name/Cargo.toml" --target-dir "$run/$name/target"
done
python3 -B scripts/exchanges.py "$run/sample" --run
python3 -B scripts/exchanges.py "$run/sample" --run --before "$run/old/target/release/examples/industrial"
python3 -B scripts/guide-check.py "$run/sample" --binary "$run/independent/target/release/examples/industrial" > "$run/guide.csv"
python3 -B scripts/exchanges.py "$run/sample"
```
