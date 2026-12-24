# 15 · Where Kortral stands against Hexaly and specialist solvers

**19 December 2026** · [242 paired rows](frontier/joined.csv) · [Summary](frontier/summary.csv) · [Bound decomposition](frontier/diagnosis.csv) · [Reproduction](#reproduction) · [Earlier LA29 proof](14-learning.md)

[Spec 16](16-wide.md) implements the first two engineering priorities below and reruns all 242 cases. This document records the pre-change assessment. To rebuild its Rust source, reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch), then the [industrial delta](dense/changes.patch), then the [bottleneck delta](bottleneck/changes.patch), then the [wide scheduling delta](wide/changes.patch) in a scratch copy.

## Decision

Kortral is a competitive short-budget solver for **fixed-machine, fixed-duration job shops with a makespan objective**. On 242 classical shops with one second and four requested CPU workers per solver, Kortral produced 192 shorter schedules than the local CP-SAT model, tied 47 and lost three. It proved 82 optima to CP-SAT’s 46. The strongest published all-round comparator for this particular task is OptalCP. It closed 141 of these 242 at up to 600 seconds. Hexaly’s advantage appears most clearly in broader models and scale. The original 53 instances understate both gaps.

For the next engineering cycle, prioritize **schedule quality on machines with 40–100 jobs**, then the cost of representing a machine permutation in HXM. For proofs on smaller hard shops, the best target is a checked bound stronger than single-machine capacity. For a user needing flexible assignments, time windows or a general-purpose optimizer today, benchmark the corresponding commercial or open specialist directly on the production model.

## 1 · A wider test changes the conclusion

