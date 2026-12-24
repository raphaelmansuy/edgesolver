# 10 · Search work, memory traffic and hardware acceleration

19 December 2026 · [Market baseline](09-market-assessment.md) · [Search contract](03-engine.md) · [Raw evidence](cache/) · [Audit script](../scripts/cache-report.py)

The [follow-up experiment](11-frontend.md) implements the first priority below and uses this study’s optimized build as its baseline. It includes process launch, HXM rendering and JSON output.

The job-shop recognition, search and proof rules below describe that earlier build. See [13](13-job-shop.md) for the current implementation, including zero-duration terminal operations and stronger bounds.

## What crossed 1,000×

**Two of four matched-target job shops exceeded 1,000× in the solve call.** Both builds received the same makespan threshold. Including HXM preparation, the largest matched-target improvement was **414×**. No result here establishes a 1,000× advantage over a competing solver.

All elapsed times in the table are milliseconds. The [target runs](cache/targets.csv) used the previous Kortral 0.2.0 source and this checkout on the same M4 Max. The previous build returned a feasible schedule at each target. The new build also proved optimality for the three Lawrence instances. FT06 remains a feasible literature match.

| Job shop | Target | Previous solve | New solve | Solve ratio | Previous setup + solve | New setup + solve | Combined ratio |
|---|---:|---:|---:|---:|---:|---:|---:|
| LA01 | 666 | 171.096 | 0.0833 | 2,054× | 171.761 | 0.870 | 198× |
| LA06 | 926 | 36.231 | 0.0538 | 673× | 37.244 | 1.597 | 23× |
| LA11 | 1222 | 664.679 | 0.1195 | 5,562× | 666.236 | 1.610 | 414× |
| FT06 | 55 | 20.427 | 0.1597 | 128× | 20.858 | 0.567 | 37× |

These four cases were selected after establishing that both builds reach their targets. LA31 was excluded from this ratio because the previous build missed 1784. The [additional runs](cache/extra-profile.csv) retain that miss. All other tests below ran without supplied targets. Wall-clock microbenchmarks are sensitive to CPU scheduling and compiler changes. There were five warm repetitions of seed 0 per variant, not five independent random searches.

**Where the work went.** LA11 took 27,146 old schedule constructions to reach 1222. The new kernel needed 87 probes including local reversals. Removing most of the search combined with cheaper evaluation. On LA06 the first priority order already reached the machine workload bound. Even an infinitely fast solve could not eliminate the cost of parsing a new file. Reuse a compiled model for experiments that change only search options.

## Quality under the same one-second request

