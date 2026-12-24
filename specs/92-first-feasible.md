# 92 · Deterministic construction and time limits

**All five recorded regressions on bmoipr2 and nursesched-sprint-hidden09 cleared.** The previous benchmark missed a nurse schedule twice and returned a weaker nurse bound once. Its bmoipr2 objective regressed twice. The [historical comparison](transfer92/regressions.txt) reconstructs each case by model hash, seed and metric. Across 22 new paired calls, there were five better objectives, six additional plans and no primal losses. One dual comparison went backwards on neos-820879, from 25,007 to 24,995.

## How the repairs work

The first useful decision is often much smaller than the full vector. Both changes apply TRIZ segmentation and separation in time. Make the coupled discrete choices explicitly, reconstruct the dependent values and verify the original rows before spending more work on improvements. The [shared incumbent check](../src/search/mip/construction.rs) preserves each validated improvement. Neither heuristic can certify a lower bound or prune a node.

* [Supply allocation](../src/search/mip/construction/supply.rs) groups demands that share an exclusive activation decision. For each block it tries permitted modes, prices incremental resource overflow and compares supply cost with shortage cost. A first trial allocated to the largest order first and incurred 15.36 billion in total objective. The error was spending scarce capacity on an order that could go elsewhere. Sorting by increasing number of modes before decreasing demand protects less flexible orders. Up to eight passes reconsider blocks, reconstruct resource totals in matrix order and keep checked improvements.
* [Window scheduling](../src/search/mip/construction/windows.rs) identifies assignment slots and the equalities linking them to active and idle intervals. It fills cardinality requirements, lifts occupied runs using the longest supported windows, derives indicator and penalty values, then exchanges assignments between slots supporting the same demands. A fixed shuffle and work cap separate the repair order from the tree seed. Additional constraints are checked after reconstruction. If the first reconstruction fails, the existing general search remains available.
* [Root work](../src/search/mip.rs) can use up to seven eighths of the remaining search time on a model with at least 5,000 variables and a verified construction. After checking the rounded LP point, the solver can return to the saved plan when at most 350 ms remain. Without such a plan the corresponding guard is 5 ms. Interrupted root bounds remain separate from basis information. These thresholds are engineering choices.
* The ordinary [MPS and LP CLI](../src/main.rs) now charges reading and parsing to the requested budget. The output allowance is the smaller of 10% of that budget and 20 ms plus one microsecond per variable. The parsed-model library API still receives a search budget. Proof and IIS paths were left unchanged. Deadline checks are cooperative. Large parsing, presolve, pricing and output operations can still exceed the allowance.

## Measured comparison

The two-second panel comprises 18 minimization models. All four solvers ran at seed zero. The two Kortral builds also ran both targets at seeds one and two. Each target reproduced its objective and lower bound across all three candidate runs. The table gives seed zero, with primal and lower bound in each cell. See [raw calls](transfer92/runs.csv).

| Model | Previous Kortral | Current Kortral | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| bmoipr2 | 15,804,135,860 / −46,630,348 | **−39,023,312** / −46,630,348 | 138,365,439 / −46,418,115 | 1,535,646,703 / −46,422,433 |
| nursesched-sprint-hidden09 | — / 192 | **449** / 215 | — / — | 1,381 / 20 |

HiGHS and SCIP produced stronger bmoipr2 lower bounds. The candidate objectives remain about 15.9% and 32.8% above the respective reference values using absolute reference normalization. Neither target is solved.

| Seed zero across 18 models | Plans | Optimal within scoring tolerance | Finite bounds | Mean clipped primal error | Mean clipped dual error |
|---|---:|---:|---:|---:|---:|
| Previous Kortral | 11 | 3 | 18 | 0.6199 | 0.3722 |
| Current Kortral | 15 | 3 | 18 | 0.4620 | 0.3592 |
| HiGHS | 9 | 2 | 12 | 0.6886 | 0.5396 |
| SCIP | 12 | 5 | 15 | 0.6936 | 0.5379 |

The panel includes all 14 models from experiment 91 and four related scheduling models. Five nurse scheduling models make this a targeted test. The same-family gains should not be extrapolated to the general MILP population. The current build found all four additional schedules, including the newly downloaded medium-hint03 and medium04 at 1,890 and 386. Their reference costs are 115 and 237. Quality remains weak on medium-hint03. See [panel scores](transfer92/results.txt).

## Timing, reproducibility and verification

* On the 22 paired two-second calls, CLI process overruns fell from 18 to 5. The maximum fell from 2.264 to 2.091 seconds. The five remaining overruns occurred on puerua, manna81, neos-820879, uccase8 and triptim2. The external solvers use their internal time limits. The harness records their optimization calls separately from import and checking, whereas Kortral process time includes CLI startup and serialization. The outer wall column includes independent checking overhead.
* On [short budgets](transfer92/short.csv) of 0.25, 0.5 and 1 second across two seeds, all 12 candidate calls returned valid plans within their budgets. The parent found seven plans and exceeded all 12 budgets. Initial checked points took 1.07–1.21 ms inside the supply constructor and 1.60–1.79 ms inside the scheduling constructor. These timings start after parsing and dispatch. At 0.25 seconds both scheduling runs returned 587. At 0.5 and 1 second they returned 449. The half-second dual bounds differed across seeds, so a fixed work order does not make time-interrupted search deterministic.
* [Row and column permutations](transfer92/layout.txt) preserved all four candidate plans. Objectives ranged from −40.32 million to −35.64 million on bmoipr2 and from 475 to 498 on hidden09. Model ordering still affects tie breaking.
* [Independent replay](transfer92/README.md) covers 80 main calls, 24 short calls and eight permutations. All 78 returned assignments were verified using the HiGHS import and SCIP. [Lower bound witnesses](transfer92/bounds.txt) concern the imported binary64 model. All 38 candidate bounds were independently covered. Offline verification never supplies prices or decisions to the timed runs.
* The single-threaded release test suite passed 395 tests with three existing campaigns ignored. New tests exercise constrained supply, reordering, interrupted construction, active and idle windows, penalty recomputation and impossible coverage.

The next priorities are to check deadlines within long-running kernels, make cost ties less sensitive to input order and strengthen bounds while keeping the first checked schedule. The zero online lower bound on medium-hint03 and the neos-820879 dual loss are concrete tests for the next iteration.
