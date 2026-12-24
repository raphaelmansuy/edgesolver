# Kortral against the optimization frontier

**22 December 2026 · Independent numerical checks of local runs · No third-party replication**

**Verdict.** Kortral is a credible challenger for a few structured problems and a useful candidate for generating plans under short deadlines. I would pilot it for fixed-route job shops. I would keep HiGHS or SCIP as the general open-source MILP default and benchmark commercial engines directly before a major procurement. I would reject claims of overall leadership, parity with the best commercial solvers, or hard real-time guarantees.

The key limitation is the ability to turn more computation into a smaller, trustworthy interval around the optimum on unfamiliar models. Kortral can find the right answer and spend thousands of nodes unable to rule out a better one. It can also return a valid but economically poor plan. The difference determines whether customers can use the result.

[Reproduction guide](assessment94/README.md) · [Five-second data](assessment94/runs.csv) · [Twenty-second data](assessment94/runs-long.csv) · [Paired comparisons](assessment94/contrast.txt) · [Prior development report](93-integer-cuts.md)

## 1. What I would choose today

| Decision | Evidence for Kortral | Recommendation |
|---|---|---|
| Short-budget fixed-route job-shop makespan | Strongest replicated pattern within the project. Two comparisons against CP-SAT favor Kortral, with significant limits on task diversity. | Pilot against the actual factory model and multiple specialists. |
| Structured binary coverage, assignment and selected schedules | Large wins when the formulation exposes exploitable structure. | Run Kortral as a candidate and validate the returned plan on the original model. |
| Unfamiliar general MILP | Useful early plans, inconsistent quality, weak proof progress in several direct comparisons. | Start with HiGHS and SCIP. Evaluate Kortral as an additional source of incumbents under the same total CPU budget. |
| Continuous LP and repeated LP reoptimization | Competitive on some small problems, substantial slow tail in earlier tests. | Prefer a mature LP solver until broader tests establish a workload-specific advantage. |
| Routing | Competitive distance results, uncertain effect size and material overruns. | Retest with identical fleet assumptions, a hard clock and stronger routing baselines. |
| Broad CP, nonlinear, mixed-integer nonlinear, conic, black-box and GPU workloads | Evidence varies from small correctness tests to no comparable study. | No defensible frontier ranking. Evaluate each class separately. |
| Audited optimality or strict deadlines | Independent checks are unusually valuable here. Proof export and timed return remain limited. | Require an external checker, a fallback plan and an enforceable outer deadline. |

Confidence is high that the evidence cannot support general leadership. Confidence in an exact ranking on any diverse population is low. A single counterexample defeats universal dominance. A single favorable suite cannot establish it.

## 2. A new test of generalization

