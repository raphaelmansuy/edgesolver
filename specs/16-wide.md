# 16 · Native machine sequences and sparse repair

19 December 2026 · [Prior assessment](15-frontier.md) · [Paired runs](wide/runs.csv) · [Summary](wide/summary.csv) · [Replayable orders](wide/orders.jsonl) · [Rust changes](wide/changes.patch)

[Spec 18](18-bottleneck.md) extends these results. For the historical measurements in this document, first restore this version in a scratch working tree with the vendor and frontier caches available. Reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch), then the [industrial delta](dense/changes.patch), then the [bottleneck delta](bottleneck/changes.patch) there, then follow W5.

## What changed on real schedules

On the 80 classical shops with more than 32 operations per machine, the revised Rust solver produced **41 shorter schedules, 37 ties and two longer schedules**. Mean excess over the December reference fell by 61.2% relative. The new compiler took 0.351 seconds to prepare those 80 models in aggregate, down from 2.731 seconds. These figures compare two local Kortral builds on the same unchanged Hexaly job-shop program.

| Group | Cases | Excess before → after | Optimal proofs | Reference hits | Median preparation, ms | Shorter / equal / longer |
|---|---:|---:|---:|---:|---:|---:|
| Original vendor inputs | 53 | 0.035% → 0.029% | 45 → 45 | 50 → 51 | 1.23 → 0.61 | 2 / 51 / 0 |
| Additional, ≤32 | 109 | 3.225% → 2.936% | 5 → 5 | 12 → 10 | 6.18 → 1.95 | 43 / 26 / 40 |
| Additional, >32 | 80 | 6.702% → 2.603% | 32 → 34 | 32 → 34 | 22.89 → 3.67 | 41 / 37 / 2 |
| All classical | 242 | 3.676% → 2.189% | 82 → 84 | 94 → 95 | 6.96 → 2.08 | 86 / 114 / 42 |
| Open reference bounds, overlapping | 60 | 10.316% → 6.239% | 0 → 0 | 0 → 0 | 11.76 → 2.83 | 45 / 1 / 14 |

For a checked makespan U and [reference upper bound B](frontier/joined.csv), average 100(U−B)/B per instance. A hit requires equality. B may exceed the optimum on 60 cases. The separate mean internal gap 100(U−L)/U fell from 5.392% to 4.252% overall. L is the solver's own bound. All runs had the same one-second solve allowance, four requested workers and seed 1. The sum of preparation and solve times across the 242 cases fell from 176.60 to 173.67 seconds. This sum excludes file reads, output rendering and the external checker. It includes early stops and is different from elapsed batch time with three pairs in flight. Most hard solves consume their allowance.

| Instance | B | Before [L, U] | After [L, U] |
|---|---:|---:|---:|
| SWV12 | 2972 | [2955, 3564] | [2972, 3069] |
| SWV13 | 3104 | [3104, 3874] | [3104, 3111] |
| SWV15 | 2885 | [2885, 3691] | [2885, 2991] |
| DMU71 | 6204 | [6050, 8080] | [6080, 6649] |
| TA71 | 5464 | [5464, 5586] | [5464, 5573] |
| LA29 | 1152 | [1120, 1168] | [1120, 1166] |

**Where the remaining gap sits.** On wide DMU, SWV and Taillard respectively, mean excess moved from 9.919% to 4.518%, 11.682% to 0.887% and 0.753% to 0.621%. The wide regressions were TA65 (2730 to 2758) and DMU36 (5685 to 5705). The largest relative regression overall was SWV05 (1505 to 1533). On the 28 wide cases with exact lower bounds but missed schedules in [spec 15](15-frontier.md), this run closed five. No benchmark target, name or reference order enters the search.

**What was proved.** The revised build visited 100,021 global proof nodes across 77 wide cases and attempted 1,579 sparse repairs across 61. The old solver recorded zero for both. On 21 wide cases the lower bound rose above the independent static cut, with no wide bound regressions. All 34 wide proofs closed at the static bound. The two additional closures, DMU22 and DMU31, came from reaching it with better schedules. Across all 242, both builds closed 28 cases above the static bound. The new solver returned 29 stronger and 53 weaker lower bounds overall. Narrow proof throughput and the 60 open instances remain priorities. The earlier [LA29 partitioned proof](14-learning.md) used another build and budget.