The [69-run replay](cache/replay.csv) used the [original market inputs and independent checker](09-market-assessment.md#measurement-contract), one worker, seeds 1–3, and the same setup and budget conventions. We reused the recorded peer measurements, so small differences between peers and this run should be treated cautiously. All 69 assignments passed the checks. This is a development set.

| Family | Previous mean gap | Current mean gap | Recorded peer mean gaps | Current reference hits | Current proofs |
|---|---:|---:|---|---:|---:|
| Job shop | 9.442% | **1.741%** | CP-SAT 3.437% | 6/24 | 3/24 |
| CVRP | 28.345% | **0.527%** | HGS 0.113%, PyVRP 0.658% | 4/21 | 0/21 |
| Single knapsack | 0.00000154% | **0%** | RECORD 0%, OR-KP 0% | 24/24 | 24/24 |

A lower mean can coexist with fewer exact answers. CP-SAT proved 12/24, versus our 3/24. HGS reached the routing reference 10/21 times and remains the stronger baseline. RECORD still solves the large knapsacks substantially faster. The CVRP comparison temporarily removes the fleet objective to match the published distance metric. All [33 existing compatibility runs](cache/vendor.csv) and [12 additional runs](cache/additional.csv) used unchanged vendor scripts, including fleet priority where specified. The additional runs cover LA06, LA11, LA31 and A-n39-k5, A-n45-k6, A-n60-k9 at one and four workers. They returned identical objectives across worker counts. Route lengths were 822, 944 and 1354 respectively.

## Fixed iteration ceiling and allocations

[Main profile](cache/profile.csv) and [additional profile](cache/extra-profile.csv) used 100,000 probes as a ceiling, 12 starts, seed 0, no threshold and no wall deadline. One probe has different costs across algorithms. This table reports the actual work completed, including early proof and method-specific stopping. Ratios are previous divided by current medians.

| Instance | Objective before → after | Solve ms before → after | Solve ratio | Setup + solve ratio | Allocation requests before → after | Cumulative requested MB before → after |
|---|---|---|---:|---:|---|---|
| LA01 | 666 → 666 | 450.54 → 0.094 | 4,774× | 435× | 557,559 → 236 | 330.22 → 0.091 |
| LA06 | 926 → 926 | 924.60 → 0.054 | 17,162× | 469× | 555,280 → 285 | 497.32 → 0.075 |
| LA11 | 1222 → 1222 | 1473.74 → 0.118 | 12,516× | 905× | 553,611 → 404 | 664.44 → 0.192 |
| LA31 | 1967 → 1784 | 6010.07 → 2.284 | 2,631× | 792× | 857,600 → 1,268 | 2008.79 → 2.147 |
| FT06 | 55 → 55 | 239.97 → 0.783 | 307× | 202× | 623,860 → 169 | 235.85 → 0.043 |
| KP 10k/1 | 4092641 → same | 1.833 → 1.270 | 1.44× | 1.05× | 10,971 → 10,970 | 3.60 → 2.95 |
| KP 100k/1 | 40686622 → same | 38.69 → 18.86 | 2.05× | 1.13× | 109,165 → 109,164 | 53.27 → 28.10 |
| A-n33, one worker | 5 / 673 → 5 / 661 | 221.02 → 280.97 | 0.79× | 0.79× | 305,535 → 1,237 | 513.73 → 1.15 |
| A-n33, four workers | 5 / 673 → 5 / 661 | 221.02 → 71.41 | 3.10× | 3.01× | 305,535 → 1,436 | 513.73 → 2.88 |

**Regression and tradeoff.** The new one-worker route search spent 27% longer on A-n33 despite requesting about 448 times fewer bytes. Each probe now does more useful work and reaches 661 instead of 673. With the new algorithm held constant, four workers took 71.41 ms versus 280.97 ms at one worker, a 3.93× reduction with the same fleet and distance. Different work partitions may find different solutions.

[Instrumentation](../examples/profile.rs) uses the same adapter in both builds. Each timing trial compiles from in-memory text and then solves. Solve includes verification and construction of the returned decision map. Setup plus solve is the median of per-run sums. File reads, process launch, HXM output and JSON serialization are outside these clocks. Each build ran in a separate block, previous first. We discarded trial zero for timing and counted allocation requests separately in a fresh process. The counter sums alloc, alloc_zeroed and the new size on realloc during solve only. It measures cumulative requests, including discarded buffers. It does not measure peak resident memory, bytes moved by hardware, cache misses or energy.

## Why the algorithms work

### Job shop — eliminate moves before making them faster

The [recognizer](../src/search/shop.rs) checks fixed positive integer durations, zero release bounds, a sufficient horizon, predecessor and successor chains, complete machine permutations, corresponding endpoint indices on every adjacent constraint, and exactly one terminal per job in the maximum objective. Every task must reach one such terminal. Unsupported forms fall back to the older path.

A machine with load L needs at least L time units. A job of total duration J needs at least J. With zero releases, the maximum of these sums is a valid lower bound. A feasible schedule reaching it certifies optimality. A supplied threshold alone never proves optimality.

A schedule graph stores two successors per operation. Given a machine order, a topological pass computes earliest completion as duration plus the larger predecessor completion. Incomplete traversal signals a cycle. Only a reversal on a critical path can shorten that particular path. We sample a path and favor boundary moves on tight machine blocks, occasionally examining interior moves. A short tabu tenure discourages immediate reversal. The first conflict set favors most work remaining. Further starts randomize priorities. Compare [Giffler and Thompson](https://doi.org/10.1287/opre.8.4.487) and [Nowicki and Smutnicki](https://doi.org/10.1287/mnsc.42.6.797).

For T tasks, each trial takes O(T) with O(T) scratch. A flip changes a constant number of links. The queue, in-degrees, finish times and candidate list are reused. Only improving schedules need full expression evaluation. Remaining opportunities are incremental longest paths for large shops and stronger bounds for FT10, where the workload bound is weak.

### Routing — compute only changed edges

The [route implementation](../src/search/routes_local.rs) uses integral symmetric distances, a flat i32 edge matrix, cached loads, depot sentinels and 64 or fewer nearest neighbors stored as u16 indices. For 128 customers the 129² edge matrix and neighbor list occupy 82,948 bytes combined, below the measured 128 KiB performance-core L1 data cache on this M4 Max. Other working data and contention still matter. Each worker owns its own search state.

Inserting v between a and b adds d(a,v) + d(v,b) − d(a,b). The inverse prices removal. Symmetry cancels the internal edges of a reversed segment. Prefix loads decide capacity after inter-route tail exchange. These identities give constant-time candidate scores for relocate, exchange, 2-opt and 2-opt*. One complete sweep is O(n²). Accepted moves may still shift a route suffix. Rejected moves need no fresh allocations. Recycled vectors hold trial paths and exchanged tails.

The search removes random or geographically nearby customers and reinserts those with expensive second choices first. Repairing k removed customers costs O(k²n), so the initial construction is batched above 192 customers and subsequent removals are capped at 64. At equal fleet priority, an uphill distance change Δ can be accepted with probability exp(−Δ/T). The scale starts at 12% of mean route distance per customer and cools over 128 iterations. This is a heuristic for escaping local minima with asymmetric proposals, with no equilibrium or convergence guarantee. The original HXM score validates every retained incumbent. The inferred route cost is a search guide. Extra business costs or asymmetric distances need separate handling. A next experiment is [Vidal’s SWAP* neighborhood](https://arxiv.org/abs/2012.10384) with precomputed insertion positions.

### Knapsack — price the proof before allocating the table

Using the scaled upper bound U, pivot weight b and reduced profits from [P4](04-problems.md#p4-capacity-bounds), any solution with value at least t can lose at most U − bt from the fractional bound. A wrong-side item with larger absolute reduced profit would consume more than this entire allowance. Fix it. Start with t = floor(U/b), so the loss allowance is just U modulo b. Only 138 and 124 items respectively remain free on the two 100,000-item cases for that first target.

[The kernel](../src/search/kernels.rs) tries up to four descending targets when at most 512 items survive. A completed miss excludes the target. Otherwise it falls back to testing all strict improvements over the greedy incumbent. Skipping a pass due to time or memory never excludes a target. Traceback now packs 64 decisions per u64. At 80 million cells that limits the traceback to 10 MB, plus the value row, item vectors and model. The worst-case time per pass remains pseudo-polynomial. The 100k/2 result improves from 40,542,538 to the independently certified 40,542,543. [RECORD](https://arxiv.org/abs/2604.05232) motivates future sparse and dominance-based alternatives on harder distributions.

### Facility location — discard distant candidates

[Sorted client rows](../src/median.rs) permit early termination at the second open facility. If the nearest and second nearest distances are a and b, closing the winner adds b − a. For a new site at t, the common delta is min(t,a) − a. Correct the winner’s removal by max(t,a) − b only for t < b. All other entries are zero. With one open facility, using the row maximum as b gives the same result because no replacement can be farther. Sorting costs O(n² log n) once. A sweep takes O(np + Σ rᵢ), where rᵢ is the rank of the second open facility, or n for one facility. Worst case remains quadratic. The additional u32 ranks and i64 correction table cost 4n² + 8np bytes. They trade storage for fewer scattered reads.

### CPU and GPU — choose the parallel work by dependency structure

[Parallel search](../src/search.rs) accepts [hxNbThreads](https://www.hexaly.com/docs/last/modelerreference/standardlibrary/builtinfunctions.html) in the CLI or param function. Default one preserves prior behavior. Zero requests available parallelism. Workers are capped by available parallelism, starts and probe budget. They divide the starts and probes, share one clock and read-only model, use independent random streams and merge in worker order. No synchronization is needed in a move loop. The memory cost grows with worker count. Workers finish independently, so another worker can continue after one finds a proof. Use one worker on small or memory-bound instances. Parallelism applies to route partitions and models combining lists and intervals. Exact enumeration, generic mode, warm starts, zero-time runs and other families stay serial. The supported syntax has local scheduling semantics.

For p-median, the simple CPU kernel streams a flat u16 min-plus matrix using saturating addition. Any unsupported edge or unresolved saturated distance uses the wide CPU path. Nonnegative weights ensure saturating an intermediate value cannot hide a shorter representable path. The optional [Rust Metal backend](../accelerators/metal/src/lib.rs) and [shader](../accelerators/metal/src/closure.metal) use a 16×16 tile per threadgroup and three ordered dispatches per pivot tile. Close the diagonal block, update its row and column, then update all independent remaining blocks. Within a tile the two shared arrays total 1 KiB. Multiple arithmetic updates reuse distances before a write to device memory. The algorithm still does cubic work. [Apple’s compute guidance](https://developer.apple.com/videos/play/tech-talks/10580/) motivates measuring occupancy and bandwidth tradeoffs on actual hardware.

[PMED40 timings](cache/metal.log) on 900 vertices, 16,200 input edges and 90 sites compared graph parsing plus shortest paths, then one CPU descent from seed 0. The two orders alternated. Drop the first pair and take the median of seven. CPU setup took 30.60 ms and GPU setup took 7.00 ms, **4.37×** faster. Total setup plus CPU search fell from 41.17 ms to 17.32 ms, **2.38×** faster. The 71.63 ms initialization cost is separate. With this measurement the crossover is roughly four graphs per initialized backend, with no promise of the same crossover on other devices. The ordinary CLI therefore stays on CPU. No GPU speedup is claimed for routing or scheduling.

The GPU test compares every matrix entry with a scalar implementation on eight sizes, including partial tiles and saturated distances. Both paths returned the same [PMED40 assignment](cache/pmed40.json). [Independent Dijkstra verification](../scripts/cache-graph.py) checked all 900 assignments and cost 5138. This verifies feasibility and cost only. The root library forbids unsafe code. The separate Metal crate has one shared-buffer read after completion, and the profiling example delegates allocation to the system allocator.

## Further experiments ranked by likely return

| Priority | Change | Mechanism | Measurement that would reject it |
|---|---|---|---|
| 1 | Compact HXM lowering and lazy result maps | At 100k items, preparation dominates elapsed time and the returned map still allocates one string per decision. Intern names and build a numeric witness before formatting. | Reject if parsing plus solve plus real output fails to improve or script-visible values change. |
| 2 | Candidate lists for inter-route moves | The existing nearest list guides removal. A bounded candidate list could reduce a full quadratic sweep to O(nk) evaluations at risk of missing distant exchanges. | Hold out larger X cases and reject if equal-time distance or capacity feasibility degrades. |
| 3 | Incremental paths and tighter shop bounds | Maintain earliest and latest times around affected blocks, check affected subgraphs and compare to the full topological pass. | Reject on any bound above a known optimum, cycle mismatch or slower time to 2% on hard cases. |
| 4 | Sparse capacity states and alternate bounds | A small density margin permits fixing. Correlated items can defeat fixing and favor a sparse or bit-parallel state representation. | Compare time, exactness and peak bytes against RECORD using hard inputs. |
| 5 | Batch independent device work | Reuse a compiled Metal pipeline across many graphs. A single dependent local move per command would mostly pay dispatch latency. | Measure cold latency, sustained throughput, energy and peak shared memory. Require identical integer results. |

## Reproduction

From the checkout root, `python3 -B scripts/cache-report.py` audits saved rows and recalculates the figures without solver dependencies. Timings used the [same machine and software as the market study](09-market-assessment.md#measurement-contract). The previous source was the local 0.2.0 package with archive SHA-256 `3b67bcd812240056d6f46b98916f20ed4e4e800c279225332a2ad5c67fc98bdf`. Preserve that baseline before packaging this checkout. The [profile harness](../scripts/cache-profile.py) accepts a directory containing the previous source, manifest and lockfile. The current and previous trees are built with the same release profile. Rebuilding after unrelated changes can alter timings.

Use the [market environment](09-market-assessment.md#replication) and [original example archives](05-validation.md) for replay. No proprietary solver binary is needed. Run these commands after populating the caches.

```sh
cargo test --locked --release
cargo build --locked --release --bin kortral --example market
python3 -B scripts/vendor.py --check-quality > tmp/vendor-new.csv
python3 -B scripts/cache-more.py > tmp/additional-new.csv
tmp/market-env/bin/python -B scripts/cache-runs.py > tmp/replay-new.csv
old=target/package/kortral-0.2.0
python3 -B scripts/cache-profile.py "$old" > tmp/primary.csv
python3 -B scripts/cache-profile.py --additional "$old" > tmp/extra.csv
python3 -B scripts/cache-profile.py --targets "$old" > tmp/target1.csv
python3 -B scripts/cache-profile.py --targets --additional "$old" > tmp/target2.csv
```

The two target runs are stored together in targets.csv with one header. The [additional hashes](../scripts/cache_inputs.py) are checked before reading new cases. For the GPU experiment use a Mac with Metal device access. The Metal crate is a separate project in the source checkout, excluded from the root Cargo package. Its standalone CLI runs both implementations and checks equivalence. Applications can reuse one Backend and call parse followed by Graph::solve to avoid running both paths.

```sh
curl -fsSL https://people.brunel.ac.uk/~mastjjb/jeb/orlib/files/pmed40.txt -o tmp/pmed40.txt
python3 -B scripts/cache-graph.py tmp/pmed40.txt specs/cache/pmed40.json
cargo test --manifest-path accelerators/metal/Cargo.toml --release --locked --lib -- --ignored
cargo build --manifest-path accelerators/metal/Cargo.toml --release --locked
target/release/kortral-metal tmp/pmed40.txt 8 > tmp/gpu.json 2> tmp/metal.log
python3 -B scripts/cache-graph.py tmp/pmed40.txt tmp/gpu.json
```
