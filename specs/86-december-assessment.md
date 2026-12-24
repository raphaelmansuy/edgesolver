# Kortral against the frontier, 22 December 2026

**Decision.** I would pilot Kortral for low-latency fixed-route job shops. I would add it as a candidate to a mixed-integer solver portfolio when a verified incumbent has value. I would keep a mature solver as the default for unfamiliar MILPs, continuous LPs and high-consequence decisions. I would reject a claim of general state-of-the-art performance.

The strongest negative evidence is where the improvements disappear. The strongest positive evidence is that Kortral wins a scheduling comparison even after changing the instances and giving CP-SAT eight workers. The most consequential reliability issue is the distance between a solver status, a usable discrete decision and a portable proof.

[Method and replay](assessment86/README.md) · [New MILP calls](assessment86/runs.csv) · [LP timings](assessment86/lp.csv) · [Scheduling](assessment86/shop.csv) · [Previous experiment](85-signed-coverage.md)

## What the evidence supports

| Workload | Judgment | Evidence that would change it |
|---|---|---|
| Fixed-route job-shop makespan | Credible specialist contender at one second | Blind tests against specialist search, OptalCP, CP Optimizer and Hexaly across sizes, budgets and industrial constraints |
| Signed binary coverage and some set partitions | Exceptional results inside a recognizable structure | Independent family holdouts and behavior when equivalent models obscure the structure |
| General MILP | Useful complementary solver. Weaker average progress than HiGHS on the new shared sample. Split verdict against SCIP | Matched wall time, memory and cores, including longer proof runs, failures and held-out families |
| Continuous LP | Competitive on some small inputs. Serious slow cases and incomplete coverage | Broader sparse LP suites, repeated reoptimization, numerical stress and infeasibility certificates |
| Capacitated routing | Competitive quality, weak deadline evidence | Equal fleets, identical distance conventions, a hard cutoff, matched tuning and multiple seeds |
| General CP, NLP, MINLP, black-box search | No defensible frontier ranking | Public multi-family benchmarks with the appropriate correctness criteria |
| GPU and proof infrastructure | Useful engineering, limited demonstrated coverage | Verified end-to-end acceleration on representative hardware and much broader portable proof success |

This assessment measures revision b3df7de on one Apple M4 Max. It draws on new local runs, historical project artifacts and external research. Gurobi, CPLEX and COPT were unavailable for direct testing. Any claimed multiplier against them would be invented. No independent third party has replicated these new measurements.

## 1. How much of the MILP progress transfers?

[Experiment 85](transfer85/proved.txt) raised the count of reported optima from 16 to 19 on 87 models. On k1mushroom, splice1k1 and hypothyroid-k1, independent integer checks established the three optima, including on equivalent layouts. That is a real algorithmic achievement. All three are variations of signed coverage. The solver finds a small set of choices behind thousands of dependent variables. Their aggregate contribution is large precisely because the instances become much simpler under this representation.

[Removing those three](transfer85/effects.txt) gives **16 optima each on 84 models**, 60 feasible plans for the new build against 61 for the parent, and slightly worse mean primal and dual errors. The [serial retests](transfer85/losses.txt) did not reproduce the individual losses. The defensible conclusion is that broad improvement remains unestablished. Claiming either broad progress or a systematic regression would overstate this evidence.

### A new test outside the standard benchmark

