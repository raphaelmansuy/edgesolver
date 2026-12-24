# 12 · How close is Kortral to published Hexaly and LocalSolver results?

19 December 2026 · [Time and allocation study](11-frontend.md) · [Prior market methodology](09-market-assessment.md) · [Job-shop and clustering data](published/comparison.csv) · [Routing checkpoints](published/routing.csv)

## What can be compared

These experiments compare objective quality on overlapping instances. They do not establish a speed or memory ratio. The [Hexaly benchmark overview](https://www.hexaly.com/benchmarks) describes quality under a runtime limit. The [ASU logs](https://plato.asu.edu/ftp/hex_hgs_logs/Hexaly/) show optimization progress at integer seconds. Neither provides a comparable breakdown of HXM compilation, result construction, JSON output and allocation counts for our models. The previous [12.72× knapsack improvement](11-frontend.md) uses an older Kortral build as the denominator. Its 24.71 ms includes startup, solving and writing 100,000 decisions. The synthetic rate-card case has no published peer run.

For minimization the reported mean is the unweighted arithmetic mean of 100 × (objective / reference − 1) over instances. A match to a best known solution (BKS) or a known optimum is a quality hit. Record a closed job-shop bound separately. All new Kortral runs use one worker on the M4 Max from [11](11-frontend.md). The [market adapter](../examples/market.rs) starts the search clock after model construction. The [independent checker](../scripts/vendor.py) validates the returned schedules and tours outside the clock.

## Vehicle routing

The [ASU table](https://plato.asu.edu/ftp/hex_hgs.html) and [individual logs](https://plato.asu.edu/ftp/hex_hgs_logs/Hexaly/) cover seven X-series rows with 100–128 customers and a 300-second ceiling. ASU ran Hexaly 15.0.20260724 on 12 threads on an AMD Ryzen 9 5900X. Kortral used the same nominal seed 1 and one CPU worker, with separate runs limited to one and ten seconds. Both minimize distance alone. The Kortral harness removes the template’s fleet-size objective, retaining the route constraints. X-n101-k25 uses 26 vehicles in the Kortral solution. The suffix is not an enforced cap in these runs.

| Checkpoint | Mean gap to BKS, Kortral | Mean gap to BKS, Hexaly 15 | Kortral lower / tied / higher | BKS hits Kortral / Hexaly |
|---|---:|---:|---:|---:|
| 1 second | 0.300% | 0.610% | 3 / 1 / 3 | 2 / 2 |
| 10 seconds | 0.242% | 0.163% | 1 / 3 / 3 | 3 / 4 |
| Published final, up to 300 seconds | — | 0.041% | — | — / 6 |

The early lead depends on the sample and seed. Across three Kortral seeds the one-second means were 0.300%, 0.885% and 0.457%, averaging 0.547%. At ten seconds the largest Kortral shortfall was [X-n129-k18](https://plato.asu.edu/ftp/hex_hgs_logs/Hexaly/X-n129-k18.hxl) at 29206 versus 28948. The largest Kortral advantage was [X-n125-k30](https://plato.asu.edu/ftp/hex_hgs_logs/Hexaly/X-n125-k30.hxl) at 55726 versus 56117. Hexaly eventually reached 55700 on that instance.

ASU log entries are periodic snapshots from longer solves. A solver may allocate effort differently under a short deadline. Matching seed numbers do not imply identical random sequences. Kortral elapsed times slightly overshoot the requested budgets. The [raw comparison](published/routing.csv) records those times, final published bounds and durations. Hexaly reports an optimal solution on X-n110-k13 with a displayed bound one unit below the incumbent. We count objective matches independently of proof status. The [vendor’s 0.5% one-minute figure](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) covers the wider X suite up to 1,000 customers. It cannot be ranked against seven small instances.

## Job-shop scheduling

[Spec 15](15-frontier.md) expands the workbook comparison to 242 instances, four published solvers and a local CP-SAT baseline.

The Kortral figures below preserve the baseline used in [13 · Job-shop search and proofs](13-job-shop.md). The later study replays the same archive with the new solver. Running the comparison script on the current source measures the new search.

We joined all 53 files in the public Hexaly job-shop ZIP to the [2026 study](https://www.mdpi.com/2227-7390/14/12/2179) and its [workbook](https://github.com/fjyuraszeck/CP-Benchmark). They comprise 40 Lawrence, 10 Applegate–Cook and three Fisher–Thompson instances. Names and dimensions match. The workbook reports equal reference bounds throughout this subset. The comparison concerns Hexaly 14.0 running with defaults on an Intel Core i7-10750H and a 600-second ceiling. Kortral used the unmodified vendor script, seed 1 and a one-second ceiling. The comparator represents a previous release. Hexaly 15 [reports further improvements](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) on a different, flexible job-shop benchmark.

| Measure over 53 cases | Kortral | Published Hexaly 14 |
|---|---:|---:|
| Mean makespan excess over optimum | 1.580% | 0.377% |
| Optimal makespan found | 25 | 38 |
| Optimality reported with closed bounds | 15 | 28 |

Hexaly returned a shorter schedule in 27 cases, the same makespan in 24 and a longer schedule in two. On ORB04 Kortral reached 1011 versus 1013, both above 1005. On ORB09 Kortral reached the optimum of 934 versus 939, with no Kortral proof. The selection covers 53 of 332 published instances and omits the huge shops. The time limits differ by a factor of 600. No time-to-target inference follows.

## Clustering

The [EUROPT 2014 presentation, PDF page 18](https://fredgardi.com/downloads/LocalSolver_EUROPT_2014.pdf#page=18) reports LocalSolver 4.0 values for Iris and Ruspini at k = 2 through 10. We used the current vendor datasets and unchanged set-based kmeans.hxm, seed 0 and 12 starts. The [comparison script](../scripts/published.py) recomputes all cluster memberships, centroids and squared errors. On Ruspini at k = 10, Kortral returned 4463.18 versus 4856.98 for LocalSolver 4.0, about 8.11% lower. The historical reference is 4446.28. At k = 4 both report about 12881.1. [Hexaly 13.0](https://www.hexaly.com/benchmarks/hexaly-vs-gurobi-k-means-clustering-mssc) later reported a mean gap of 0.0% to one decimal place on each dataset with a minute per run. Kortral averaged approximately 0.079% on Ruspini against the rounded 2014 references.

Treat this comparison as indicative. The slides do not pin input hashes, exact seed or identical formulations. Two observations in the vendor Iris file differ from the repository's data/iris.csv. Kortral even falls below two old Iris references. We therefore avoid pooling gaps or treating tiny differences in the last printed decimals as wins. The current Hexaly benchmark and the 2014 table have different reporting precision.

## Replication

Use the [market environment](09-market-assessment.md#replication), [cached original programs](05-validation.md), Python 3.10+ with openpyxl for the workbook, and the current release binary. Save the results workbook from the linked repository as tmp/market-data/paper.xlsx. The runner checks SHA-256 for the workbook, job-shop archive and pinned model and data members. The following commands write fresh files in tmp. The routing script reads the recorded [one-second replay](published/replay.csv) by default.

```sh
cargo build --release --locked --bin kortral --example market
python3 -B scripts/published.py > tmp/comparison.csv
tmp/market-env/bin/python -B scripts/cache-runs.py > tmp/published-replay.csv
for id in X-n101-k25 X-n106-k14 X-n110-k13 X-n115-k10 X-n120-k6 X-n125-k30 X-n129-k18
do
  curl -fsSL "https://plato.asu.edu/ftp/hex_hgs_logs/Hexaly/$id.hxl" -o "tmp/front-$id.hxl"
done
tmp/market-env/bin/python -B scripts/published-routes.py tmp/published-replay.csv > tmp/routing.csv
```
