# 22 · Congestion bounds and incremental propagation on square job shops

19 December 2026 · [Previous study](21-relaxation.md) · [Stage bounds](congestion/stages.csv) · [332 comparisons](congestion/comparison.csv) · [Summary](congestion/summary.csv) · [Rust changes](congestion/changes.patch) · [Reproduction](#reproduction)

**The mean gap fell on all four targeted square sizes. The number of certified square runs stayed flat.** The full root procedure improved 67 of 77 lower bounds in a separate controlled test. In the timed study, 92 of 231 eligible runs proved optimal, unchanged from spec 21. Across all 996 runs the total fell from 438 to 427. [Results and limitations](#evidence-from-all-332-cases).

## What the bound measures

Suppose every job has to finish by H. An operation i of duration pᵢ needs at least rᵢ time before it and qᵢ time after it. Its start must lie in the closed integer interval [rᵢ, H − qᵢ − pᵢ]. Initially r and q count only the work on that job. Waiting for a different job on one machine can push every later operation of this job forward. The same logic backward in time tightens deadlines on earlier machines.

The [previous relaxation](21-relaxation.md) could isolate one machine or a handful of jobs. The new [Rust propagator](../src/search/shop/proof/congestion.rs) repeatedly applies machine constraints to the same set of job windows. It transfers the delay across machines without adding their workloads together, which would double count time during which the machines run concurrently. A contradiction at H proves a lower bound H + 1. Surviving the test says only that the deductions were insufficient to reject H.

A simple example illustrates the coupling. Three identical jobs each need two time units on A, then three on B, then two on C. Independent machine workloads give at most nine. Even the earliest B task must wait two units, all three B tasks need nine more, and the final job still needs two on C. This proves 13, which the old release/load/delivery calculation already finds. The new step matters when A or C imposes *additional* waiting that differs across jobs. Recompute the machine envelope with those individual delays and carry the resulting restrictions back through every affected job.

## Proof rules

### One machine visit

For a set of mandatory operations sorted by release, let W be total processing and E the earliest completion of the set if this machine is otherwise free. Starting at time t, the earliest possible completion is max(t + W, E). Combining adjacent segments gives

    W = W_left + W_right
    E = max(E_right, E_left + W_right)

A balanced tree stores this summary together with the largest additional duration and largest completion contribution of one optional operation. Each optional maximum keeps the task that attained it. For an optional leaf on the left, its delayed completion carries the entire mandatory workload on the right. For a leaf on the right, the delay can come from that right subtree or from the left completion plus the extra duration. Updating a leaf or computing a summary excluding one leaf takes O(log w) for machine width w.

1. Sort by latest start. At each operation's earliest finish, all other operations with strictly smaller latest starts must precede it. Raise its release to at least their earliest completion.
2. At its latest finish, collect the other tasks with earlier latest starts. If those tasks cannot all finish by its latest start, at least one must follow it. Raise its delivery by using the smallest necessary remaining duration among the candidates as a floor.
3. Sweep deadlines in decreasing order. When the mandatory prefix cannot finish by its common deadline, reject the cap. If a single optional task makes that prefix overload, it must follow the whole prefix. Otherwise all work including that task would have to finish by the same deadline. Raise its release to the prefix completion and remove it from the optional set.
4. Repeat in reverse time with releases and deliveries exchanged.

A directional visit costs O(w log w) time and O(w) reusable storage. Sorting and rebuilding happen on a visited machine. The solver skips machines whose windows have not changed. The [job-chain update](../src/search/shop/proof.rs) stops as soon as an existing bound dominates the proposed change. Repeated changes to a queued machine require one pending entry. This is incremental propagation across machines. The complete proof process can still require exponential search.

### First and last tasks in a congested interval

On each machine select a set S of operations with rᵢ ≥ R and qᵢ ≥ Q maximizing R + W(S) + Q. Every operation of S must run between R and H − Q. Negative slack proves overload. Otherwise the first member must start by H − Q − W(S). The last must finish no earlier than R + W(S).

Check each possible first member by tightening its delivery to Q + W(S) − pᵢ. Mirror this for each possible last member with release R + W(S) − pᵢ. These are necessary timing conditions. They leave other orders free. On a trial, propagate through the whole shop and restore the changed windows in reverse order. An interrupted trial remains a possible choice. If every choice fails, reject H. With one possible choice, impose its necessary timing permanently at this cap. Two survivors suffice to end the test without a deduction.

The implementation considers one high-load set per machine and at most five candidates per side. Selecting the sets costs O(Σ w²) outside the propagation loop. This deliberate limit bounds the cost of screening and is one reason the method does not yet run on the million-operation shops.

### Excluding ranges of start times

Rank tasks by window slack plus machine slack divided by duration plus one, with integer scaling. For start domain [a,b], let d = floor((b − a) / 4). Assume start ≤ a + d. A contradiction permits start ≥ a + d + 1. Test the opposite end symmetrically. The one-unit step depends on integral durations and the existence of an integral earliest schedule for any acyclic machine order. A trial that exhausts its budget gives no exclusion. Failed trials cannot leave a pending machine, a provisional window or a learned clause behind.

### Integration and limits

The [proof controller](../src/search/shop/proof.rs) selects positive-duration shops with 10–128 machines and exactly that many operations on every machine. Memory and horizon limits still apply. On the public data this covers 77 square inputs of sizes 10, 15, 20 and 100. The full set includes one 6 × 6 and ten 1,000 × 1,000 cases outside this path. The root guard on medium instances requires at most 16,384 operations, sum of squared machine widths at most 1.2 million, and a total horizon at most one quarter of the unsigned 32-bit range. The smaller exact path keeps the earlier 8,192-operation and one-million squared-width guards.

* The initial sweep gets 24 machine visits per machine on average. Trial sweeps receive two. Committed endpoint and time-range deductions get four and 16 respectively. The two sizes of portfolio use 32 or eight endpoint trials and up to 40 or four ranked tasks per cap, using the smaller counts above 8,192 operations.
* Up to 14 cap tests start at the lower bound. After a contradiction, bisect toward the upper limit. Surviving windows are reusable only at a tighter cap. Reset everything after an exclusion or interruption. A timed or incomplete probe can miss a stronger bound. Only proved exclusions increase the published value.
* On smaller squares the third worker probes near the current lower bound and can initialize a [fresh learner](../src/search/shop/learn.rs) with deductions for exactly its own cap. Its offset is at most two units below width 20 and five at larger widths, clamped to the available gap. Other workers retain different cap choices. On 100 × 100 one worker screens caps up to the initial bound plus 1/32 of that bound. Its peers continue searching for schedules.
* [External certification](../src/search/shop/certify.rs) validates the supplied permutation and HXM graph first. It budgets root probes against the iteration limit. The [portfolio verifier](../src/search.rs) compares the maximum completed bound with a fully evaluated schedule. Equality is required for optimal status. The root checks do not produce an independently replayable proof log.

## What each stage added

The [diagnostic experiment](congestion/stages.csv) uses a separate [instrumented build](congestion/stages.patch) with no clock cutoff, learning or schedule-guided search. Each method starts from the same static bound L and bisects in [L, L + floor(L/4)] with fresh windows at each probe. The old filter receives four visits per machine on average, the new sweep 24. The difference includes the work budget and filtering rules. Each column is a mean lower bound. Higher is better. The last column counts final bounds strictly stronger than the old root.

| Size | Inputs | Static | Old root | New sweep | With endpoints | With time ranges | Stronger |
|---|---:|---:|---:|---:|---:|---:|---:|
| 10 × 10 | 28 | 3260.89 | 3320.54 | 3386.11 | 3388.46 | 3393.43 | 27 |
| 15 × 15 | 15 | 1150.53 | 1164.33 | 1171.93 | 1172.40 | 1174.80 | 12 |
| 20 × 20 | 24 | 2020.33 | 2035.54 | 2066.04 | 2066.33 | 2067.67 | 22 |
| 100 × 100 | 10 | 62430.80 | 62482.50 | 62553.70 | 62553.70 | 62553.70 | 6 |

The sweep strengthened 62 bounds. Endpoint probes added gains on 11 and time-range exclusions gained on 24, with overlap. For example, TA07 advanced from 1,144 to 1,146 to 1,152 to 1,153. On 100 × 100 the sweep accounted for the entire measured gain. The later tests did not raise a single bound in this group. Old and new versions can both do better during global search. LTA42 illustrates the dependence on cap selection. The separate sweep excluded caps up to 62,443, while the production certificate stopped at 62,367 after the first inconclusive test. A stronger bound from a separate experiment is never substituted into a timed run.

## Evidence from all 332 cases

The [runner](../scripts/exchanges.py) used seeds 1, 17 and 43, four workers per solve, three concurrent solves, 250 million probes and 10,000 starts as ceilings. The cooperative solve budget was one second except for 1,000 × 1,000 cases, which received ten seconds. Hardware was a 16-core Apple M4 Max with 128 GB of memory. Each [new result](congestion/runs.csv) is paired by instance and seed with the [archived spec 21 run](relaxation/runs.csv). We used the same settings. The runs took place separately. Compilation, tests and diagnostic checks overlapped parts of the new study. Timing and worker interleavings can change outcomes. The inputs were also used in development.

The gap averages 100 × (U − L) / U over all runs, with U the verified schedule length and L the certified lower bound. The last column averages 100 × (new U / previous U − 1). The groups overlap. The 77 eligible cases include the four sizes shown individually. All squares also include 6 × 6 and 1,000 × 1,000.

| Group | Runs | Proofs before → after | Gap before → after | Higher / tied / lower L | Schedule change |
|---|---:|---:|---:|---:|---:|
| 10 × 10 | 84 | 80 → 80 | 0.0635% → 0.0465% | 3 / 79 / 2 | 0.000% |
| 15 × 15 | 45 | 12 → 12 | 2.4005% → 2.2262% | 21 / 18 / 6 | +0.047% |
| 20 × 20 | 72 | 0 → 0 | 9.9012% → 9.6048% | 57 / 4 / 11 | −0.055% |
| 100 × 100 | 30 | 0 → 0 | 25.7694% → 25.7229% | 15 / 12 / 3 | +0.007% |
| Eligible squares | 231 | 92 → 92 | 6.9235% → 6.7849% | 96 / 113 / 22 | −0.007% |
| All squares | 264 | 95 → 95 | 10.1934% → 10.0711% | 96 / 146 / 22 | −0.008% |
| Outside eligible group | 765 | 346 → 335 | 4.5887% → 4.5885% | 34 / 707 / 24 | +0.001% |
| All cases | 996 | 438 → 427 | 5.1302% → 5.0979% | 130 / 820 / 46 | −0.001% |

The mean eligible gap shrank by 0.139 percentage points, about 2.0% relative. ORB03 lost its seed 1 proof and gained one on seed 43. Among eligible cases, 31 had a proof on at least one seed and 30 on every seed in both versions. The largest absolute gap reduction was on 20 × 20. There, mean L increased from 2,092.4 to 2,097.9 and mean U fell from 2,341.1 to 2,338.6. On 100 × 100 the respective changes were +43 and +6. The mean wall time per eligible solve including model setup and output changed from 0.673 to 0.670 seconds.

**Across the full suite, fewer runs reached equality.** The three seeds produced 140, 142 and 145 proofs, down from 146 each. There were 148 distinct inputs with any proof and 136 with all three, previously 151 and 141. The entire net decline came from outside the new square-shop path. TA64 alone went from three to zero proofs. These time-limited measurements do not identify the cause of the regression. An earlier proof remains valid when a later solve times out. The [summary](congestion/summary.csv) separates all seed and shape groups and retains the [published workbook](https://www.mdpi.com/2227-7390/14/12/2179) comparison columns. No vendor solver was run.

### Separate 15-second comparison

From the previous archive select all square instances lacking a proof on at least one seed where the strongest bound was at least 98% of the shortest schedule over the three seeds. Repeat both builds on seed 1 with four workers and a 15-second limit. No stored schedule or objective enters these solves. All [12 schedules](congestion/focus.jsonl) were replayed. [Both versions](congestion/focus.csv) certified every case.

| Case | Certified optimum | Previous solve seconds | New solve seconds |
|---|---:|---:|---:|
| LA40 | 1,222 | 2.204 | 1.581 |
| ORB01 | 1,059 | 1.068 | 0.951 |
| ORB03 | 1,005 | 0.779 | 0.768 |
| TA02 | 1,244 | 7.112 | 7.714 |
| TA03 | 1,218 | 2.072 | 1.739 |
| TA10 | 1,241 | 3.323 | 4.789 |

The new build finished sooner on four inputs and later on two. These are single observations on selected cases. They show the effect of allowing more time, with no evidence of a uniform speedup. The results stay separate from the main comparison. No 20 × 20 or 100 × 100 case met this selection rule.

### Where the remaining gap comes from

Even after time-range exclusions, a machine window may have multiple locally plausible schedules. Different windows can rely on mutually inconsistent orders. A stronger test would retain alternative orders across two or more bottlenecks and prove that every combination fails, with explanations that survive backtracking. The 100 × 100 results also point to a simpler issue. A cap that survives limited propagation can terminate the current probing policy too early. Future tests should compare more cap choices against the time taken away from schedule improvement, with a paired rerun on the same hardware.

## Research basis

[Carlier and Pinson (1994)](https://doi.org/10.1016/0377-2217(94)90379-4) motivate propagation of head and tail adjustments across disjunctive resources. [Vilím (2008)](https://acs.polsl.pl/index.php?a=314&i=2&mode=2&show=36) describes unary-resource filtering, including detectable precedences, not-first/not-last and edge finding. The tree and rollback code here are independent Rust implementations.

The [2025 lower-bound study](https://doi.org/10.1016/j.cor.2024.106964) and its [2026 extension](https://doi.org/10.1016/j.cor.2026.107396) motivate tightening relaxations in stages and measuring the effect of warm starts. The latter reports 14 new lower bounds on 80 open instances. Our comparison concerns improvements over an earlier local build. No new world records are claimed. The [ScheduleOpt job-shop collection](https://github.com/ScheduleOpt/benchmarks/blob/main/jobshop/README.md) discusses the distinction between analytical bounds, propagation and solver certificates.


## Reproduction

Follow [spec 15](15-frontier.md#reproduction) for the pinned workbook, model and [SchedulingLab instances](https://github.com/SchedulingLab/jsp-instances/tree/729a14c47a1cbe6aacbd2d75bdee069e566cbd95). The [original Hexaly HXM model](https://www.hexaly.com/templates/job-shop-scheduling-problem-jssp) and [industrial adapter](../examples/industrial.rs) are unchanged. Python assertions must be enabled. Rust 1.95.0 [source signatures](11-frontend.md#reproduction) are `44fe4f76aefccb74a53cc1251e2c867fa2bde1b28b2699827e534fb636ca0e6b` for the new version and `46d8664a74cfcc156719adb1923dbfe3169ea29e4c491098c88fab0be12f47af` for the previous version. The measured new executable had local SHA-256 `fcca4197fc296fee602f9fca1c5bcb323360fbd10a6c097ac3d889572aa55d2c`.

All **116 tests** passed in debug and release and all [33 HXM checks](congestion/quality.csv) passed. [New test coverage](../src/search/shop/proof/congestion.rs) includes 600 tiny shops with independent exact interleaving optima, interruption and full extension of surviving windows at feasible caps. Randomized tree edits compare against explicit insertion of each optional task. Separate rollback tests include immediate interruption and exhaustion after one machine visit. These tests complement the existing exhaustive and native-sequence checks.

The [checker](../scripts/congestion.py) verifies coverage, replays actual [HXM outputs](congestion/runs.jsonl.gz) using an independent Python topological traversal, checks published and cross-build bounds against available schedules, and recomputes the [two long-route certificates](congestion/proofs.csv). The additional [Rust API check](congestion/certificates.csv) re-evaluates seed 1 schedules on the ten medium squares and two long routes with a separate ten-second budget. It can derive stronger bounds. Python verifies schedule feasibility and length independently. For square-shop lower bounds the proof engine is still trusted.

```sh
set -e
cargo fmt --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --offline --locked
cargo test --offline --locked --release
cargo build --release --offline --locked --example industrial --example certify --bin kortral
python3 -B scripts/vendor.py --check-quality
python3 -B scripts/congestion.py specs/congestion
python3 -B scripts/congestion.py specs/congestion --certify target/release/examples/certify
```

For a fresh experiment, start from the build above. Use separate Cargo targets. The main comparison uses the [archived spec 21 baseline](relaxation/runs.csv). The focused comparison uses fresh executions of both builds. The [stage patch](congestion/stages.patch) is only for the selected public inputs and measures the four root procedures before the public API returns. The diagnostic program reads the prior machine orders to check the supplied solution. Its root procedures receive only the shop and its initial bound.

```sh
set -e
run=$(mktemp -d tmp/congestion.XXXXXX)
mkdir -p "$run/bin"
cp target/release/examples/industrial target/release/examples/certify "$run/bin/"
for variant in old diag
do
    mkdir -p "$run/$variant/examples"
    cp -R src Cargo.toml Cargo.lock "$run/$variant/"
    cp examples/industrial.rs examples/certify.rs "$run/$variant/examples/"
done
(cd "$run/old" && git apply --no-index -R ../../../specs/congestion/changes.patch)
(cd "$run/diag" && git apply --no-index ../../../specs/congestion/stages.patch)
cargo build --offline --release --locked --example industrial \
    --manifest-path "$run/old/Cargo.toml" --target-dir "$run/old/target"
cargo build --offline --release --locked --example certify \
    --manifest-path "$run/diag/Cargo.toml" --target-dir "$run/diag/target"
KORTRAL_EXAMPLES_DIR="$PWD/$run/bin" python3 -B scripts/exchanges.py "$run/results" --run
python3 -B scripts/congestion.py "$run/results" --stages "$run/diag/target/release/examples/certify"
python3 -B scripts/congestion.py "$run/results" --certify "$run/bin/certify"
python3 -B scripts/congestion.py "$run/results" --focus "$run/old/target/release/examples/industrial" "$run/bin/industrial"
python3 -B scripts/congestion.py "$run/results"
```