**Published context.** Using the previously joined [2026 workbook and December reference](15-frontier.md#2--the-strongest-available-comparison-depends-on-the-question), Hexaly 14.0 averaged 2.974% excess with 66 proofs, OptalCP 2026.2.0 averaged 0.855% with 141. This run returned 141 shorter, 70 equal and 31 longer schedules relative to those Hexaly rows. Against OptalCP the counts were 1, 95 and 146. The paper allowed 600 seconds on different hardware. These comparisons describe objective values only. We did not run licensed Hexaly 15 or measure a market speed ratio.

## W1 · Represent each machine once

For J operations on a machine, an adjacent chain has J−1 inequalities. Expanding each dynamic interval selection creates arrays of J possible starts and ends for each position. A small node count thus hid Θ(J²) operand references. The [compiler](../src/hxm/machine.rs) now matches the structure before evaluating those selections.

```hxm
constraint count(seq[m]) == n;
constraint and[i in 0...n-1](task[seq[m][i]][m] < task[seq[m][i+1]][m]);
```

The same rule applies to the lambda form used by the vendor and to a single constraint in a matching loop. It requires a full permutation established before use, identical array and list identity, complete consecutive indices from zero and mandatory decision endpoints. Constant array indices may flank the selected dimension. A pure fixed count can supply the bound. Checking the pattern executes no user code. The expansion budget still charges J−1 iterations. Partial lists, masked ranges, side effects, expression-valued intervals and unrecognized indices retain general evaluation, which can still be quadratic.

A hard [machine node](../src/model.rs) holds J slot nodes and J pairs of endpoint nodes in list-value order. Given order π, accumulate max(0, end[πᵢ] − start[πᵢ₊₁]) at each adjacency. Touching intervals are feasible. Summing preserves the old hard-inequality violation for the integral schedules in scope. Every slot and endpoint participates in the reverse dependency graph. One generic edit can trigger one linear machine scan. Validation still checks permutation uniqueness and variable domains. The [shop recognizer](../src/search/shop.rs) separately checks bijection to exact interval pairs, fixed durations, chain coverage, horizon and objective. The [dispatch fallback](../src/search/scheduling.rs) can use native sequences with other objectives without issuing a proof.

### Fixed 2,000-operation experiment

| J × machines | Graph operands before → after | Prepare ms before → after | Speedup | Peak process MB before → after |
|---|---:|---:|---:|---:|
| 10 × 200 | 100,590 → 21,990 | 16.00 → 8.76 | 1.83× | 10.72 → 8.40 |
| 20 × 100 | 181,280 → 21,980 | 24.87 → 6.87 | 3.62× | 11.22 → 7.36 |
| 40 × 50 | 341,610 → 21,960 | 40.12 → 7.27 | 5.52× | 13.45 → 7.50 |
| 50 × 40 | 421,670 → 21,950 | 47.01 → 7.19 | 6.54× | 14.11 → 7.42 |
| 100 × 20 | 821,760 → 21,900 | 82.20 → 7.26 | 11.33× | 17.24 → 7.39 |
| 200 × 10 | 1,621,730 → 21,800 | 158.57 → 7.28 | 21.78× | 25.54 → 7.49 |
| 400 × 5 | 3,221,565 → 21,600 | 319.26 → 7.07 | 45.17× | 42.98 → 7.65 |

[Old](wide/baseline.csv) and [new](wide/scale.csv) use the [same synthetic generator](../scripts/frontier-scale.py), seed 7 and unchanged HXM. Each time is the median of three measurements after warm-up. We count operands outside the timer in a scratch build. Peak RSS comes from a separate one-worker, one-probe process via wait4, including rendering and JSON. It repeats across phases in each CSV. MB means 10⁶ bytes. The allocator is enabled in a separate pass. At 400 × 5, preparation went from 6,649,820 to 109,814 requests and from 551.59 to 8.51 MB cumulatively requested. Graph nodes fell from 25,586 to 15,611. The operand count fell 149×. These measurements do not establish a 1,000× end-to-end gain or peak memory during a long proof.

## W2 · Repair the affected machine chains

Every task has at most two predecessors and two successors. Job edges are immutable. Each machine requires only a linked permutation for a candidate solution. In the resulting DAG, completion is duration plus the larger predecessor completion. The reverse label includes the task and the longest successor path. The sum of completion and reverse label less duration equals the makespan on a critical task.

1. [Sparse repair](../src/search/shop/sparse.rs) samples a critical pivot uniformly by reservoir sampling. Five neighborhoods select a machine window, job and competitors, backward critical path, low-slack tasks or tasks close in completion time. Each arm is tried initially. Thereafter the search mixes weighted sampling with cyclic exploration. Each arm adapts its target within 4 to 64 removals and smooths its reward with weight 0.15. These are tuning choices.
2. Copy the two machine links into a reusable draft. Unlink selected tasks, connecting their surviving neighbors. Keep every job edge, including those between removed tasks. This preserves the reachability of the frozen machine subsequences. Rebuild both time directions once.
3. Reinsert in shuffled order. For task i with job neighbors u and v, a gap between l and r is illegal if v reaches l or r reaches u, including equality. Those are exactly the potential new cycles. The gap already orders l before r and the job already orders u before v. A cycle must cross between these chains through i. Mark ancestors of u and descendants of v with successive epoch numbers. Each candidate then needs two constant-time membership tests. Stop once l is a descendant, as all later left endpoints are descendants too.
4. Rank legal gaps by max(finish[l], finish[u]) + duration[i] + max(tail[r], tail[v]), with missing labels zero. This is the longest path through i under that insertion. Other paths can determine the makespan. Propagate changed labels in each direction via a reusable queue, then fully topologically evaluate the completed draft. One scored gap consumes one probe. An interrupted draft leaves the guide untouched.
5. Accept equal or better drafts and occasionally a restart within 2.5% uphill. Only a fully rescored improvement can replace the incumbent. The repair has no access to the shared proof bound. Restricted failure cannot prove anything about the unrestricted model.

Space is O(N+M) for N operations and M machines. A reconstruction with k removals costs two full passes plus the reachability traversals, scanned gaps and incremental label visits. The cones can span the whole DAG and a changed label can be visited repeatedly. There is no constant-time guarantee for reinsertion. Frozen chains are spliced in place, with all vertices retained for job reachability. The draft and marking arrays are reused. Exact proof storage is separate.

### Restart selection

A machine with more than 512 unordered pairs, or a shop above 1,024 tasks, selects the sparse portfolio. The old small-neighborhood [exact repair](../src/search/shop/lns.rs) remains available on smaller eligible models. Sparse repair also handles models outside the learner's arithmetic or memory budget. These are policy thresholds. They do not reject a machine or silence proof search.

A dispatch rule that balances every first-stage queue can starve downstream machines. [Stage detection](../src/search/shop.rs) tests whether jobs have M steps and the first floor(M/2) positions use machines disjoint from the remaining positions across all jobs. Selected restarts build one whole job at a time, putting each operation into the earliest available gap. Alternate shuffled jobs with a two-stage priority using early short front halves and late short back halves. It is a priority heuristic for a multi-machine shop. Filling gaps by scanning a machine chain can still take O(J²) time over a construction. For mixed routes, preserve more unperturbed restarts and use sparse repairs less often.

An initial [pilot](wide/pilot/summary.csv) used serial construction more broadly, perturbed both elite restarts on wide shops and lacked the final tentative root completion. It lowered wide excess from 6.777% to 2.752% but lost seven wide closures (35 to 28). The [raw runs](wide/pilot/runs.csv) and [orders](wide/pilot/orders.jsonl) are retained. The final policy was selected after examining these failures. This suite is a development benchmark, with no held-out generalization claim.

### Isolate the contribution of sparse repair

The [ablation script](../scripts/wide-ablation.sh) builds the final solver twice with independent Cargo targets, removing only the call to sparse repair from the control. The compiler, stage-aware dispatch, critical moves and proof budget are identical. In these tables “before” means repair disabled and “after” means enabled. Each seed covers all 80 wide inputs, for 480 separately checked schedules.

| Seed | Excess disabled → enabled | Proofs | Shorter / equal / longer with repair |
|---|---:|---:|---:|
| [2](wide/ablation/2/summary.csv) | 2.766% → 2.777% | 31 → 34 | 19 / 38 / 23 |
| [3](wide/ablation/3/summary.csv) | 2.725% → 2.698% | 29 → 29 | 26 / 37 / 17 |
| [4](wide/ablation/4/summary.csv) | 2.829% → 2.779% | 31 → 29 | 24 / 38 / 18 |
| Pooled case-seeds | 2.774% → 2.751% | 91 → 92 | 69 / 113 / 58 |

The incremental effect was small and varied with seed. Most of the reduction relative to the historical build persisted without repair. The experiment does not separate dispatch from the other changes, or establish statistical significance for the 0.022 percentage point reduction. The control never attempted sparse repair. The enabled build attempted it in 183 of 240 runs. Some shops close before the first repair restart. An initial comparison that shared a Cargo output directory was discarded and the affected seed was rerun with separate binaries. The main historical comparison used an independently saved binary throughout.

## W3 · Reuse path calculations

**Boundary insertions.** For a contiguous segment, store (p,r,q,c). Given entering completion x, exit time is max(x+p,r) and the largest completion plus job exit tail is max(x+q,c). For one task p is duration, r is job predecessor completion plus p, q is p plus job successor tail, and c is r plus that tail. For successive segments A and B substitution gives

    p = pA + pB
    r = max(rA + pB, rB)
    q = max(qA, pA + qB)
    c = max(cA, cB, rA + qB)

Maintain growing prefix and suffix interiors. Rotating a boundary task through an interior requires constant many compositions. Scoring all the existing boundary candidates costs O(b) compositions for a block of length b instead of summing b window scans. Tabu checks, applying the chosen move and label propagation are separate. This score ranks moves. It cannot certify a makespan.

**Static release/delivery cuts.** Each machine task has a job-only release r, processing time p and subsequent job load q. At threshold Q activate all tasks with q ≥ Q. Every release R implies a lower bound R + sum(p for active tasks released at or after R) + Q when the suffix is nonempty. Sort leaves by release, insert in descending q order and maintain just (p,r) of the same composition in a segment tree. A leaf is (p, release+p). The root completion plus Q gives the strongest such cut. The last insertion for equal q sees the entire group. Earlier partial groups also give valid subset bounds. Complexity is O(J log J) time with O(J) scratch per machine. The previous quadratic scan skipped J > 128. This changes evaluation cost and coverage while preserving the inequalities in [J2](13-job-shop.md#j2--a-bound-from-machine-capacity).

## W4 · Variable-width proof state

[Packed orders](../src/search/shop/orders.rs) give each operation two rows of ceil(J/64) words sized to its own machine. Row bits address local list values. Tail masks prevent padding from becoming a branch candidate. [Depth-first search](../src/search/shop/proof.rs) trails new orientations, saves release and tail windows, and clears exactly the added bits on undo. At wide roots it tries a complete order sorted by time labels. A full topological check within the cap suffices as a witness. A failed completion leaves the search open.

The [learner](../src/search/shop/learn.rs) uses the same packed rows for transitivity, detectable precedences, edge finding and branching. For local positions a > b, the literal a before b is base + a(a−1) + 2b. XOR 1 gives its opposite. This removes the rectangular lookup array. Machine wakeups span multiple words too. Sort buffers, due-set masks and explanations grow to demand and are reused. Explicit pair literals and watches remain quadratic in width when exact learning runs.

The resource guards are 8,192 operations, ΣJ² ≤ 1,000,000 and total duration ≤ floor(u32::MAX/4) for the tree. Learning additionally requires positive durations and ΣJ(J−1) ≤ 262,144. The tree interrupts above 2²⁰ saved windows. Other trail, clause, propagation and deadline controls also return interruption. For wide shops the portfolio assigns one worker a global search slice up to 18% of the wall deadline and 1% of that worker's probe allowance, subject to cooperative checks. Other workers continue improving orders. [Certification](../src/search/shop/certify.rs) validates permutations, reconstructs the schedule and checks the model even outside learning limits. In that case it reports zero search regions and uses only the static bound. A matching static bound or a complete global exclusion is required for optimality. HXM collection, expansion, duration and model-shape limits still apply.

## W5 · Validation and reproduction

The [native HXM tests](../src/hxm/machine.rs) compare full and incremental scores against forced ordinary indexing for 384 swaps with simultaneous endpoint edits and mixed acceptance. They check fallback shapes and linear operand counts through width 4,096. [Scheduler tests](../src/search/shop/tests.rs) compare the release tree with direct threshold scans through width 257 and both rotation score formulas with repeated simulation. Decision tests cover 33, 64, 65, 100 and 129 operations, plus 70 machine wakeups. [Transitivity and undo](../src/search/shop/learn.rs) cross three words. [Sparse tests](../src/search/shop/sparse.rs) exercise 140 completed attempts and seven deliberate cancellations through width 1,025, checking permutation links, labels, adaptation and bound isolation. [API tests](../tests/cache.rs) check reordered, invalid and optimal permutations, wide static-only certification and a different objective using serial dispatch. All 93 Rust tests passed in debug and release. Formatting, Clippy with warnings denied and [33 vendor checks](wide/quality.csv) passed.

The [runner](../scripts/wide.py) alternates build order by sorted instance, with three concurrent lanes on an M4 Max, 16 cores, 128 GB, Rust 1.95.0 release. The [adapter](../examples/market.rs) uses 10,000 starts and 250 million probes as ceilings. The [input loader](../scripts/frontier.py) pins both ZIP hashes and checks that the 53 common inputs have identical processing times and routes. The other 189 data files are converted into the same input format. The actual model source is unchanged. The [live checker](../scripts/vendor.py) validates all reported task times, precedence edges, permutations, nonoverlap and makespan. [Independent replay](../scripts/shop-check.py) reconstructs earliest completion times from just the stored orders and input. The audit checks exact case coverage, bounds against the reference interval and static cuts, and status consistency. This validates feasible upper bounds. Learned exclusions still rely on the Rust solver. There is no independently checked proof trace.

Timed portfolio search varies with scheduling and CPU contention. Repeat runs may differ even with identical seeds. The first 484-schedule pilot and the final 484-schedule comparison are separate runs. We did not select the best results per instance. Keep the reference files pinned as described in [spec 15](15-frontier.md#reproduction). For a local replay only the two cached ZIPs and the checked-in reference join are required. Run from the project root.

```sh
set -e
python3 -B scripts/wide.py specs/wide
python3 -B scripts/wide.py specs/wide/pilot
for seed in 2 3 4
do
    python3 -B scripts/wide.py "specs/wide/ablation/$seed" --wide-only --seed "$seed"
done
cargo fmt --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --offline --locked
cargo test --offline --locked --release
cargo build --offline --locked --release --example market --bin kortral --example certify
run=$(mktemp -d tmp/wide.XXXXXX)
old="$run/base"
mkdir -p "$old/examples"
cp -R Cargo.toml Cargo.lock src "$old/"
cp examples/market.rs "$old/examples/"
(cd "$old" && git apply --no-index -R ../../../specs/wide/changes.patch)
cargo build --manifest-path "$old/Cargo.toml" --target-dir "$old/target" \
    --locked --offline --release --example market
python3 -B scripts/wide.py "$run" --before "$old/target/release/examples/market" > "$run/summary.csv"
python3 -B scripts/frontier-scale.py --detail --source "$old" > "$run/baseline.csv"
python3 -B scripts/frontier-scale.py --detail > "$run/scale.csv"
python3 -B scripts/vendor.py --check-quality > "$run/quality.csv"
sh scripts/wide-ablation.sh "$run/ablation"
```

Using the [spec 11 signature convention](11-frontend.md#reproduction), the baseline is `3528be50a1ea02b4d65f4787ec764bad2acc950d5d48a42f396d2584cdf85471`. The revised source is `057bfb7400d106bc3ccb4dcc411f6b9e116364872664606a5368cf57320d62d0`. The [reverse delta](wide/changes.patch) restores the exact source tree of the baseline. The scratch target directory keeps Cargo from reusing the wrong binary across copies.