I used the existing experiment 93 release library without changing solver logic. The working tree includes changes after b3df7de. [Hashes](assessment94/freeze.txt) identify the actual artifacts. I froze [12 additional MIPLIB collection models](assessment94/panel.csv) before timing. All were retained. The screen excluded the standard [240-model benchmark](https://miplib.zib.de/), names found in the pinned project history and the subsequent panels checked by the [selector](assessment94/freeze.py). Three instances were chosen in each of four matrix-size bands up to 850,000 nonzeros.

This is a test of additional names. Nine have a prior family token, and all three without a detected overlap are in the smallest band. Eleven are labeled easy. The selector requires a finite reference, filters some names including those ending in i, and underrepresents unsupported inputs, infeasibility and large industrial workloads. A prefix or group screen cannot establish mathematical independence. The sample is too small and selective for a population ranking.

**Method.** Apple M4 Max, seed zero, serial calls, rotating order, nominal five seconds each. All three start timing with the model loaded. The [Rust adapter](assessment94/loaded.rs) calls the standard [MILP dispatch](../src/search/mip.rs#L2244) before formatting. The [peer driver](audit67/run.py) times the optimization calls. HiGHS 1.16.1 and SCIP 10.0.2 have four-thread settings. SCIP uses ordinary optimize, without explicitly launching concurrent solves. Kortral uses its native policy, including [up to eight workers](../src/search/lp.rs#L903) for some sparse products. No core pinning or equal CPU consumption was enforced. This measures outcomes under requested wall time. It does not measure speed per core, energy use or time to first solution.

### Five-second results

| Measure out of 12 unless stated | Kortral | HiGHS | SCIP |
|---|---:|---:|---:|
| Numerically checked feasible plans | 9 | 10 | 9 |
| Plans within 1% of reference | 2 | 4 | 3 |
| Plans within 10% | 3 | 5 | 3 |
| Finite lower bounds | **12** | 10 | 10 |
| Bounds within 1% | 2 | 4 | 3 |
| Bounds within 10% | **2** | **7** | **6** |
| Numerical optimal statuses meeting common test | 1 | 2 | 2 |
| Strictly best or sole plan among three | 2 | 4 | 1 |
| Calls over 5.000 seconds | 10 | 9 | 10 |
| Calls over 5.500 seconds | 0 | 1 | 0 |
| Longest solve in seconds | 5.063 | 8.413 | 5.051 |

[Replayed scores](assessment94/results.txt) and [pair counts](assessment94/contrast.txt). Distance is absolute error divided by max(1, absolute reference), using the frozen catalog value as a target. This is a scaled absolute error near zero. It differs from the solver's own primal-dual gap. A reference can be rounded or best known. Missing outputs receive no threshold credit. Numerical optimality requires native optimal status and agreement of both endpoints and reference within 10⁻⁶ absolute or relative tolerance. HiGHS terminated drayage-25-27 within its native gap tolerance. Its remaining interval was about 1.915 on 102,184, so the common test counts that separately. This is a scoring convention, not evidence of a wrong answer.

**When both returned a plan**, Kortral beat, tied and lost to HiGHS 1/3/4 and to SCIP 5/2/2. On common lower bounds those counts were 1/3/6 and 3/3/4. The positive comparison with SCIP deserves credit. Magnitude matters too. On map14860-20 Kortral returned zero versus −680 and −719, with a reference of −922. A count of feasible outputs hides the entire difference.

Across all models, mean scaled errors capped at one, charging one for a missing output, were 0.621, 0.466 and 0.614 for plans and 0.387, 0.363 and 0.513 for bounds in table order. This scoring rewards avoiding missing and very bad results. Under it Kortral beats SCIP on bounds, despite losing 2 to 6 on the near-reference threshold. Different users reasonably prefer different tradeoffs.

**Deadline sensitivity.** HiGHS took 8.413 seconds on proteindesign121pgb11p9. Discarding outputs after 5.5 seconds leaves all three with nine plans and lowers HiGHS to six bounds within 10%. Its shared-plan advantage over Kortral persists. This sensitivity test cannot reconstruct an interrupted solve. The [earlier CLI](93-integer-cuts.md) met 88/88 measured deadlines with a finishing reserve. The library timer here has no such reserve. Most Kortral overruns were small, with a worst excess of 62.5 ms. The interface and definition of a deadline materially change the answer.

### What another fifteen seconds bought

I chose three cases **after seeing the five-second outcomes** to examine proof stagnation, a severe loss and an early win. These are independent restarts at twenty seconds, not continuations or a representative scaling study. Entries give minimizing plan / lower bound, rounded for readability.

| Model | Kortral at 5 s | Kortral at 20 s | HiGHS at 20 s | SCIP at 20 s |
|---|---:|---:|---:|---:|
| opt1217 | −16 / −19 | −16 / −19 | −16 / −16 | −16 / −16 |
| drayage-25-27 | 347,383 / 27,971 | 310,664 / 28,008 | 102,184 / 102,182 | 102,184 / 101,058 |
| sp97ic, millions | 539.3 / 363.0 | 486.9 / 408.2 | 458.1 / 423.1 | 467.2 / 422.4 |

[All nine plans replayed](assessment94/results-long.txt). Each peer beat Kortral on all three bounds and two objectives, tying the third. On drayage the Kortral plan still cost about **3.04 times** the best observed, and its lower bound improved by only 36.26. On sp97ic Kortral initially beat both peers by a large margin. Both overtook it. Its value there depends on when the decision must be made.

## 3. Why the gap persists

For minimization, a feasible solution supplies an upper bound U. A valid relaxation or exhausted search establishes a lower bound L. Knowing U is good does not remove the need to exclude every cheaper feasible point. Finding a finite L can be almost free if the variables have finite boxes. The useful quantities are time to an acceptable U and how quickly the unresolved interval U − L shrinks.

### A controlled experiment on proof progress

On opt1217 the continuous relaxation gave −20.02139. Kortral found −16 but its bound remained −19 as reported nodes rose from 3,843 to 18,051. HiGHS and SCIP each reached −16 at one reported node in about 23 and 104 ms respectively in the five-second comparison. Node definitions differ, so this is evidence about the outcome at the root, not relative cost per node.

I reran SCIP with a one-node limit and toggled presolve and separation. All four configurations found −16.

| [SCIP diagnostic](assessment94/root.csv) | Lower bound | Applied cuts | LP iterations |
|---|---:|---:|---:|
| Standard | −16 | 104 | 1,305 |
| Separation disabled | −20 | 0 | 869 |
| Presolve disabled | −16.964 | 934 | 4,237 |
| Both disabled | −20.021 | 0 | 946 |

The intervention changes proof progress dramatically with the same incumbent. Presolve changes the representation on which separation acts. Nine times as many applied cuts achieved less in the no-presolve run. These controls isolate configuration effects in SCIP on one model. They do not identify the particular missing Kortral cut or imply that copying 104 inequalities would fix it.

### Three distinct engineering problems

1. **Strengthen and reuse the relaxation.** Valid inequalities remove fractional solutions. Propagation tightens domains. A warm basis makes the next optimization cheaper. The value of a cut depends on bound improvement after reoptimization, its fill cost and what it enables later. The [HiGHS separation loop](https://github.com/ERGO-Code/HiGHS/blob/v1.16.1/highs/mip/HighsSeparation.cpp) couples propagation and resolution. [SCIP 10.1](https://scipopt.org/doc/html/RN10.php) includes an interface comparing multiple cut families on an aggregation and improvements to conflict analysis. Our local SCIP is older. Test these interactions against Kortral's [recent integer cuts](93-integer-cuts.md) with matched work and equivalent reformulations.
2. **Coordinate discrete decisions.** A low-cost fractional assignment can split flow or capacity in ways the physical system cannot execute. Local rounding can destroy balance. Kortral's [cycle-based repair](../src/search/mip/construction/cycle_cover.rs) addresses one such structure. On drayage, independently test continuous completion, propagation under tentative integer fixings and large reversible neighborhoods. The endpoint data identify both a primal and dual failure. They cannot attribute failure to a particular heuristic.
3. **Allocate work using measured progress.** [Deterministic budgets](../src/search/mip/work.rs) make comparisons easier. Static caps based on dimensions cannot tell whether a relaxation is providing useful guidance. Track first checked incumbent, time spent in unsuccessful recognizers, factorization fill, LP iterations per bound improvement, and valid bounds at interruption. Compare the default with the specialist layer disabled and a prespecified staged policy. Keep scheduling deterministic by using work units for policy decisions and a separate wall-time guard.

## 4. What can be independently trusted?

**Plans.** All 28 reported plans at five seconds and nine at twenty passed [replay](assessment94/audit.py). SCIP checked each original-space assignment. Separate calculations on the HiGHS import recomputed row activities, bounds, integrality and objective. Maximum permitted primal violation was 10⁻⁶, with objective comparisons at absolute 10⁻⁶ or relative 10⁻⁸. Each solver therefore faced a check outside its own engine. All 37 still passed the numerical residual test after [rounding integer coordinates](assessment94/rounding.csv) and leaving continuous coordinates unchanged. A targeted retest of [beavma](assessment94/beavma.json) returned 383,285 and zero rounded residual. The [previous failure](assessment86/rounding.csv) did not recur. These tests do not prove exact feasibility on all decimal inputs.

**Lower bounds.** None contradicted the frozen references or checked plans within tolerance. A stronger [offline test](assessment94/support.csv) backed **8 of 12 Kortral lower bounds** using exact rational arithmetic on the HiGHS binary64 import. Given row prices y, minimize y times each row activity over its allowed interval and the reduced costs c − Aᵀy over the variable boxes. Their sum plus the objective offset is a lower bound by construction. Check an objective lattice before rounding up. A sufficiently strong independently derived bound supports the reported scalar without replaying the tree.

The test did not establish opt1217, haprp, drayage-25-27 or satellites4-25. An LP witness can be weaker than a correct integer bound. Failure to dominate is inconclusive. Conversely, strong support can accompany a weak answer. On sp97ic the offline witness was 422.1 million against Kortral's 363.0 million at five seconds. On neos-827015 the witness was about 2.098 against zero. This identifies room to improve relaxation progress. The extra work used a separate solver and time budget, and none of it was supplied to the competitors.

**Portable proof.** All three solvers agreed numerically on haprp. A [separate five-second proof request](assessment94/proofs.csv) failed to produce a complete Kortral certificate. The [current exporter](../src/search/mip.rs#L2827) reconstructs a tree after the solve and has an explicit 2,000-row ceiling. This single attempt cannot estimate a success rate. For comparison, [SCIP documents exact solving and VIPR verification](https://scipopt.org/doc/html/EXACT.php), including an extra completion step with separation. We did not run SCIP in exact mode. The earlier [experiment 93 proofs](transfer93/bounds.txt) supporting 170 candidate bounds across builds were also external evidence, distinct from production proof export.

**Input coverage.** I reran the [four prior indicator import probes](assessment86/indicators.csv). Kortral and HiGHS again rejected those MPS files. SCIP read the indicators. Explicit rejection protects against silent model changes, but a user with those files still cannot solve them directly in Kortral. These are separate interoperability tests, outside the 12-case denominator.

## 5. Reconcile this with the earlier apparent wins

The [latest internal comparison](93-integer-cuts.md) recorded 22/26 feasible Kortral plans against 12 for HiGHS and 15 for SCIP at two seconds. The gains are real on those inputs. The workload composition and timer matter.

| Earlier panel, seed zero | Kortral plans | HiGHS | SCIP | Kortral uniquely best or sole plan |
|---|---:|---:|---:|---:|
| 18 development targets and controls | 16 | 9 | 12 | 10 |
| 8 additional cases, final retest | 6 | 3 | 3 | 4 |
| New 12-model assessment at five seconds | 9 | 10 | 9 | 2 |

[Recomputed from final build and peer rows](assessment94/contrast.py). Five of the ten unique wins on familiar cases came from related nurse models. The final retest followed inspection of the first results. The earlier Kortral CLI included startup, reading and formatting while the peer timers covered optimization. The new comparison changes both models and time budgets. The shift cannot be assigned entirely to overfitting or entirely to stronger competitors at five seconds.

Recent progress includes closing manna81 at −13,164, restoring the neos-820879 bound to about 25,052–25,062 with a 26,803 plan, and better CLI deadline handling. The remaining gap on neos-820879 was about 6.5%. On uccase8 a row permutation took the bound from 11,039.74 to zero. [Paired retests](transfer93/paired.txt) still showed a weaker loopha13 bound and six primal and two dual losses at short budgets. On the eight additional cases all six available final objectives tied the previous Kortral build. In [experiment 85](transfer85/effects.txt), removing three signed-coverage wins left both builds with 16 optima on 84 cases. These are reasons to split by family and test equivalent encodings before crediting a general algorithmic advance.

## 6. Where the December 2026 frontier actually sits

There are two different questions. Local measurements tell us which solver was better on a specific machine and budget. Public comparisons tell us the scale and variety of evidence an external claim must survive.

* **General MILP.** [Mittelmann's 18 December benchmark](https://plato.asu.edu/ftp/milp.html) reports COPT 9 solving 225 of 240, Optverse 210, HiGHS 1.16.1 187 and standard SCIP 10.0.0 136. This used perturbed, preprocessed instances, a two-hour cap and different hardware. Kortral was absent. No inference from 1/12 here to a two-hour solve count is defensible. The [benchmark index](https://plato.asu.edu/bench.html) explains the absence of several commercial engines. COPT led that table. It cannot establish the winner over omitted solvers.
* **Commercial frontier.** [Gurobi 14.0](https://www.gurobi.com/company/newsroom/gurobi-releases-version-14.0-with-major-performance-advances-to-expand-what%E2%80%99s-possible-with-optimization) expanded PDHG and work on early feasible solutions in November. That release describes capabilities and vendor measurements. No local matched comparison here establishes a multiplier against Gurobi, CPLEX, Xpress or COPT. Even matching both local open-source peers would leave an important comparison unresolved.
* **LP.** On [31 earlier loaded relaxations](assessment86/lp.txt), three repetitions per solver, 28 were optimal on every repetition for both. Kortral was faster on ten. The median ratio of model medians was 1.51× Kortral time divided by HiGHS time. A few severe losses matter in a search tree. These measurements predate the latest solver changes. [December LPopt](https://plato.asu.edu/ftp/lpopt.html) targets an optimal basic solution and reports 65 solves for COPT and 51 for HiGHS. Comparing residual convergence alone misses basis quality and the next reoptimization.
* **Scheduling.** In [16 generated job shops](assessment86/shop.txt) with one second and eight requested workers, Kortral won 11, tied five and lost none against one CP-SAT formulation. Median makespan reduction was 2.67%. All machine orders were replayed. Bottleneck cases tied. Searching changes to critical machine arcs can directly improve the longest path once routes are fixed. Flexibility, calendars and setups change the problem. CP-SAT won four divisions of the [2026 MiniZinc Challenge](https://www.minizinc.org/challenge/). A separate [332-job-shop study](https://www.mdpi.com/2227-7390/14/12/2179) found OptalCP established 191 optima versus 144 for OR-Tools. Kortral was absent. These results justify a serious specialist trial, with no basis for a general CP crown.
* **Routing.** The [100-case Set X study](55-measured-roadmap.md) scored 73 wins, one tie and 26 losses against PyVRP on distance. Mean improvement was only 0.13%, with the reported interval spanning zero. Median elapsed was 1.212 versus 1.017 seconds and the Kortral maximum was 4.804 seconds. Time and magnitude make the raw win count a poor purchasing criterion.
* **Other domains and accelerators.** [Prior tests](55-measured-roadmap.md) include 48 generated CP problems, ten equality-constrained quadratics and sixteen bilinear cases. They support specific correctness claims. They cannot rank Kortral across MiniZinc, CUTEst or MINLPLib. The Metal experiment at 4,096 variables took about 69 ms against about 14 ms on a different native CPU method. This is an end-to-end warning, not a comparison of identical kernels. Sparse products move indices and values for few arithmetic operations. Measure bytes moved, synchronization, factorization fill and verified time to target before investing in more GPU kernels. No measured case here establishes broad GPU leadership.

## 7. What would change my recommendation

1. **Protect the strongest niche.** Freeze real scheduling families by factory or generator, including flexible routes, sequence-dependent setups, outages and rolling rescheduling. Compare with tuned CP-SAT, OptalCP, CP Optimizer and Hexaly where available. Measure feasibility, makespan and repeatability at matched worker counts and 1, 10 and 60 seconds. Require a positive family-level confidence interval for the improvement and no unacceptable tail losses before advertising leadership.
2. **Make the MILP claim falsifiable.** Publish a frozen build and evaluate the full public benchmark plus separate held-out families, infeasible cases and input compatibility. Use a fixed one-thread track and a matched multicore track, multiple seeds and row and column permutations. Record checked trajectories at 1, 5, 30, 300 and 3,600 seconds. Keep every failure in the denominator. Report area under primal and dual error curves, solved count, shifted geometric mean time, peak memory and deadline percentiles. Publish raw assignments and bounds with their assurance level.
3. **Prioritize general root strength and repair.** Reproduce the one-node experiment across families. Compare presolve, separation, warm starts and their interactions by verified bound gain per second and per nonzero added. Test coordinated repair separately. Treat these 12 names as development data from now on. Accept a change only after comparing unseen families and inspecting the worst regressions.
4. **Test the business case for a portfolio.** Kortral supplied two uniquely best five-second plans here. Giving three solvers five seconds each triples nominal resource use in serial execution. Compare a fixed-budget Kortral warm start plus HiGHS or SCIP against that same peer using the whole budget. Include handoff cost, verification and failures. This is the shortest route to learning whether the additional engine creates value.
5. **Separate assurance from speed.** Persist a checked incumbent and valid bound before expiry. Verify integer actions after conversion. Publish proof success by model size, explicitly handle unsupported constraints and test forced interruption. A single reproducible invalid result or unjustified optimality claim should block that release path.

**Bottom line.** The most credible near-term leadership opportunity is short-budget structured scheduling. The strongest general MILP opportunity is complementary early plans. The largest demonstrated weakness is closing the gap reliably across formulations and budgets. Spend the next research effort on that bottleneck and on tests capable of disproving progress.
