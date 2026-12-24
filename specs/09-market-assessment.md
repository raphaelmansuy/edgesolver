# 09 · How Kortral 0.2 compares with leading optimizers

**19 December 2026** · [Release evidence](08-evidence.md) · [Per-instance results](market/summary.csv) · [Replication](#replication)

**Historical baseline.** See [the expanded December comparison](15-frontier.md) for the 242-shop evaluation and updated recommendations. The [subsequent Rust changes and new replay](10-cache-performance.md) supersede these Kortral results. Running the harness on the current checkout measures the updated solver.

## Decision

Use Kortral for experiments with the [supported HXM subset](07-gap-analysis.md), especially when an inspectable Rust implementation matters. For a deployment where route cost, schedule length or a guarantee of optimality drives the decision, choose a specialist today.

| Workload | What we measured locally | Decision |
|---|---|---|
| Capacitated vehicle routing | HGS beat Kortral in 21 of 21 comparisons. Kortral routes cost 28.21% more on average relative to HGS. | Try HGS for this exact problem and PyVRP for supported variants. Benchmark Hexaly on the actual business constraints. |
| Job-shop scheduling | CP-SAT beat Kortral in 18 of 24 comparisons and tied in six. Kortral schedules took 5.71% longer on average relative to CP-SAT. | Use CP-SAT as the open baseline. Evaluate OptalCP for proofs and Hexaly for very large shops. |
| Single-capacity 0–1 knapsack | Kortral proved seven of eight optima. RECORD proved all eight with lower median setup plus solve time on each. | Kortral is closest here. Use RECORD as the performance target when exactness matters. |
| General mixed-integer programming | Kortral cannot yet enter a standard MIPLIB comparison. | Retain a general MIP solver. Do not infer a ranking from a single capacity constraint. |

Those first two percentages average **paired objective ratios**, each computed as 100 × (Kortral / peer − 1) for the same instance and trial. They measure extra distance or makespan. A 28% longer route says nothing about how many additional CPU seconds would recover the difference. The [earlier 100× results](08-evidence.md) measured improvements over older Kortral code. **There is no evidence of a 100× advantage over a market leader.**

## How strong is the evidence?

**Direct evidence.** We ran 284 trials on one machine. The 207 main trials comprise [162 against library solvers](market/local.csv), [21 HGS runs](market/hgs.csv) and [24 RECORD runs](market/record.csv). The remaining 77 test changes in [routing logic](market/probe.csv), [knapsack settings](market/controls.csv) and [time budget](market/long.csv). Of 284 attempts, 278 returned independently checked feasible solutions. Six HiGHS runs returned no incumbent. The production solver was unchanged.

**Published evidence.** We compared objectives on shared instances with independent studies, and reviewed the broader benchmarks below. We did not run licensed Hexaly, OptalCP, IBM CP Optimizer, Gurobi or COPT locally. Different machines, threads, model formulations and time limits rule out commercial speed ratios. A shared objective value can show the size of a quality shortfall.

**Coverage.** The 23 inputs include eight Fisher–Thompson and Lawrence job shops, all seven small X rows with a 300-second limit in the ASU routing table, and two knapsacks at each of four sizes. Some were already used for development. Three runs help expose sensitivity to seeds and timing. They do not make 23 selected problems a representative sample of industrial instances. No conclusions here about time windows, nonlinear models, peak memory, parallel scaling or the full [source compatibility corpus](07-gap-analysis.md).

### Measurement contract

- Apple M4 Max, 16 cores, 128 GiB, arm64 macOS 27.2.1, rustc 1.95.0 release, Apple clang 21, Python 3.12.14. Runs were serial, with a single worker per solver. Main library order rotated across instances and trials. HGS, RECORD and diagnostics were separate passes. No core pinning.
- Requested search time was one second, with seeds 1, 2 and 3 where supported. The OR-Tools knapsack solver and RECORD use repeat numbers in the seed column. Kortral knapsack is deterministic as well. Kortral used 10,000 starts and 250 million iterations as upper limits so ordinary CLI defaults would not stop search prematurely.
- For Kortral the [Rust adapter](../examples/market.rs) times HXM preparation from bytes already in memory, then the solve call. Python peers include file parsing and native model construction in setup. Process startup, imports, output and external checking are excluded. RECORD times reading stdin, adding items, then solving. It ran to completion without an internal deadline, with a 30-second process guard. All solves took under 3 ms. HGS uses one CPU second and its recorded elapsed time includes launch, reading and output. The first HGS launch took 2.06 seconds and the median was 1.04 seconds. These are **soft search budgets**, with observable overshoot and different setup costs.
- The [independent Python checker](../scripts/vendor.py) replays durations, precedences and machine order, reconstructs all routes and depot legs, and sums item weights and values. Reference values never guide search. Raw rows retain status, objective, available bound, timings, method and route count. Rerunning the harness regenerates and checks the witnesses in temporary storage.
- A **hit** equals the [reference objective](market/references.csv). A **proof** counts an exact solver reporting optimality, including a completed exact algorithm. This counts status, without claiming an externally verified proof certificate. The bound column copies the objective for exact methods without a separate bound API. A heuristic matching a reference stays feasible.
- Mean gap below is the arithmetic mean of 100 × (value − reference) / reference for minimization, with the sign reversed for maximization, over all returned solutions. Missing solutions count against hit rates and are excluded from mean gaps. Per-instance tables show medians across three runs. Per-row sums are formed before taking median elapsed time. We do not pool unrelated objectives into one speed score.

## Vehicle routing has the largest shortfall

The seven [X instances](https://github.com/PyVRP/Instances/tree/7474b068a8effa7f39448b241314b615c9271525/CVRP) have 100–128 customers. The objective is total Euclidean distance rounded to nearest integer **per arc**. Each customer must be served once, each route must respect capacity, and up to one vehicle per customer is available. The number in the instance name does not enforce a fleet cap. HGS reached 27,591 on X-n101-k25 with 26 routes.

The original Hexaly example minimizes vehicles before distance. To align objectives we removed only `minimize nbTrucksUsed;` from a temporary copy after checking its hash. This particular test uses an **adapted model**. The job-shop and knapsack scripts ran unchanged. See the [adapter and formulations](../scripts/market.py).

| Instance | Best known | Kortral | Kortral distance probe | PyVRP 0.14.1 | HGS 2.0.0 | Published Hexaly 15, 300 s |
|---|---:|---:|---:|---:|---:|---:|
| X-n101-k25 | 27591 | 32926 | 31320 | 27720 | 27591 | 27591 |
| X-n106-k14 | 26362 | 29446 | 29238 | 26497 | 26463 | 26362 |
| X-n110-k13 | 14971 | 20316 | 19069 | 14971 | 14971 | 14971 |
| X-n115-k10 | 12747 | 18305 | 16854 | 12747 | 12747 | 12747 |
| X-n120-k6 | 13332 | 18893 | 19827 | 13450 | 13332 | 13332 |
| X-n125-k30 | 55539 | 63028 | 62344 | 56380 | 55643 | 55700 |
| X-n129-k18 | 28940 | 37702 | 36949 | 29208 | 28999 | 28940 |

| Local method | Mean gap to best known | Worst gap | Hits |
|---|---:|---:|---:|
| Kortral | 28.345% | 49.763% | 0/21 |
| Kortral distance probe | 24.844% | 51.020% | 0/21 |
| PyVRP | 0.658% | 1.714% | 5/21 |
| HGS | 0.113% | 0.395% | 10/21 |

Both specialists beat Kortral on every paired trial. In [Mittelmann’s 4 August benchmark](https://plato.asu.edu/ftp/hex_hgs.html), Hexaly 15.0 matched six of these seven references. Its one miss cost 161 extra units. That experiment used an AMD Ryzen 9 5900X, seed 1, 12 threads for Hexaly and serial HGS 2.0.0 and PyVRP 0.13.4. The larger instances and time limits in that study make extrapolation from our seven rows particularly risky.

**Why changing the objective was insufficient.** The [routing kernel](../src/search/routing.rs) mutates a single customer order and splits it into routes. Its internal label compares vehicle count first. A cheaper solution with more routes can be discarded before the HXM evaluator sees it. Full rescoring protects the reported value but cannot restore discarded candidates. The [isolated probe](../scripts/market-probe.py) gives every label the same fleet component. The mean gap fell by 3.50 percentage points, while X-n120-k6 got worse. This single change left most of the disadvantage in place.

**Highest impact change.** Derive the split criterion from the recognized model, keeping fleet priority for genuine lexicographic models. Then maintain route loads and edge costs and evaluate moves between nearby routes. For example, removing a customer replaces two edges with one. Reinsertion changes three more edge terms. With cached loads, a feasible relocation needs only these local differences. Test relocate, exchange, 2-opt*, and SWAP* before investing in more restarts. Compare with [Vidal’s Split algorithm](https://arxiv.org/abs/1508.02759), [HGS-CVRP](https://github.com/vidalt/HGS-CVRP) and [PyVRP’s iterated local search](https://pyvrp.org/stable/dev/algorithm.html). Keep full rescoring and randomized differential tests for accepted moves.

## Job shops expose a search and proof gap

The model minimizes completion time of the last operation. CP-SAT 9.15.6755 uses a fixed duration interval for each operation, job precedence constraints and one NoOverlap constraint per machine. Kortral reads the original interval and machine order model. The formulations represent the same jobs and machines through different variables.

| Case | Optimum | Kortral median | CP-SAT median | Published Hexaly 14 lower–upper | Published OptalCP seconds to proof |
|---|---:|---:|---:|---:|---:|
| FT06 | 55 | 55 | 55 | 55–55 | 1 |
| FT10 | 930 | 1012 | 963 | 858–930 | 1 |
| FT20 | 1165 | 1258 | 1165 | 1165–1165 | 1 |
| LA01 | 666 | 666 | 666 | 666–666 | 1 |
| LA16 | 945 | 987 | 945 | 909–945 | 1 |
| LA21 | 1046 | 1224 | 1133 | 1033–1058 | 4 |
| LA26 | 1218 | 1458 | 1337 | 1218–1218 | 1 |
| LA40 | 1222 | 1448 | 1306 | 1192–1242 | 2 |

Kortral averaged **9.44%** above optimum, reached it in 6/24 runs and proved none. CP-SAT averaged **3.44%**, reached and proved it in 12/24. Kortral’s successes were exactly FT06 and LA01, the two [previously demonstrated cases](08-evidence.md). On the other six jobs the gaps were **12.59% vs 4.58%** and CP-SAT won all 18 pairs. The CP-SAT median solve on FT06 was 3.65 ms while Kortral exhausted one second. This mixes stopping on a proof with continuing to search. We did not measure when Kortral first hit 55.

The last two columns and optima come from the [2026 study](https://www.mdpi.com/2227-7390/14/12/2179) and its [results workbook](https://github.com/fjyuraszeck/CP-Benchmark). Its 600-second runs on an Intel Core i7-10750H covered 332 instances. OptalCP 2026.2.0 certified 191 optima, IBM CP Optimizer 22.1.2 certified 166, OR-Tools 9.14 certified 144 and Hexaly **14.0** certified 116. Hexaly performed particularly well on very large instances. OptalCP’s 3.55% mean primal–dual gap measures separation between its own bounds. Our percentages above measure deviation from known optima. The paper tested an older Hexaly release.

Across the eight shared cases, OptalCP, IBM and OR-Tools each proved all eight in the study. Hexaly 14 found six optimal schedules and closed four bounds. Choosing only small instances favors methods that can prove optimality quickly. The workbook used here had SHA-256 `9f4024f18f11dc510b69e10ae4df02a46d6938225b70f9da153681c1f7252b0c`.

**Mechanism and next experiment.** Kortral [perturbs dispatch priorities](../src/search/scheduling.rs), rebuilding a schedule from eligible operations. Delaying a task off every critical path often leaves the makespan unchanged. Compute longest paths through job and machine arcs, target critical blocks for swaps, reject cycles and update only affected distances. Start the lower bound at the maximum of any job’s processing sum and any machine’s workload. If the schedule reaches it, the bound certifies the optimum for that recognized model. Add propagation and bounded search for remaining cases. Track separately the first feasible schedule, the time to a target makespan and the time to proof.

## Does ten times the budget close the gap?

After the main runs we repeated four cases with seed 1. Each cell shows the same engine at one second and ten seconds. These are [eight additional calls](market/long.csv), with no averaging or best-of-three selection.

| Instance | Reference | Kortral 1 → 10 s | Peer 1 → 10 s |
|---|---:|---:|---:|
| FT10 | 930 | 1012 → 980 | CP-SAT 963 → 930 |
| LA40 | 1222 | 1448 → 1400 | CP-SAT 1306 → 1229 |
| X-n101-k25 | 27591 | 33909 → 31790 | PyVRP 27720 → 27591 |
| X-n115-k10 | 12747 | 18525 → 16568 | PyVRP 12758 → 12747 |

Kortral improved every objective. In **all four** cases its ten-second result was worse than the peer’s one-second result. On FT10, CP-SAT reached the optimum but reported a lower bound of 828, so it still lacked a proof. These cases were chosen after seeing the main results. They support prioritizing algorithm changes and do not estimate a universal speed multiplier.

## Knapsack is closest to competitive

One binary decision per item, one weight capacity, maximize total value. HiGHS 1.16.1 used the direct binary model with both MIP gap tolerances zero. OR-KP is the dedicated OR-Tools 9.15 multidimensional branch-and-bound solver applied to one dimension. [RECORD](https://arxiv.org/abs/2604.05232) is a 2026 research solver for exact knapsack. The [driver](../scripts/market-record.py) replaces only main in the [pinned source](https://gitlab.com/renanfernandofranco/record/-/blob/e25e9facb27438db3212956c07f247cc165aac1a/source/RECORD.cpp), passes the same input format and exports selected items. This comparison includes a leading research method outside the commercial product set.

Median **setup plus solve**, in milliseconds. An asterisk denotes a returned solution below optimum. A dagger denotes an optimal value without proof by that engine. A dash means no incumbent in any repeat.

| Items / sample | Optimum | Kortral | RECORD | OR-KP | HiGHS |
|---|---:|---:|---:|---:|---:|
| 100 / 1 | 41700 | 0.31 | 0.22 | 0.11 | 4.17 |
| 100 / 2 | 38400 | 0.36 | 0.18 | 0.16 | 12.67 |
| 1000 / 1 | 396688 | 4.61 | 1.42 | 1.28 | 202.17 |
| 1000 / 2 | 407933 | 1.91 | 1.31 | 1.11 | 129.16 |
| 10000 / 1 | 4092641 | 19.52 | 12.05 | 129.66 | 2006* |
| 10000 / 2 | 4085792 | 56.85 | 12.06 | 129.76 | 2037* |
| 100000 / 1 | 40686622 | 249.32 | 116.32 | 14619† | — |
| 100000 / 2 | 40542543 | 235.23* | 118.30 | 14504† | — |

- **Equal evidence of exactness.** On the seven instances both Kortral and RECORD solved exactly, Kortral took 1.44–4.71 times as long by median setup plus solve. Tiny times are sensitive to clock resolution and machine load. At 100,000 / 1 the solve calls alone took 38.03 vs 2.73 ms. HXM preparation accounted for most of Kortral’s elapsed time. RECORD also spends most of its elapsed time reading and adding items.
- **The second large case changes the conclusion.** Kortral scored 40,542,538, five short (0.0000123%). RECORD found 40,542,543. The independent fractional relaxation sorts by exact rational value per weight and fills remaining capacity with a fraction of the next item. Rounding its upper bound down proves 40,686,622 and 40,542,543 on the two large cases when paired with the feasible witnesses. This also certifies the OR-KP values independently. OR-KP itself reported proofs on only 18/24 trials, versus Kortral 21/24 and RECORD 24/24.
- **A discontinuity in the algorithm.** After reduced-cost fixing, the [dense dynamic program](../src/search/kernels.rs) would require 25,327,863 and 344,407,050 cells respectively. The second exceeds the 80-million-cell guard. Kortral immediately returns the density heuristic, leaving search time unused. Increasing the deadline will not fix that path. Consider a sparse frontier of nondominated weight and profit pairs or a bounded search around the fractional item. Test strongly correlated, subset-sum and high-coefficient families from [Pisinger](https://hjemmesider.diku.dk/~pisinger/codes.html) before increasing the memory cap.
- **Settings matter.** With reduction enabled, OR-KP’s initialization alone cost around 13.5 seconds per 100,000-item instance. The [control](market/controls.csv) disabling it brought total median time to about 1.03 seconds on each. It missed the first optimum by one and hit the second. At 10,000 items the control took 38 and 274 ms against 130 and 130 ms by default. The same change can help or hurt.
- **General MIP comparison.** HiGHS proved the 100 and 1,000 item cases. Under the one-second request it spent about two seconds on 10,000 items and returned weak incumbents, then 2.8 seconds on 100,000 with none. Disabling presolve recovered incumbents on the two largest instances, still about 97.6% below optimum. A longer MIP time limit or a supplied starting solution could change these outcomes. This measures one formulation under a short limit.

## Where the commercial market stands

[Hexaly’s stable download](https://www.hexaly.com/download) lists 15.0 dated 3 December. [15.5](https://www.hexaly.com/beta-versions) is a beta dated 7 December. The [15.0 release announcement](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) reports a 0.5% mean gap to best-known distances on X instances in one minute and a 4.5% mean optimality gap after ten minutes. The latter uses solver bounds, so a larger number after more time is consistent with improving solutions. These vendor statistics and the independent shared-instance comparison answer different questions.

For general MILP, [Mittelmann’s 18 December main table](https://plato.asu.edu/ftp/milp.html) covers 240 perturbed and presolved MIPLIB 2017 problems with a two-hour limit on a Ryzen 9 5900X. Non-successes receive the time limit in the shifted geometric mean. Selected entries follow.

| Solver | Solved | Shifted geometric mean, seconds |
|---|---:|---:|
| COPT 9.0.0 | 225/240 | 71 |
| Optverse 2.0.1 | 210/240 | 173 |
| HiGHS 1.16.1 | 187/240 | 432 |
| SCIP/spx 10.0.0 | 136/240 | 1003 |

COPT led that table. The [benchmark coverage notes](https://plato.asu.edu/bench.html) explain why Gurobi, CPLEX and Xpress are absent. [Gurobi 14.0](https://support.gurobi.com/hc/en-us/articles/360048138771-Gurobi-release-and-support-history) shipped in November. This table cannot rank it or resolve procurement across all commercial products. Kortral has no general MPS import, LP relaxation, branch-and-cut tree or general MIP dual bounds. Its MIPLIB score is **unmeasured**. Using the HiGHS knapsack result to infer a Kortral vs COPT or Gurobi speed ratio would be invalid.

## What would change the decision?

These are proposed engineering targets for the next release, with fresh evaluation instances kept apart from tuning.

1. **Routing first.** On held-out X cases covering 100–1,000 customers, measure time to 5%, 2% and 1% from the same frozen references. The first milestone is below 5% mean gap at ten seconds with no missed customers or capacity violations. Include a second track preserving the original fleet-first HXM objective. Report fleet and distance in order.
2. **Scheduling second.** Add lower bounds and critical-block search. Compare on unseen Lawrence, Taillard and larger shops. Target a mean gap within one percentage point of CP-SAT at ten seconds. Record the fraction proved and the distribution of time to first feasible result.
3. **Knapsack in parallel.** Require exact completion of both 100,000-item examples, then measure solve and preparation separately against RECORD on harder families. Include peak memory and the number of items surviving fixing.
4. **A credible speed claim.** Run licensed versions on the same host and customer models. Freeze training and test sets. Compare one worker and a fixed multicore allocation separately, randomize order and repeat across ten seeds. Record incumbents and bounds over time, including timeouts and runs with no solution. For time to target, publish success fractions and censored runs together. Estimate uncertainty by resampling instances, keeping seeds together. Only compare latency at equal quality and proof requirements.

## Replication

To audit the saved results offline with standard Python, run `python3 scripts/market-report.py` from the repository root. It verifies the expected trial matrix, statuses, bounds and references, prints family and paired metrics, and regenerates [summary.csv](market/summary.csv). The ten-second rows are checked separately and excluded from three-run aggregates. Solver correctness checks occur during live runs.

For a fresh run, use Python 3.12, Rust, curl, tar and clang++. The [dependency pins](../scripts/market-requirements.txt) specify the tested solvers. Network access is needed to install dependencies and fetch missing archives and source files. The [manifest](market/inputs.json) pins each input and model by SHA-256. If an upstream example archive changes, the harness stops on changed member content. Keep assertions enabled. Run from the repository root, using a new results directory.

```sh
set -e
cargo build --release --locked --example market
mkdir -p tmp
python3 -m venv tmp/market-env
. tmp/market-env/bin/activate
python -m pip install -r scripts/market-requirements.txt
out=$(mktemp -d tmp/bench.XXXXXXXX)
cp specs/market/references.csv "$out/"
python -B scripts/market.py --fetch > "$out/local.csv"
python -B scripts/market-extra.py --fetch --build-hgs > "$out/hgs.csv"
python -B scripts/market-record.py --fetch > "$out/record.csv"
python -B scripts/market-probe.py
python -B scripts/market-extra.py --adapter tmp/kortral-distance-probe > "$out/probe.csv"
python -B scripts/market.py --controls > "$out/controls.csv"
bash scripts/market-long.sh > "$out/long.csv"
python -B scripts/market-report.py "$out"
```

The [HGS driver](../scripts/market-extra.py) verifies the source archive and builds with C++17, -O3 and -DNDEBUG, also used for RECORD. The [long-run script](../scripts/market-long.sh) fixes case names and seed. The probe builds a temporary source copy offline after Cargo dependencies have been fetched. Omit `--fetch` to reuse cached inputs under tmp. For an individual check use `python -B scripts/market.py --only ft10.txt --seconds 1 --seeds 1`. The raw data are a dated snapshot. Wall-clock search and machine load can change individual results.