I selected [12 models](assessment86/panel.csv) from the [MIPLIB collection](https://miplib.zib.de/set_collection.html) before running the solvers. The screen excluded the 240 benchmark models, prior names and related prefix or group names and selected three per size band through 350,000 nonzeros. Nine carry the easy label, three hard. This is a small, deliberately different sample with finite references. It excludes large parts of industrial practice, including infeasibility. A name screen cannot guarantee unseen mathematics.

**Four out of twelve were unusable directly in Kortral.** Both Kortral and HiGHS rejected the MPS INDICATORS section. SCIP read all four and instantiated indicator constraints. This is a material interoperability advantage for SCIP. Rejecting unsupported input explicitly protects correctness. The [import probe](assessment86/indicators.csv) says nothing about how quickly SCIP could solve those four models. I kept them in the coverage denominator and compared optimization on the other eight without reformulating or replacing any.

| Nominal time | Solver | Checked plans / 8 | Plans within 1% | Bounds within 1% | Mean primal error | Mean dual error |
|---|---|---:|---:|---:|---:|---:|
| 2 s | Kortral | 6 | 3 | 4 | 32.6% | 34.9% |
| 2 s | HiGHS 1.16.1 | 7 | 3 | 4 | 28.7% | 25.0% |
| 2 s | SCIP 10.0.2 | 4 | 1 | 3 | 53.8% | 37.5% |
| 5 s | Kortral | 6 | 3 | 4 | 32.9% | 34.9% |
| 5 s | HiGHS | 8 | 3 | 4 | 15.6% | 15.6% |
| 5 s | SCIP | 6 | 2 | 3 | 36.7% | 25.4% |

[Recomputed scores](assessment86/results.txt) use absolute distance from the catalog reference divided by max(1, absolute reference). Each error is capped at 100%, with a missing result charged 100%. These are separate measures of plan quality and bound strength. They are sensitive to objective offsets, hide very large misses and differ from a solver's reported optimality gap. All three returned finite bounds on the eight shared inputs. That count alone discriminated nothing.

**The warning is progress with time.** Increasing the nominal budget by 2.5× left Kortral's plan coverage unchanged and barely moved either error. HiGHS improved both measures substantially. SCIP closed much of its initial deficit and finished with stronger average bounds than Kortral. These were separate runs, one seed each. A time-limited search can return a worse result under a larger budget when the schedule changes. These samples cannot predict hour-long performance.

**Time accounting changes the result.** The shared runner times the Kortral CLI including launch and parsing, and the in-process peer solve after parsing. The separate driver clock includes checking. The two slowest HiGHS returns arrived after 7.79 and 8.82 seconds of driver time. Counting returns after 5.5 seconds as missing gives six plans for each solver. Mean primal / dual errors then become 32.9% / 34.9% for Kortral, 27.8% / 30.6% for HiGHS and 36.7% / 25.4% for SCIP. This [sensitivity calculation](assessment86/diagnosis.txt) is retrospective. There was no external kill at 5.5 seconds. Peer settings requested four threads and Kortral's sparse kernels can use eight. The prior large-model experiment had [19 of 23 Kortral calls over 2.2 seconds](transfer85/proved.txt). No solver here earns a hard real-time guarantee.

### What a buyer would have received

Selected five-second outcomes below are plans / lower bounds. Smaller plans and larger bounds are better. A dash means no feasible assignment.

| Instance | Reference | Kortral | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| nh97_potential | 1,418 | 1,430 / 1,418 | 1,479 / 1,398 | 1,439 / 1,394 |
| umts | 30,090,328 | 34,080,206 / 29,131,969 | 32,108,102 / 30,010,974 | 33,548,269 / 29,145,618 |
| arki001 | 7,580,813 | — / 7,580,119 | 7,583,729 / 7,580,373 | — / 7,580,098 |
| queens-30 | −40 | −35 / −71 | −39 / −70 | −33 / −900 |
| ci-s4 | 3,336.24 | — / 61.91 | 3,708.30 / 1,888.70 | 5,453.20 / 216.87 |
| ger50_17_trans | 7,393.26 | 10,111.60 / 0 | 57,940.88 / 7,058.45 | — / 7,060.68 |

There is a compelling case for complementarity. On nh97_potential, Kortral supplied the best plan and floor. On ger50_17_trans it produced a much better plan and an almost useless bound. SCIP supplied a strong floor. Kortral improved on both peers' available plans in those two cases at both budgets. Only nh97_potential had a strictly stronger Kortral bound than both at five seconds. All eight had a HiGHS plan by the end of its full run, so Kortral added quality rather than coverage. This retrospective comparison gives the peers two runs. It measures overlap and does not rank equal-cost portfolios.

The counterexample to a universal claim is straightforward. A customer with ci-s4 receives no feasible plan from Kortral at either budget while HiGHS supplies one. On [physiciansched6-2 in the prior study](transfer85/peers.csv), HiGHS proved 49,324 in 6.98 reported seconds. Kortral returned [no plan and 13,070.5 as a lower bound](transfer85/long.csv) after roughly ten seconds. Neither a fast parser nor another pattern-specific proof resolves that failure.

## 2. Correctness has layers

I replayed **all 37 returned MILP assignments** using SCIP on the original model and recomputed residuals and objectives with NumPy on a separately imported HiGHS matrix. All passed at the stated tolerance. I then rounded integer decisions, left continuous values unchanged, checked every row and reoptimized the continuous variables with the integers fixed. The [rounding audit](assessment86/rounding.csv) found a practical hazard.

* On beavma, Kortral reported Optimal at 383,284.999096 with an integer deviation below 9.8×10⁻⁸. Rounding that deviation away broke a row by 0.001391. Both time settings returned the same issue. Reoptimization restored feasibility at 383,285. All 37 discrete patterns admitted a continuous completion.
* This is an example of tolerance amplification. A small change to a discrete variable can be multiplied by a large coefficient. The numerical answer passed the requested test. A downstream application that executes rounded decisions without repair can violate the model.
* The Kortral [portable proof attempts](assessment86/proofs.csv) for beavma and qnet1 both failed to produce a complete certificate within five seconds. The solver declined to claim proof. This does not refute their numerical optima. The [general proof path](../src/search/mip.rs#L2782) also excludes models with more than 2,000 rows. Both tested models were below that ceiling.
* HiGHS reported Optimal on beavma with a native relative gap of about 0.00960%. The table retains its incumbent and bound. The replay labels that a gap stop. SCIP offers a [numerically exact mode with optional proof logging](https://scipopt.org/doc/html/EXACT.php). We used its default numerical mode.

For operational deployment I would require original-space validation, explicit integrality handling, a continuous repair step where needed and a visible assurance level per answer. A valid witness, a numerical bound and an independently proved optimum support different decisions.

## 3. The LP gap is real and uneven

The previous [LP study](roadmap/lp.csv) compared an Kortral process with an in-process HiGHS solve. Its 6.49× median ratio exaggerated what could reasonably be attributed to the numerical kernel. I repeated the comparison with **both models loaded before starting the timer** and solution formatting outside it. The [Rust adapter](assessment86/lp.rs) calls the ordinary solve dispatch. Three repetitions per solver on each of 31 hash-matched continuous relaxations produced [186 timings](assessment86/lp.csv).

* Kortral reported optimality on all three repetitions for 28 models. HiGHS did so for 29. On 28 common cases the objectives agreed within tolerance. Kortral was faster on ten and slower on eighteen. The median ratio of per-model medians was **1.51× Kortral time / HiGHS time**.
* The tail matters. Kortral took about 0.919 s against 0.0305 s on neos-1456979 and 0.249 s against 0.0240 s on neos-3083819-nubu. Its largest relative wins included sub-millisecond solves. A count of wins undervalues the cost of the slow cases.
* Kortral returned a feasible LP solution on cod105 where HiGHS timed out without one. On the ns1208400 relaxation, HiGHS reported optimality while Kortral returned Unknown. Neither closed qap10. These are continuous relaxations only.

[Residual and timing summary](assessment86/lp.txt). The build changed between the historical and current runs. Startup overhead cannot explain the entire change in ratio. The tests also do not isolate repeated basis updates, degeneracy, numerical conditioning or reoptimization after branching. Those are the costs that propagate through an MILP tree.

## 4. Scheduling is the strongest commercial hypothesis

The earlier [242-case fixed-route comparison](roadmap/shop.csv) gave Kortral 216 wins and 26 ties against a one-worker CP-SAT formulation. I tested the current binary on **16 new generated job shops**, four shapes crossed with independent routes, similar routes, a shared bottleneck and common flow order. Both requested eight workers and one second. Machine orders were reconstructed to remove avoidable slack from either solver's schedule.

[Kortral won 11, tied five and lost none](assessment86/shop.txt). Median makespan reduction was 2.67%, mean 3.83%. All 32 machine orders replayed and both solvers stayed below 1.1 seconds in this experiment. All four bottleneck instances tied. On the 60×12 common-order case the makespans were 4,059 versus 4,524. These cases share a generator. One run per shape and regime cannot quantify industrial reliability or the effect of thread count.

The mechanism makes sense. Once each machine order is specified, a precedence graph determines the earliest possible schedule. Searching changes on critical paths concentrates work on decisions that can move the makespan. A general CP model must discover much of this structure through propagation and search. Flexible machine assignment, setup transitions, release dates, calendars and rescheduling can change the problem materially.

CP-SAT is a serious comparator. It won four divisions of the [2026 MiniZinc Challenge](https://www.minizinc.org/challenge/). That gives no basis to rank Kortral against general CP engines. A separate [2026 study of 332 job shops](https://doi.org/10.3390/math14122179) used 600 seconds and reported the highest overall proof count for OptalCP, with Hexaly particularly strong at industrial scale. Kortral was absent. A one-second win against a single formulation cannot answer that study's question.

## 5. Why established solvers retain the advantage

The useful unit of computation in MILP is either a better usable plan or the elimination of a region that could contain a better plan. Everything else consumes time and memory. The evidence points to four limitations.

1. **Coordinated feasibility.** On arki001, a near-reference lower bound coexists with no plan. Additional dual accuracy has little immediate operational value. Large integer neighborhoods, reversible propagation and repair matter more. [Kempke and Koch](https://link.springer.com/article/10.1007/s12532-026-00312-7) show how low-accuracy first-order solutions can guide fixing. A [2026 experimental HiGHS study](https://arxiv.org/abs/2609.22938) also evaluates explicit heuristic budgets. It is a research build, separate from the HiGHS binary here.
2. **Proof progress per reoptimization.** On ci-s4 both the plan and bound fail. Effective cuts, propagation and warm starts reinforce each other. The [HiGHS separation loop](https://github.com/ERGO-Code/HiGHS/blob/v1.16.1/highs/mip/HighsSeparation.cpp) repeatedly reoptimizes after changes. [SCIP 10](https://scipopt.org/doc/html/RN10.php) adds linear conflict reasoning. Earlier [controlled SCIP measurements](transfer83/controls.csv) showed a substantial separation benefit on lotsize. This is a plausible explanation for part of the general gap. The new runs did not isolate a particular cut or branch rule on ci-s4.
3. **Allocation and interaction.** Kortral has many useful [sequential recognizers and refinements](../src/search/mip.rs#L2499). Each test, transformation and auxiliary solve consumes part of the shared budget. An unusually favorable match can eliminate almost the whole problem. When no match fires, the general algorithm must still deliver. Instrument the opportunity cost of every stage and compare the full solver with the entire specialist layer disabled. Counts of implemented algorithms are a poor proxy for this result.
4. **The frontier keeps moving.** [Gurobi 14.0, released in November 2026](https://www.gurobi.com/company/newsroom/gurobi-releases-version-14.0-with-major-performance-advances-to-expand-what%E2%80%99s-possible-with-optimization), includes a PDHG-based MIP heuristic and concurrent crossover. [HiGHS 1.16](https://github.com/ERGO-Code/HiGHS/releases) changed presolve and parallel MIP behavior. Matching technique names does not measure implementation maturity, integration or reliability. There is no direct evidence here to rank Kortral against the commercial frontier.

## 6. Other domains and the hardware claim

* **Routing.** On the historical [100 Set X cases](roadmap/route.csv), Kortral beat PyVRP 73 times, tied once and lost 26. Mean distance reduction was only 0.132%. Kortral exceeded 1.1 seconds on 73 cases compared with three for PyVRP. The median Kortral duration was 1.212 seconds and its maximum 4.804. That is weak support for a one-second leadership claim. Report fixed-fleet results separately. The comparison concerns the [PyVRP search implementation](https://pyvrp.org/stable/dev/algorithm.html), with no claim against all routing specialists.
* **Nonlinear, global and black-box.** [Ten constrained quadratics and sixteen bilinear cases](55-measured-roadmap.md) are correctness checks. They do not rank stationarity, derivative reliability, nonconvex global bounds or scaling. Compare local NLP with [Ipopt](https://coin-or.github.io/Ipopt/), global MINLP with SCIP and commercial global solvers, and black-box performance through [COCO](https://coco-platform.org/). A global claim based on local stationarity is invalid.
* **GPU.** The [historical Metal tests](roadmap/gpu.csv) passed narrow analytical checks. At 4,096 variables the reported launch time was about 69 ms against about 14 ms for the [native CPU path](roadmap/sparse.csv). Sparse kernels can be bandwidth-limited. Transfers, preprocessing, synchronization, branching and final validation still consume wall time. GPU LP systems such as [NVIDIA cuOpt](https://docs.nvidia.com/cuopt/user-guide/latest/convex-features.html) require direct comparisons at comparable tolerances. No new GPU test was run.

## 7. What should receive the next engineering budget?

1. **Protect correctness first.** Make rounded-and-repaired solutions, explicit unsupported-model diagnostics and machine-checkable proof coverage release metrics. Add indicator import with semantic equivalence tests. Treat proof gaps and timeouts as reported outcomes.
2. **Defend the scheduling niche.** Commission a blind, independent test against multiple engines. Use realistic shop constraints, multiple seeds, one and eight workers, and 1, 10, 60 and 600 second hard limits. Publish the distribution of makespans, time to first plan and proof counts.
3. **Measure the fallback before adding more recognizers.** Profile untouched families with and without each specialist layer. Prioritize first feasible plan on arki001-like systems, cut and basis reuse on ci-s4-like systems, and LP tail latency. Track primal and dual progress over time, as motivated by [MIPfeas](https://www.gams.com/blog/2026/03/expanding-the-focus-introducing-the-mipfeas-benchmark/). Preserve a final group of uninspected families. These twelve are now development data.
4. **Make the claim falsifiable.** On a preregistered, family-weighted panel, require comparable validated coverage, better time-integrated quality under equal resources, no increase in invalid outputs, and gains that survive removing the strongest family. Publish failed runs and independent replication. Until then, the strongest claim is short-budget scheduling competitiveness and several excellent structure-specific integer algorithms.