The [study](https://www.mdpi.com/2227-7390/14/12/2179) covers 332 cases. We ran the 242 classical instances from eight families. The remaining 90 Da Col–Teppan cases, including million-operation shops, are outside this experiment. We checked that all 53 previously used files have exactly the same durations and machine visits as the independent archive. The additional 189 use the same unmodified Hexaly script with data converted to its input format. No Rust search changes were made during this assessment.

The [December reference snapshot](https://github.com/ScheduleOpt/benchmarks/blob/68e5de6ecf1627425f3e3cbf896341aa053c4846/jobshop/solutions/bks.json) improves 27 classical upper bounds over the paper’s input reference column. The lower bounds agree on all 242. Of these cases, 182 have matching reference bounds, while 60 remain open **in this snapshot**. Here “excess” means mean percentage above the snapshot’s upper bound. On open cases it understates possible excess over the true optimum. It is distinct from the gap between a solver’s own feasible solution and its lower bound.

| Same M4 Max, 4 workers, 1 s | Cases | Kortral / CP-SAT excess | Kortral / CP-SAT proofs | Kortral shorter / equal / longer |
|---|---:|---:|---:|---:|
| Previously used | 53 | 0.062% / 0.499% | 47 / 39 | 13 / 40 / 0 |
| Additional | 189 | 4.822% / 15.068% | 35 / 7 | 179 / 7 / 3 |
| All classical | 242 | 3.779% / 11.877% | 82 / 46 | 192 / 47 / 3 |
| Closed reference bounds | 182 | 1.536% / 7.544% | 82 / 46 | 132 / 47 / 3 |
| Open reference bounds | 60 | 10.584% / 25.022% | 0 / 0 | 60 / 0 / 0 |

The last two rows repartition the same 242. The local comparison uses [OR-Tools 9.15.6755](https://developers.google.com/optimization/support/release_notes) with intervals, job precedence, one NoOverlap per machine and a minimized makespan. The [paired results](frontier/pairs.txt) also show Kortral returning stronger lower bounds on 108 cases and equal bounds on 134. CP-SAT won the objective on SWV12, SWV13 and SWV15. We tested one direct CP-SAT formulation. Its portfolio, formulation and warm-start choices matter.

### Sensitivity to budget and parallelism

| Cases | Seconds / workers | Kortral / CP-SAT excess | Kortral / CP-SAT proofs |
|---|---:|---:|---:|
| Original 53 | 5 / 4 | 0.021% / 0.152% | 49 / 44 |
| Original 53 | 1 / 8 | 0.022% / 0.560% | 46 / 37 |
| Open 60 | 5 / 4 | 8.593% / 18.978% | 0 / 0 |
| Open 60 | 1 / 8 | 10.509% / 26.883% | 0 / 0 |

[Google’s portfolio guidance](https://github.com/google/or-tools/blob/stable/ortools/sat/docs/troubleshooting.md#improving-performance-with-multiple-workers) identifies eight workers as an important change in search configuration. Doubling requested workers changed the CPU load as well as which subsolvers ran. On the open cases the eight-worker run produced five stronger CP-SAT bounds than Kortral’s. Both runs had zero matches to the best reported schedules. At four workers, a fivefold increase in time reduced Kortral’s schedule excess by 1.991 percentage points, while shortfall to the reference lower bound fell from 2.865% to 2.779%. These are independent deadline runs. They do not track convergence of one search.

[Spec 14](14-learning.md) recorded 49–51 five-second proofs across seeds, 52 proofs at 30 seconds for seed 1 and the separate LA29 proof. The fresh five-second run closed 49. All 53 have solver evidence across budgets. The result does not imply reliable 53/53 performance in a single ordinary search.

## 2 · The strongest available comparison depends on the question

These rows use the same 242 reference denominators. The four published rows are our recomputation from the [2026 workbook](https://github.com/fjyuraszeck/CP-Benchmark), matching names and dimensions. The study ran on an i7-10750H with all available threads. Only the two local rows are head-to-head. There was no local licensed run, identical commercial HXM model, or matched CPU budget for the published rows.

| Solver | Budget | Proofs | Best schedule hits | Excess | Lower bound shortfall | Own gap |
|---|---:|---:|---:|---:|---:|---:|
| Kortral 0.2, learning build | 1 s | 82 | 92 | 3.779% | 1.739% | 5.478% |
| CP-SAT 9.15, local | 1 s | 46 | 47 | 11.877% | 3.319% | 13.290% |
| OptalCP 2026.2.0 | 600 s | 141 | 149 | 0.855% | 0.632% | 1.997% |
| IBM CP Optimizer 22.1.2 | 600 s | 116 | 116 | 1.817% | 1.847% | 4.038% |
| OR-Tools 9.14 | 600 s | 94 | 96 | 2.570% | 0.995% | 3.872% |
| Hexaly 14.0 | 600 s | 66 | 77 | 2.974% | 2.633% | 5.854% |

**Against Hexaly.** Kortral has 16 more closed bounds in the classical aggregate, yet a 0.806 percentage point larger mean schedule excess. It delivered 109 shorter schedules, tied 66 and delivered 67 longer ones. The losses are large enough to outweigh the wins. Even the proof advantage reverses on the 189 additional instances, where Hexaly closed 38 and Kortral 35. The earlier 53 account for all of the net lead. Hexaly’s mean excess is 3.702% on the additional shops versus Kortral’s 4.822%.

**Against OptalCP.** Kortral trails by 59 proof closures and 2.924 percentage points in objective excess. It won once, on DMU06 at 3267 versus 3279, tied 92 and lost 149 times. Neither DMU06 schedule reached 3244. The [full 332-case study](https://www.mdpi.com/2227-7390/14/12/2179) found OptalCP strongest overall with 191 proofs and Hexaly especially effective on large shops. A separate [ScheduleOpt benchmark](https://github.com/ScheduleOpt/benchmarks/blob/68e5de6ecf1627425f3e3cbf896341aa053c4846/jobshop/README.md#results) uses a different 231-case selection, machine and geometric means. It reports 80 proofs for OptalCP 2026.11, 51 for IBM CP Optimizer 22.2 and 46 for CP-SAT 9.15. That vendor-maintained benchmark excludes Hexaly. Its counts cannot be appended to this table.

**LA29 is a solved benchmark with a remaining performance gap.** In [our fresh five-second run](frontier/five.csv) Kortral returned [1120, 1164] and CP-SAT [1114, 1197]. The paper gives Hexaly [1119, 1181], CP-SAT [1127, 1160], IBM [1119, 1153] and OptalCP [1152, 1152] in 217 seconds for the latter. The ScheduleOpt history also records both bounds at 1152 for OptalCP in a separate five-second entry from 2023. That entry has different provenance and no independent certificate. Kortral found 1152 in a selected development run of 264.63 s and refuted 1151 in 212.64 s, with a 168.95 s replay of the refutation. Neither the sum nor the replay measures expected cold time to proof. The immediate test is a fresh single-build solve without saved orders across multiple seeds.

## 3 · First principles identify two different bottlenecks

Let U be a verified schedule length and L the solver’s certified lower bound. Let B be a reference schedule and A its companion lower bound. For each recorded Kortral result, L ≤ A ≤ B ≤ U. With a common denominator the exact accounting identity is

    (U − L) / B = (U − B) / B + (B − A) / B + (A − L) / B

The first term measures schedule work recoverable by matching the reference. The middle term is uncertainty in the reference itself. The last term measures bound improvement to reach the reference. Average these per case before comparing groups. The table above uses (U − L)/U for own gap and (A − L)/A for lower bound shortfall, so its columns do not add.

| Cohort at 1 s | Cases | Schedule term | Reference uncertainty | Bound term | Closed |
|---|---:|---:|---:|---:|---:|
| Original | 53 | 0.062% | 0.000% | 0.155% | 47 |
| Additional, ≤32 jobs | 109 | 3.225% | 0.929% | 3.340% | 5 |
| Additional, >32 jobs | 80 | 6.998% | 0.484% | 0.545% | 30 |
| All | 242 | 3.779% | 0.579% | 1.719% | 82 |

**Wide machines need better permutations first.** These 80 instances account for 61.2% of summed excess across the entire set. Of the 60 wide cases with known optima, 28 already have an exact lower bound and a suboptimal schedule. Even a perfect lower-bound oracle would leave all 28 open. On SWV15 the lower bound equals the optimum 2885 while the schedule costs 3691. DMU71 gives [6050, 8123] against [6129, 6204]. In five seconds the upper bound improved to 7666. This is a priority for solution quality even though wide shops also account for many easy proofs.

**Small hard shops need both sides.** Of the 109 additional cases at or below 32 jobs, 82 hit neither reference bound, 16 reached the lower bound alone and six reached the upper bound alone. The attractive five-second results on LA and ORB conceal this. On the 182 cases with known optima, ten need only a stronger lower bound, 40 need only a better schedule, 50 need both and 82 closed.

**Which proofs actually need search?** The [independent calculation](../scripts/frontier-report.py) computes the maximum job or machine workload and then every release/tail threshold cut from [J2](13-job-shop.md#j2--a-bound-from-machine-capacity). A machine must process the entire selected load after the earliest release and before the minimum remaining tail. The basic bound meets 41 returned schedules. The threshold refinement adds 12. The other 29 proofs need more than these static bounds. Of the 80 wide shops, all 30 proofs follow from static bounds and zero improve on that initial lower bound. This is consistent with the [eligibility guard](../src/search/shop/proof.rs). The [learning engine](../src/search/shop/learn.rs) and [repair engine](../src/search/shop/lns.rs) use 32-bit predecessor masks and fixed-size scans. Both counters were zero on every wide instance. Instance structure varies with width, so this observation cannot estimate the gain from lifting the limit.

### The size of a machine order matters before search starts

With J jobs and M machines a complete order representation needs JM entries. A machine has J(J−1)/2 possible binary order decisions. A global dense expansion scales as MJ² even if most pairs can be ignored. [HXM interval selection](../src/hxm/expressions.rs) currently builds separate start and end expressions holding the J alternatives for each dynamic selection. The [recognizer](../src/search/shop.rs) inspects that expanded graph only after compilation. Dynamic lookup of a numeric table has a separate optimized path.

An [isolated synthetic experiment](frontier/scale.csv) held JM at 2,000, used the unchanged model, one worker and one probe, and changed only the shape and generated operation data. Preparation includes input interpretation, lowering and binding. The [driver](../scripts/frontier-scale.py) takes the median of three warm timings and counts allocation traffic in a separate run.

| Jobs × machines | Nodes | Prepare ms | Allocation requests | Cumulative MB requested |
|---|---:|---:|---:|---:|
| 10 × 200 | 25,391 | 18.76 | 299,920 | 23.32 |
| 40 × 50 | 25,811 | 42.32 | 826,004 | 72.37 |
| 100 × 20 | 25,841 | 90.13 | 1,807,921 | 142.26 |
| 400 × 5 | 25,586 | 335.77 | 6,649,820 | 551.59 |

Node count changed by less than 1% between the endpoints, while preparation time grew 17.9× and cumulative requested bytes grew 23.7×. These are allocator requests including temporaries and reallocations. No claim about peak RSS, cache misses or GPU throughput follows. At J = M = 1,000, one dense reference per alternative per adjacency alone would require 999 million indices, about 8 GB at eight bytes per index. This is a hypothetical representation cost. The [two-million expansion guard](../src/hxm/mod.rs) can reject a model much earlier. A faster search kernel cannot recover time already spent expanding the model.

## 4 · The market beyond the classical test

**Release boundary.** Hexaly lists [15.0 dated 3 December](https://www.hexaly.com/download) as stable and [15.5 dated 7 December](https://www.hexaly.com/beta-versions) as beta. Its [18 December research report](https://www.hexaly.com/benchmarks/hexaly-improves-9-best-known-solutions-bks-vehicle-routing-problem-vrp) describes nine new XTW time-window records during development of Hexaly 16. Those are development results on a lexicographic routing objective. Neither that announcement nor the 14.0 job-shop workbook measures stable 15.0 against Kortral.

| Requirement | Strongest useful evidence | Consequence for Kortral |
|---|---|---|
| Fixed job shops, proofs | OptalCP leads both cited studies. [2026.11](https://optalcp.com/changelog) changed default exactness behavior. | Test the latest release with identical stopping tolerances and CPU budgets before ranking. Ask for time to first good incumbent and time to closure separately. |
| Huge scheduling | [Hexaly’s large-shop study](https://www.hexaly.com/benchmarks/hexaly-vs-cp-optimizer-vs-or-tools-on-the-job-shop-scheduling-problem-jssp) and the independent 332-case paper show its reach. A [November preprint](https://arxiv.org/abs/2611.17682) reports a specialized approach improving ten 100×1000 cases. | Kortral was tested up to 2,000 classical operations here. A million-operation performance estimate based on these runs would be speculation. Compare by shape and use checked schedules from the specialist as targets. |
| Flexible job shops | [Hexaly 15](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) reports 2.9% mean optimality gap in a minute using no-good search and column elimination. | Kortral failed the unchanged [Mk01 template](https://www.hexaly.com/templates/flexible-job-shop-problem-fjsp) before search. No numerical comparison is possible. |
| Broad constraint programming | [MiniZinc 2026](https://www.minizinc.org/challenge/) awarded CP-SAT gold in Fixed, Free, Parallel and Open. QiuQi-MIXSolver won Local Search. | CP-SAT is the stronger general baseline. Our result is for a single scheduling model. Kortral lacks the general constraint coverage and FlatZinc entry path for this competition. |
| Vehicle routing | In [seven local distance-only CVRP cases](10-cache-performance.md#quality-under-the-same-one-second-request) the three-seed means were HGS 0.113%, Kortral 0.527%, PyVRP 0.658%. [Published Hexaly 15 checkpoints](12-published.md#vehicle-routing) at ten seconds give 0.163% versus Kortral 0.242% for seed 1. | Keep HGS as a distance benchmark and PyVRP and Hexaly for richer routes. A small one-second win over one PyVRP configuration cannot establish general routing superiority. Kortral lacks a comparable route-cost proof on this set. |
| Exact one-capacity knapsack | [RECORD](https://arxiv.org/abs/2604.05232) and Kortral proved all eight local cases. On one 100,000-item case the [RECORD solve median](market/summary.csv) was 2.728 ms versus [10.628 ms for the Kortral solve and verify phase](11-frontend.md). | The kernel still merits work on hard distributions. The 24.71 ms Kortral CLI measurement uses a different input and output path from RECORD. Avoid a combined speed claim. |
| General MILP | [Mittelmann’s 18 December benchmark](https://plato.asu.edu/bench.html) and [the recorded table](09-market-assessment.md#where-the-commercial-market-stands) put COPT first among listed entrants. Several major commercial solvers are absent. | No comparable MIPLIB entry exists for Kortral. Benchmark COPT, Gurobi and other relevant engines directly. Kortral lacks a general LP relaxation, branch-and-cut and MPS import. |
| General nonlinear or simulation models | [Hexaly’s modeling principles](https://www.hexaly.com/docs/last/modelingprinciples/index.html) describe automatic decomposition, row and column generation alongside search. Its [15.0 release](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) also covers interior-point and external gradient support. | Current local nonlinear examples exercise a narrow expression and search path. There is no comparable continuous optimality guarantee or measured coverage of general nonlinear programs. |

### A real failure at the HXM boundary

The [previous compatibility corpus](07-gap-analysis.md) remains 15 selected programs with 33 checked executions. We probed an additional public program, flexible_jobshop.hxm with Mk01.fjs. The first operation has only a subset of eligible machines. The template checks a missing indexed processing time against nil at line 52. Kortral reports an undefined index for `processingTime[0][0][1]`. [The current special case](../src/hxm/expressions.rs) handles an absent unindexed name in a nil comparison and evaluates indexed expressions through the ordinary path. This is the first observed blocker. The example also requires partitioned sequences, machine-dependent durations, eligibility and interval precedence. Those violate fixed-duration recognition. Returning nil for every invalid index would mask real modeling errors. Test missing keyed entries separately from invalid dense indices and absent decisions. Then verify machine choice, processing time and non-overlap externally.

## 5 · Engineering priorities and falsifiable tests

These are proposed experiments. No speedup is assumed.

1. **Recover schedule quality beyond 32 jobs.** Preserve a sparse incumbent with one predecessor and successor per operation. Choose a bottleneck time window and free operations on intersecting critical blocks. Contract frozen chains to boundary releases and tails, with exact reachability checks across jobs. A repair may fix all relative orders outside its active set. A restricted failure must never raise the global lower bound. First compare against 6.998% mean excess on the 80 wide cases and specifically SWV12/13/15, DMU71 and TA71. Track the 28 known-optimum misses with an exact initial bound. Compare fixed seeds, equal wall and CPU budgets, and the cost of rebuilding every accepted witness.
2. **Represent a machine sequence once.** Lower the verified adjacent-order pattern to a shared interval array and permutation constraint before repeated selection expands. Preserve the full evaluator as an oracle on small models. Require O(JM) storage for this pattern, record operand count alongside node count, and retest the seven shapes. Measure peak RSS separately. Wider bit masks alone leave both pair creation and the HXM cost untouched.
3. **Strengthen global bounds on narrow hard shops.** The current static scan already maximizes single-machine release/tail cuts. Faster evaluation of the same inequalities cannot improve the root bound. Test exact two-job relaxations and stronger nonpreemptive machine decisions, compare each against the existing bound, and trigger expensive tests only on bottlenecks. Use [ScheduleOpt’s bound analysis](https://github.com/ScheduleOpt/benchmarks/blob/68e5de6ecf1627425f3e3cbf896341aa053c4846/jobshop/README.md#lower-bounds-certification-and-analysis) and [Tempo’s scheduling search](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.CP.2025.13) as controls. Report additional closures per CPU second. Require each claimed improvement to survive exhaustive small-shop checks.
4. **Make proofs independently checkable.** Log the cap, split orientations, reasons for propagation, learned clauses, assumption scope, and final contradictions. Verify with a separate small checker. First target the 29 one-second closures beyond static bounds. Inject a missing region and a corrupted reason to ensure rejection. Today we can independently reproduce feasibility and some static proofs. Agreement of two solver replays is weaker evidence than verified inference steps.
5. **Establish product compatibility separately.** Start with the failing Mk01 path, then sequence-dependent setups, calendars and resource alternatives. Freeze a new unseen corpus and track parse, compile, first feasible schedule, checked quality and proof separately. Differential testing against licensed 15.0 on tiny complete assignments matters more than a larger count of parse successes.

Parallelism should follow the evidence. Region parallelism is useful for an exhaustive proof if work is balanced. The last LA29 region alone consumed about 15% of all conflicts. Dynamically bisecting stragglers under a disjoint split is a testable improvement. Independent schedule batches may suit SIMD or a GPU. Watch lists, arbitrary reason traversal and irregular backjumping carry divergent control flow. Require a whole-solve benchmark including transfers, scoring and verification before moving them off CPU. The earlier [Metal study](10-cache-performance.md) concerned a different kernel.

## 6 · Measurement and audit

* **Local setup.** Apple M4 Max, 16 CPU cores, 128 GB RAM, release Rust 1.95, OR-Tools 9.15.6755, seed 1. Both solvers in a pair run sequentially, alternating first solver by index. Three pairs may be active at four requested workers per solve, two pairs at eight. Time covers solve including Kortral map creation, excluding setup, launch, script output and independent checks. CP-SAT extraction is outside its solve timer. CSV files include setup and actual solve times. The largest one-second observation was 1.209 s in the eight-worker open run. Timers are cooperative. There was no core pinning or equalization of actual CPU cycles. The compilation pilot also overlapped part of the open five-second comparison. The reported scale test ran separately.
* **Contention check.** One pair at a time, eight requested workers, one second, every tenth instance in sorted order starting at index zero. [Kortral won 19, tied five and lost one](frontier/serial.csv), with eight proofs to five. This checks sensitivity to shared load on 25 cases. It is neither a confidence interval nor an estimate of optimum tuning. Only one seed was run across the broader set. The 189 additional cases now form part of the evaluation history and should be kept out of tuning or replaced for future blind evaluation.
* **Correctness.** Across six configurations we reconstructed all **986** returned schedules using only operation data and saved orders. [The live checker](../scripts/vendor.py) also verified actual times, job precedence, machine exclusivity and objective. A discarded pilot caught slack in the CP-SAT makespan variable. [The revised adapter](../scripts/market.py) uses actual last completion for a feasible solution, requires equality at optimality and keeps the solver bound. A zero-duration task sorts first at a tied start. All main runs restarted after that correction. Left-shifting CP-SAT’s machine orders improved 71 of 242 scores, reducing its one-second mean excess to 11.809%. The 192/47/3 paired result stayed unchanged. Kortral already evaluates earliest starts. Published witnesses were not available for this replay.
* **Limits.** The HXM adapter requests 250 million probes and 10,000 starts. Model files, raw durations, routes, seed, time and workers go into solving. No reference objective is used as a target. The open-subset selector uses reference status only to choose files. The external comparison uses workbook names, dimensions and reference consistency. Commercial proof counts are inferred from identical upper and lower bounds. No external solver verified every negative decision. The data do not support a universal ranking or a 100× or 1,000× speed advantage.

## Reproduction

Follow [the existing environment guide](09-market-assessment.md#replication) and [vendor cache instructions](05-validation.md) for the Python environment and `tmp/vendor/jobshop.zip`. Python with openpyxl 3.1.5 is needed for reporting only. Use the [study workbook](https://github.com/fjyuraszeck/CP-Benchmark), [SchedulingLab data](https://github.com/SchedulingLab/jsp-instances/tree/729a14c47a1cbe6aacbd2d75bdee069e566cbd95) and [ScheduleOpt bounds](https://github.com/ScheduleOpt/benchmarks/blob/68e5de6ecf1627425f3e3cbf896341aa053c4846/jobshop/solutions/bks.json). The [driver](../scripts/frontier.py) and [analysis](../scripts/frontier-report.py) check digests. The raw instance archives and vendor code remain outside the distributed project.

```sh
set -e
mkdir -p tmp/frontier tmp/market-data
curl -fsSL https://codeload.github.com/SchedulingLab/jsp-instances/zip/729a14c47a1cbe6aacbd2d75bdee069e566cbd95 -o tmp/frontier/jsp.zip
curl -fsSL https://raw.githubusercontent.com/ScheduleOpt/benchmarks/68e5de6ecf1627425f3e3cbf896341aa053c4846/jobshop/solutions/bks.json -o tmp/frontier/bks.json
curl -fsSL https://raw.githubusercontent.com/fjyuraszeck/CP-Benchmark/main/A%20Comprehensive%20Benchmark%20of%20CP%20Solvers%20for%20the%20Makespan-Minimisation%20JSSP.xlsx -o tmp/market-data/paper.xlsx
cargo build --offline --locked --release --example market --bin kortral
run=$(mktemp -d tmp/frontier.XXXXXX)
paired_shop_run() {
    tag=$1
    shift
    tmp/market-env/bin/python -B scripts/frontier.py "$@" --orders "$run/$tag.jsonl" > "$run/$tag.csv"
}
paired_shop_run one
paired_shop_run five --subset shared --seconds 5
paired_shop_run hard --subset open --seconds 5
paired_shop_run open8 --subset open --workers 8 --lanes 2
paired_shop_run shared8 --subset shared --workers 8 --lanes 2
paired_shop_run serial --subset sample --workers 8 --lanes 1
python3 -B scripts/frontier-report.py "$run" > "$run/summary.csv" 2> "$run/pairs.txt"
python3 -B scripts/frontier-scale.py > "$run/scale.csv"
```

To recheck just the saved schedules, copy the six paired CSV and JSONL files from [frontier](frontier/) to a scratch directory and pass it to `frontier-report.py`. It writes joined.csv and diagnosis.csv there. Each JSONL record holds the instance ID, solver ID and per-machine job permutations. In paired rows `lb` and `ub` are the solver bound and actual completion, `conflicts` and `attempts` are Kortral’s global analyzed contradictions and repair attempts. The summary labels `cp` and `ORT9.14` distinguish local 9.15 and published 9.14. All averages are arithmetic means of individual ratios. The separate [scale driver](../scripts/frontier-scale.py) uses generated durations from 1 through 99 and shuffled routes with seed 7.

To reproduce the compatibility failure, use [the original ZIP](https://www.hexaly.com/examples/flexiblejobshop.zip) with SHA-256 `c9854dd779f491fa4c11647d6241db85f6bcaba85884ceb0baa4aed0447fe5f3`. Extract its `flexiblejobshop/flexible_jobshop.hxm` and `flexiblejobshop/instances/Mk01.fjs` into a scratch directory. Run `target/release/kortral flexible_jobshop.hxm inFileName=Mk01.fjs hxTimeLimit=1` with paths adjusted to those files. The first missing index is `[0][0][1]`. A future passing test should validate the actual assignment as well as the objective.
