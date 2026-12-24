# 21 · Machine and job relaxations for optimality certification

19 December 2026 · [Previous build](20-exchanges.md) · [332 comparisons](relaxation/comparison.csv) · [Summary by shape](relaxation/summary.csv) · [Rust changes](relaxation/changes.patch) · [Reproduction](#reproduction)

[Spec 22](22-congestion.md) extends the square-shop proof procedure. Before rebuilding the version measured here, reverse the [congestion delta](congestion/changes.patch) in a scratch copy.

**LTA23 and LTA29 now have matching schedules and independently checked lower bounds on all three seeds.** The new solver closed 438 of 996 runs, up five. On 100 × 100 shops, schedules averaged 1.06% shorter. None of those shops reached optimality. Across all 332 inputs the mean gap widened slightly. [See the full results](#benchmark-results).

## What changed

A feasible schedule gives an upper bound U on the minimum finishing time. Dropping constraints gives an easier problem whose minimum is a lower bound L. The solver can prove optimality when a verified schedule reaches L. The new code uses two complementary ways to drop constraints. Keep one machine when its tasks cannot be interrupted. Keep a few jobs when the same jobs compete on several machines. Both methods apply to recognized fixed-duration job shops in the existing HXM path.

## Two certificates you can check by hand

The previous build found a schedule of **508,161** on LTA23 but only proved 507,968. On LTA29 it returned **511,307** on each seed and proved 510,741. The new optima certified here are **508,161** and **511,213** respectively. These are new closures for this build compared with [spec 20](exchanges/runs.csv). We make no claim of priority.

Take a candidate finishing time H one unit below the achieved schedule. Each job can wait at most H minus its total processing time. If an earlier operation must wait, every subsequent operation of that job inherits at least that much delay relative to a schedule with no waiting. The [input-derived table](relaxation/proofs.csv) uses one-based job and machine numbers and half-open intervals. The [checker](../scripts/relaxation.py) reconstructs the intervals and enumerates all orders on the named machines. No reference objective, instance name or proof hint enters the solver.

**LTA23.** At H = 508,160, job 9 has 192 units of slack and job 7 has 724. On machine 276 their earliest intervals are [315401, 315671) and [314946, 315879). Running job 9 first forces job 7 to wait at least 725. Running job 7 first forces job 9 to wait at least 478. Both exceed the available slack. This single conflict explains the entire 193-unit increase in the machine bound.

**LTA29.** At H = 511,212, jobs 4 and 2 have 757 and 1,288 units of slack. Both visit machine 145 before 99.

| Machine | Job 4 without waiting | Job 2 without waiting | Consequence |
|---|---|---|---|
| 145 | [357463, 358355) | [357538, 358257) | Job 2 first would delay job 4 by 794. Job 4 must go first, delaying job 2 by at least 817. |
| 99 | [471174, 472066) | [470260, 471115) | Job 4 first would delay job 2 by 1,806. Job 2 must go first. |

Job 2 therefore finishes on machine 99 no earlier than 471,115 + 817 = 471,932. That forces job 4 to wait at least 758 units, one more than it has. Either machine alone misses this contradiction. This is why following delay through a job is useful.

The [saved schedules](relaxation/runs.jsonl.gz) supply the other half of each proof. Python replays them from the original processing times. A separate [public API check](relaxation/certificates.csv) reads the seed 1 machine orders back into Rust and confirms both optima with zero global branch nodes. The bounded work inside the relaxations is charged to initialization time.

## How the bounds work

[Stage measurements](relaxation/bounds.csv) hold the instance fixed and record the successive lower bounds before global search. Single-machine branching improves five of 332 bounds. Job projection improves 22 on top of that, including three of the same cases. The union is **24 distinct inputs**. For example LTA10 moves from 7,249 to 7,439 to 8,277. The old exact solver could already prove 8,481 there. Better initialization and extra end-to-end proofs measure different effects.

### One bottleneck machine

For each operation use its job prefix as release r, its duration p and its job suffix as delivery q. Retain capacity on just one machine. The old [load bound](../src/search/shop.rs) considers sets of operations with a common minimum release and delivery. It can miss the cost of having to run a long operation in one piece. A ten-unit operation available immediately and a two-unit operation released at four with delivery six illustrate the issue. The load bound is 12. The two possible orders cost 18 and 16.

The [bounded solver](../src/search/shop/relax.rs) follows [Carlier’s one-machine approach](https://www.sciencedirect.com/science/article/pii/S0377221782800076). Dispatch the largest available delivery first. In the uninterrupted block ending at the last critical delivery, choose the last task c whose delivery is smaller than that endpoint's. Without such a task the block's load proves the dispatch value. Otherwise let K be the rest of this block after c. Write r(K) and q(K) for the minimum release and delivery in K and p(K) for its total duration.

* If c follows all of K, raise its release to at least r(K) + p(K).
* If c precedes all of K, raise its delivery to at least p(K) + q(K).
* If c is between two members of K, the elapsed work gives at least r(K) + p(K) + p(c) + q(K).

Take the minimum across the alternatives, retaining the inherited floor and valid subset bounds. A dispatch cost only caps this search. An unfinished alternative still contributes its lower bound. Taking the maximum across machines is safe because every real schedule must respect every one of those machines.

Each dispatch uses a sort and heap, O(w log w) for width w. Each machine gets 48 branch expansions through width 256, six through 2,048 and zero above. Beyond 120,000 operations only the 16 most loaded machines get this additional search. Artificial dates use 64-bit arithmetic. The recognizer checks the total horizon. Zero-duration shops retain the previous load bound.

### Several complete jobs

[Brucker and Jurisch](https://www.sciencedirect.com/science/article/pii/037722179390174L) studied a geometric two-job relaxation. Our [implementation](../src/search/shop/relax.rs) instead tests a cap with delay variables on the two through six longest jobs for shops with at least four machines. For a no-wait start r and job length P, a retained operation has start r + d with 0 ≤ d ≤ H − P. Delays never decrease down the job.

Sort each machine by r and skip pairs whose possible windows cannot overlap. Keep only endpoints of the remaining pairs, linking successive endpoints on each job. Differences of r preserve all omitted processing. For an oriented pair i before j, push d(j) to at least r(i) + d(i) + p(i) − r(j), then carry the change down job j. Iterate to a fixed point. Branch on a current overlap with little spare time. Both orders must fail to exclude H. Successful projections can still conflict with omitted jobs.

An exponential search followed by bisection spends up to 32 cap trials per job count, sharing 2,000 propagation scans. Proof attempts stop above 1,024 pairs or depth 192. Unknown outcomes preserve the last certified bound. Projection construction uses linear storage in the selected operations plus retained pairs, with an absolute cutoff at 4,096 pairs. The branching search can take exponential work without these guards.

The [long-route repair](../src/search/shop/dense/delay.rs) also tries a feasible delay vector when the integer average machine width is at most 16. It tries the whole job set if small enough, then subsets of six, four and two, with 512 scans per attempt. The full schedule is rebuilt and scored before publication. Failure during repair never raises a bound.

## Medium square shops

On the ten 100 × 100 inputs neither static relaxation improved the initial load bound. The many job chains leave enough room when considered in small groups. The new [root procedure](../src/search/shop/proof.rs) brings all machines back into the model. It propagates pair orders, forced predecessors and edge finding in both directions. Each tightening travels immediately along its job. No search tree is allocated below the root. In [external certification](../src/search/shop/certify.rs) the same procedure runs after validating the machine order.

For 8,193–16,384 operations, at most 256 machines, sum of squared widths at most 1,200,000 and total processing at most one quarter of the unsigned 32-bit range, try the current lower bound first. If it fails, probe up to seven more caps in the next 1/32 of the bound. Each probe gets four machine visits per machine on average. Surviving propagation or exhausting a budget never proves feasibility. Only a contradiction can raise L. Seed 1 saw gains on LTA41 (+1), LTA43 (+209), LTA47 (+62) and LTA48 (+228). [External certification](relaxation/certificates.csv) reproduced these increments.

Running propagation before launching the whole portfolio delayed all four searches in development trials. In the [dense path](../src/search/shop/dense.rs), worker zero now probes after dispatch on the ordinary machine-order path. Other workers can keep improving the incumbent. The full tree retains its previous 8,192-operation guard.

For shops above 8,192 and below 250,000 operations with a job-to-machine ratio between 1/2 and 2, workers alternate single critical-path tabu moves with batches around the best order. Many paths are almost tied. Shortening just the longest one can immediately expose the next. Every 90, 140, 180 or 240 steps, depending on worker, revisit machine arcs within 2%, 1%, 0.5% or 0.25% of the current length. Try moving either end of a segment of up to six tasks to the other end. A segment summary scores each extension in constant time. Sample one quarter of promising proposals and require intact internal links. A scratch schedule is reused. Only a fresh topological evaluation can accept a batch. Cyclic batches are discarded, and only a verified improvement replaces the incumbent.

## Benchmark results

We paired every [run](relaxation/runs.csv) with the [spec 20 archive](exchanges/runs.csv) by input and seed. The 242 classical and 90 large inputs used seeds 1, 17 and 43, four workers per solve and three concurrent solves on a 16-core Apple M4 Max with 128 GB RAM. Each solve had a cooperative one-second limit except the ten million-operation inputs, which had ten seconds. The ceilings were 250 million probes and 10,000 starts. Timings include scheduling variation. The historical runs used the same settings but took place separately. Development used cases from this public suite, so this measures performance on known inputs.

The gap is the average of 100 × (U − L) / U over individual runs. It measures the remaining uncertainty about the optimum. The schedule change averages 100 × (new U / old U − 1) over matched pairs. Every seed counts. Lower values are better for both measures.

| Shape | Runs | Proofs before → now | Mean gap before → now | Schedule change |
|---|---:|---:|---:|---:|
| All | 996 | 433 → 438 | 5.105% → 5.130% | +0.011% |
| Classical | 726 | 282 → 283 | 4.296% → 4.360% | +0.052% |
| Large | 270 | 151 → 155 | 7.280% → 7.200% | −0.098% |
| 10 × 1,000 | 30 | 24 → 30 | 0.015% → 0% | −0.002% |
| 15 × 15 | 45 | 12 → 12 | 2.224% → 2.400% | +0.022% |
| 20 × 20 | 72 | 0 → 0 | 9.808% → 9.901% | +0.054% |
| 100 × 100 | 30 | 0 → 0 | 26.616% → 25.769% | −1.060% |
| 1,000 × 1,000 | 30 | 0 → 0 | 36.339% → 36.392% | +0.082% |

**Each seed certified 146 of 332 inputs**, compared with 146, 143 and 144 previously. Proofs on all three seeds rose from 139 to 141 instances. LTA23, LTA29, TA63 and TA75 joined that group. ORB03 and LTA77 dropped out. The number certified at least once stayed at 151. LTA23, LTA29 and TA71 replaced LTA72, ORB01 and TA51. These are observed outcomes under a time limit. They do not invalidate earlier proofs.

The aggregate mean gap widened by 0.025 percentage points. Final lower bounds rose on 56 pairs, tied on 838 and fell on 102. Schedules improved on 181, tied on 569 and worsened on 246. The 10 × 1,000 group finished in 0.044 seconds per process on average, down from 0.227 seconds with six additional early proofs. Better starting bounds can leave less time for global proof search, and the stopping time affects the last completed proof step. The smaller 15 × 15 and 20 × 20 groups still use the prior search with the new initial bounds. Both regressed slightly. This study cannot isolate the cost of initialization from run-to-run variation. On the one-second group the process averaged 0.620 seconds including early finishes, and the longest solve took 1.226 seconds. On the ten-second group the process averaged 11.205 seconds and the longest solve took 10.418 seconds. The runner measures launch through output and teardown, excluding later Python replay.

### The ten 100 × 100 cases

The 30 matched runs improved in 29 cases. The exception was LTA46 at seed 1, up 35 units from 83,754. Every instance improved on its three-seed mean. The mean lower bound rose only 50 units, from 62,430.8 to 62,480.8. The mean schedule fell 902.8 units, from 85,076.1 to 84,173.2. Most of the gap reduction came from finding shorter schedules. This family still needs bounds that capture congestion across more machines and jobs.

| Input | Previous L | New L | Previous mean U | New mean U | Published Hexaly 14 L | Published Hexaly 14 U |
|---|---:|---:|---:|---:|---:|---:|
| LTA41 | 62485 | 62486 | 85264.3 | 84267.3 | 62521 | 82919 |
| LTA42 | 62367 | 62367 | 84893.7 | 83506.7 | 62741 | 83057 |
| LTA43 | 60958 | 61167 | 83854.7 | 83054.0 | 61197 | 83628 |
| LTA44 | 64165 | 64165 | 86145.3 | 85251.3 | 64449 | 86383 |
| LTA45 | 61003 | 61003 | 84960.7 | 83855.7 | 61340 | 84430 |
| LTA46 | 60706 | 60706 | 84298.7 | 83708.0 | 60932 | 84909 |
| LTA47 | 63353 | 63415 | 84662.7 | 84136.3 | 63641 | 87361 |
| LTA48 | 62426 | 62654 | 85850.0 | 84736.7 | 62989 | 84786 |
| LTA49 | 62220 | 62220 | 86098.0 | 85554.7 | 62370 | 86101 |
| LTA50 | 64625 | 64625 | 84732.7 | 83661.7 | 64866 | 84993 |

The [332-case study](https://www.mdpi.com/2227-7390/14/12/2179) and [workbook](https://github.com/fjyuraszeck/CP-Benchmark) report Hexaly **14.0** with 600 seconds on an Intel i7-10750H. On 100 × 100 the new Kortral means are shorter on eight inputs, averaging 0.787% shorter across the 30 comparisons. Hexaly's lower bounds are stronger on all ten. Neither set of results certifies any of these ten. Both solvers close LTA23 and LTA29. The workbook has 116 matching lower and upper bounds for Hexaly across all 332 inputs. Comparisons with a single published run should use single-seed counts.

The [Hexaly 16.0 comparison](https://www.hexaly.com/benchmarks/hexaly-vs-cp-optimizer-vs-or-tools-on-the-job-shop-scheduling-problem-jssp) uses only the [ten million-operation targets](dense/vendor.csv), measured on a Ryzen 7 7700 at ten minutes. All 30 Kortral schedules remained shorter by 1.911% on average. They averaged 0.082% longer than the prior Kortral build, with unchanged lower bounds. None was certified. Different hardware, execution budgets and trial counts preclude a speed comparison. We did not run a licensed vendor solver.

## Reproduction

Follow [spec 15](15-frontier.md#reproduction) for pinned data and Python dependencies. The unmodified [HXM template](https://www.hexaly.com/templates/job-shop-scheduling-problem-jssp) runs through the [industrial adapter](../examples/industrial.rs). The Rust 1.95.0 [source signature](11-frontend.md#reproduction) is `46d8664a74cfcc156719adb1923dbfe3169ea29e4c491098c88fab0be12f47af`. Reverse [changes.patch](relaxation/changes.patch) in a scratch copy to recover the spec 20 source. The [previous raw results](exchanges/runs.csv) are the paired baseline.

All 113 Rust tests passed in debug and release. The [new tests](../src/search/shop/relax.rs) check 700 single-machine problems against permutations, including early exits, 300 complete small projections against interleavings, a nonpreemption example with large dates and an interrupted 92 × 92 pipeline with a known schedule. Existing tests include 400 exhaustive small-shop comparisons. The [33 original HXM cases](relaxation/quality.csv) passed.

The [audit](../scripts/relaxation.py) uses the [replay routine](../scripts/bottleneck.py) to reconstruct each job and machine edge from actual model output. It checks every permutation, counts vertices to reject cycles and recomputes the makespan. It checks all seed pairs and ensures no lower bound from either build exceeds the shortest corresponding archived schedule. Replay independently checks feasible schedules. The two short proofs above have a separate independent lower-bound check. For other exclusions we rely on the Rust proof engine.

Run from the repository root with Python assertions enabled.

```sh
set -e
cargo fmt --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --offline --locked
cargo test --offline --locked --release
cargo build --release --offline --locked --example industrial --example certify --bin kortral
python3 -B scripts/vendor.py --check-quality
python3 -B scripts/relaxation.py specs/relaxation
python3 -B scripts/relaxation.py specs/relaxation --certify target/release/examples/certify
```

For a fresh study, keep the diagnostic build separate. A preliminary batch picked up diagnostic logging through a shared Cargo target directory. We excluded that entire batch and repeated all runs using a dedicated copy of the release executable. Its local SHA-256 was `de8ece5217fff67d5c3510eae30b1624c17856200b79dcc5f0954bd8fdae8d99`. The [instrumentation patch](relaxation/bounds.patch) prints successive bounds on one worker with a zero-second search limit. These 332 initialization checks are separate from the timed runs.

```sh
set -e
run=$(mktemp -d tmp/relaxation.XXXXXX)
mkdir -p "$run/diag/examples" "$run/bin"
cp target/release/examples/industrial target/release/examples/certify "$run/bin/"
cp -R Cargo.toml Cargo.lock src "$run/diag/"
cp examples/industrial.rs "$run/diag/examples/"
(cd "$run/diag" && git apply --no-index ../../../specs/relaxation/bounds.patch)
cargo build --release --offline --locked --example industrial \
    --manifest-path "$run/diag/Cargo.toml" --target-dir "$run/diag/target"
python3 -B scripts/relaxation.py "$run/results" --bounds "$run/diag/target/release/examples/industrial"
KORTRAL_EXAMPLES_DIR="$PWD/$run/bin" python3 -B scripts/exchanges.py "$run/results" --run
python3 -B scripts/relaxation.py "$run/results" --certify "$run/bin/certify"
python3 -B scripts/relaxation.py "$run/results"
```
