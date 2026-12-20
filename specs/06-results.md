# 06 · Historical 0.1 reproduction report

The measurements below use 0.1. The [0.2 report](08-evidence.md) supersedes them for current builds.

[Protocol](05-validation.md) · [Per-seed CSV](results.csv) · [Data notes](../data/README.md) · [Checker](../scripts/check_bench.py)

## Experiment

Local arm64 macOS, rustc 1.95.0, Cargo release profile, single-threaded solver, seeds 0 through 9, no wall limit. Each row summarizes ten new process runs per start count. Twelve starts means retaining the best of up to twelve descents per invocation. It spends more work. It is not a time-matched comparison. The HXM solver also has a 100,000-probe cap. The first real-valued HXM start uses box midpoints, with randomness in move order. Clustering uses balanced random partitions, and facility search shuffles sites.

The graph references are [published optima](https://people.brunel.ac.uk/~mastjjb/jeb/orlib/files/pmedopt.txt). For Iris the comparison target is the independently rescored 78.851441426146 from the initial run. The [2014 deck, p. 18](https://fredgardi.com/downloads/LocalSolver_EUROPT_2014.pdf) gives a rounded reference of 78.8514 for k=3. Agreement to that precision cannot establish that both experiments used identical input bytes. A hit is within 1e−7 absolute of the unrounded target. Graph objectives are integral.

| Problem and path | Reference | One start, best / median / worst | Hits | Twelve starts, best / median / worst | Hits |
|---|---:|---:|---:|---:|---:|
| pmed1, exchange | 5819 | 5819 / 5819 / 5819 | 10 | 5819 / 5819 / 5819 | 10 |
| pmed2, exchange | 4093 | 4093 / 4103.5 / 4147 | 4 | 4093 / 4093 / 4093 | 10 |
| pmed3, exchange | 4250 | 4250 / 4250 / 4270 | 7 | 4250 / 4250 / 4250 | 10 |
| pmed4, exchange | 3034 | 3034 / 3038 / 3081 | 4 | 3034 / 3034 / 3034 | 10 |
| pmed5, exchange | 1355 | 1355 / 1357.5 / 1375 | 4 | 1355 / 1355 / 1355 | 10 |
| pmed1, HXM | 5819 | 5819 / 5819 / 5819 | 10 | 5819 / 5819 / 5819 | 10 |
| Iris, relocation | 78.851441 | 78.851441 / 78.851441 / 78.851441 | 10 | 78.851441 / 78.851441 / 78.851441 | 10 |
| Iris, HXM | 78.851441 | 78.855666 / 78.855666 / 78.855666 | 0 | 78.851441 / 78.851441 / 78.851441 | 10 |

All 160 outputs were checked separately from the Rust objective computations. Python Dijkstra runs from every vertex after applying parallel-edge overwrites. The checker verifies site cardinality, every assigned distance and total cost. The HXM facility input is that independently generated matrix. For clustering, the checker rebuilds means from memberships or assigns observations to the nearest HXM center, respectively.

## Interpretation

The strongest practical finding is the sensitivity of the one-swap neighborhood to initialization. On pmed4 the worst single run cost 47 more than the optimum, about 1.55%. Aggregated over five graphs, the specialized solver matched 29/50 with one start and 50/50 with twelve. This is evidence for restarts on this small sample. The first five cases share an instance family and size, so this experiment says little about larger graphs. Search never consulted the references.

On Iris the first HXM run landed about 0.00536% above the comparison value. The assignment formulation reached the target more reliably in this test. A different landscape and starting rule both changed at once, so the comparison cannot isolate a causal explanation. No result here is a runtime or feature comparison with Hexaly. Both HXM benchmark runs return Feasible. No commercial runtime was available for cross-execution.

## Other fixtures

| Model | Result | Independent check |
|---|---|---|
| [Packing](../examples/packing.hxm) | Optimal (16, 9) | Items 2 and 3 weigh 9. Items 0 and 4 tie at benefit 16 but weigh 10. Enumeration visits 64 assignments. |
| [Balance](../examples/balance.hxm) | Optimal 15 | Total duration 30 lower-bounds makespan by 15. A split 8+6+1 and 7+5+3 attains it. |
| [Median](../examples/median.hxm) | Optimal 5 | Enumerate 32 bit vectors. The [path graph](../data/graph.txt) gives the same objective. |
| [Tour](../examples/tour.hxm) | Feasible 12 | The two cheapest incident edges per city sum to 24, counted twice. The returned cycle attains 12. |
| [Circle](../examples/circle.hxm) | Feasible 3 | Endpoints are 6 apart. Their midpoint covers both other points within radius 3. |
| [Centers](../examples/centers.hxm) | Feasible 4 | Each horizontal pair has two unit residuals. A cluster mixing rows incurs at least 50. |

With the 0.1 executable, run `scripts/bench.sh` and compare `tmp/results.csv` with [the snapshot](results.csv). The checker uses Python 3.10+ with assertions enabled. Small floating differences may occur across platforms. Run `cargo test --locked --release` for offline fixtures after dependency installation.
