# EdgeSolver, a test of how well the gains transfer

**22 December 2026 · main 9d7cace · Apple M4 Max · [Reproduce the assessment](assessment71/README.md)**

**Verdict.** EdgeSolver has a credible chance to lead in fast fixed-route job-shop scheduling. Its general mixed-integer solver trails HiGHS and SCIP on fresh problems at short time limits. The largest recent wins depend on recognizing specific mathematical structure, and some recognizers depend on the order of the input file. The proof work has real value, with limited coverage. I would pilot scheduling with independently checked schedules and keep general MILP in comparative testing.

The single most revealing result is the value of adding EdgeSolver to a portfolio. On the twelve models used to develop the previous release, EdgeSolver improved six ten-second solutions over the better of HiGHS and SCIP and supplied one solution both missed. On twelve fresh models, it contributed **zero additional solutions, zero better objectives and zero stronger bounds**. The comparison selects the best available peer separately for each model and each metric after the fact. It measures overlap, gives the peers two runs and cannot be used to rank equal-cost solvers. The pairwise results below tell a more nuanced story.

## What would count as leadership?

Consider an optimizer that can evaluate one of two unknown alternatives and must return a measured result. Whichever it chooses, there exists an objective on which the other alternative wins. Randomizing can reduce the worst-case loss but cannot guarantee victory on both objectives. That example already rules out universal dominance over arbitrary problems and budgets. It says little about the gains possible on structured industrial models.

A testable goal is to **deliver the best independently verified result for a specified workload and resource budget**, then expand the set of workloads where the claim survives independent replication. A dispatch operator may need a feasible schedule within one second. A capital planning team may care most about a defensible global lower bound after an hour. They need different scorecards. A single average across unrelated objectives cannot settle either decision.

## 1. A fresh test of general MILP

I froze [twelve additional MIPLIB models](assessment71/panel.csv) before running the solvers. [Selection](assessment71/freeze.py) removed previously mentioned model families by name prefix, excluded infeasible entries and names containing “crypt”, then took three hash-ranked models per nonzero-count band up to 350,000. Eleven have the library label easy, one hard. Related timetabling problems can still share structure. The sample has no large-scale or infeasibility coverage and is small relative to the [240-model benchmark](https://miplib.zib.de/). Treat these models as development data from now on.

The measured [binary](milp70/binaries.txt) matches v17. The baseline predates the LP fixes. All results here are minimizations. A primal value is the cost of a feasible plan, where lower is better. A dual bound is a floor on achievable cost, where higher is better. A tight bound with no plan cannot be deployed.

| Nominal limit | Solver | Feasible / 12 | Primal within 1% | Finite lower bound | Bound within 1% | Mean capped distance, primal / dual |
|---|---|---:|---:|---:|---:|---:|
| 2 s | EdgeSolver | 6 | 0 | 12 | 1 | .775 / .590 |
| 2 s | HiGHS | 10 | 1 | 11 | 2 | .708 / .424 |
| 2 s | SCIP | 8 | 0 | 8 | 0 | .651 / .667 |
| 10 s | EdgeSolver baseline | 6 | 0 | 12 | 1 | .775 / .402 |
| 10 s | EdgeSolver | 6 | 0 | 12 | 1 | .772 / .404 |
| 10 s | HiGHS 1.16.1 | 10 | 2 | 11 | 3 | .522 / .320 |
| 10 s | SCIP 10.0.2 | 9 | 0 | 11 | 3 | .651 / .345 |

No solver reported optimality here. Distances to the published reference divide absolute error by max(1, absolute reference). The mean caps each distance at one and assigns one to missing values. This penalizes failures and masks extreme errors. Objective offsets affect this metric. The reference is a comparison point, and proximity alone gives no certificate.

### Ten-second comparisons

| EdgeSolver against | Endpoint | Edge better | Tie | Peer better | Edge only | Peer only | Neither |
|---|---|---:|---:|---:|---:|---:|---:|
| Baseline | Plan | 1 | 4 | 1 | 0 | 0 | 6 |
| Baseline | Bound | 0 | 9 | 3 | 0 | 0 | 0 |
| HiGHS | Plan | 0 | 0 | 5 | 1 | 5 | 1 |
| HiGHS | Bound | 0 | 1 | 10 | 1 | 0 | 0 |
| SCIP | Plan | 5 | 1 | 0 | 0 | 3 | 3 |
| SCIP | Bound | 0 | 2 | 9 | 1 | 0 | 0 |

The most favorable reading is that EdgeSolver beat SCIP on five of six shared plans and always returned a finite bound. Selection matters. SCIP found three plans that EdgeSolver missed, and HiGHS beat all five shared EdgeSolver plans. At two seconds the current and baseline EdgeSolver returned the same six objective values. At ten seconds the improvement on uct-subprob, 361 to 351, came alongside a worse result on trento1. Three lower bounds weakened. One observation per setting cannot attribute those differences to the code change.

[Raw runs](assessment71/results.csv) retain full precision. Entries below show rounded **plan / lower bound**. A dash means no result for that endpoint.

| Model | Reference | EdgeSolver | Baseline | HiGHS | SCIP |
|---|---:|---:|---:|---:|---:|
| beasleyC3 | 754 | 836 / 641 | 836 / 641 | 754 / 748 | 935 / 753.1228 |
| uct-subprob | 314 | 351 / 242 | 361 / 242 | 346 / 274 | 355 / 270.1518 |
| fastxgemm-n2r6s0t2 | 230 | — / 27 | — / 27 | 527 / 27.01471 | 833 / 27 |
| rococoC11-011100 | 20889 | — / 12306 | — / 12317 | 30199 / 14897 | 23556 / 14931.22 |
| seymour | 423 | 439 / 402 | 439 / 402 | 424 / 409 | 445 / 410.7448 |
| comp21-2idx | 74 | 619 / 2 | 619 / 2 | 121 / 42 | 695 / 13.14444 |
| trento1 | 5189487 | 1.464572e+09 / 5096060 | 1.25881e+09 / 5105987 | 5487330 / 5182759 | 2.648791e+09 / 5183041 |
| istanbul-no-cutoff | 204.0817 | — / 40.25569 | — / 44.02682 | 207.8304 / 70.42783 | 257.2606 / 121.2443 |
| mzzv11 | -21718 | 0 / -26219 | 0 / -26219 | — / — | 0 / -25978 |
| lectsched-5-obj | 24 | — / 5 | — / 5 | — / 15 | — / 15 |
| tbfp-network | 24.16319 | — / 16.16322 | — / 16.16322 | 65.10278 / 23.26154 | — / — |
| academictimetablesmall | 0 | — / -0 | — / -0 | 5132 / 0 | — / 0 |

### How much confidence to place in these results

I checked **117 returned assignments from 168 MILP calls** across the comparison, [serial repeat](assessment71/serial.csv) and [permutation test](assessment71/order.csv). All passed SCIP's original-model checks and separate arithmetic on HiGHS matrices, including objective, integrality and bounds. No reported lower bound contradicted a reference or accepted solution. That last check can detect some errors. It cannot establish that a lower bound holds for every feasible solution. The tests ran locally using independent implementations. External replication remains open.

One seed, three rotating concurrent processes, a short overlap with CPU preparation of permutations, and a CLI versus in-process timing asymmetry limit speed conclusions. The EdgeSolver timer includes startup, parsing and output. Peer timers cover optimization after reading. HiGHS used a four-thread setting and SCIP a four-thread maximum. Actual CPU use was unmatched. Running the two-second comparison one solver at a time reproduced all three feasibility counts. The limit is soft. On trento1, EdgeSolver took 7.27 seconds in the initial run and 6.52 alone, HiGHS 2.78 and 2.86, and SCIP about 2.00 both times. There is no timestamped record of when the first usable result became available. A hard deadline evaluation must capture the last valid answer before expiry.

## 2. Five bounds can be strengthened with plain linear algebra

For a minimization with row limits ℓ ≤ Ax ≤ u, column limits a ≤ x ≤ b and objective c₀ + cᵀx, insert any row price vector y. Split the objective into yᵀAx and the residual (c − Aᵀy)ᵀx. Minimizing those pieces separately over the row and column boxes gives a lower bound for every feasible plan, even an integer plan.

```text
L(y) = c₀ + Σᵢ min(yᵢ ℓᵢ, yᵢ uᵢ) + Σⱼ min(rⱼ aⱼ, rⱼ bⱼ)
r    = c − Aᵀy
```

Zero weights contribute zero. For a nonzero weight an infinite minimizing endpoint destroys a finite bound. The [certificate generator](assessment71/box.py) discards wrong-sign prices on one-sided rows before export. Replay shrinks the price vector if needed for positive-cost variables with no upper bound. The residual is recomputed for the scaled vector. Replay uses [saved prices](assessment71/prices.json) and exact fractions of the HiGHS reader's shortest round-trip decimals. It runs no optimizer. This certifies a floor on the independently read model, subject to that decimal interpretation.

| Model | EdgeSolver 10 s | Replayed floor, rounded | HiGHS plain LP seconds |
|---|---:|---:|---:|
| seymour | 402 | 403.84647 | 0.29 |
| mzzv11 | −26,219 | −22,945.23963 | 13.76 |
| istanbul-no-cutoff | 40.25569 | 51.11 | 0.76 |
| trento1 | 5,096,060.22 | 5,182,758.85 | 1.64 |
| tbfp-network | 16.16322 | 23.26154 | 7.26 |

The [LP diagnostic](assessment71/relax.csv) relaxed all integer variables and allowed one HiGHS thread up to 30 seconds. Price generation was separate from timing. Four relaxations finished in under ten seconds. The fifth exceeded the MILP budget. The certificates establish mathematical bounds. EdgeSolver did not produce them in the timed runs. Even HiGHS's timed MILP run did worse than this LP on mzzv11. A weak floor can be a rational trade if search delivers a valuable plan in return.

The experiment separates three engineering problems.

1. **Recover a strong continuous bound.** Five floors fell below the plain relaxation, three matched it and four exceeded it. Instrument original-space prices after presolve, scaling, first-order iterations and basis recovery. Record bound quality per millisecond and keep the strongest validated global bound. Compare a warm dual-simplex fallback with the current policy on stagnation. On seymour, an independently checked integral objective lattice would let us round the displayed floor up to 404. HiGHS still reached 409.
2. **Exploit integrality.** On comp21-2idx the continuous relaxation is zero. EdgeSolver reached 2 and HiGHS 42. On lectsched-5-obj the corresponding numbers are 0, 5 and 15. Faster convergence to the same relaxation cannot close those differences. Measure the effects of propagation, clique and cover separation, mixed-integer rounding and branching individually. Track improvement per unit time, matrix growth, reoptimization time and cut validity. On beasleyC3 EdgeSolver already raised 40.43 to 641, evidence of useful integer reasoning even though both peers reached at least 748.
3. **Build a useful plan.** On trento1 the replayed floor lies within 0.13% of the reference. The EdgeSolver incumbent costs about 282 times the reference. On academictimetablesmall the floor equals the reference but EdgeSolver found no plan. Test feasibility-first repair using integer-domain propagation, restricted subproblems and continuous completion. Once feasible, target high-cost choices in local search. Record time to the first checked point and time to a useful objective separately. A zero incumbent on mzzv11 is feasible and still 21,718 away from the reference.

## 3. Does the solver recognize the problem if the file changes?

The [preceding campaign](70-integrity-and-bounds.md) went from 5 to 12 feasible solutions, six reference matches and four checked optima on its twelve development models. That comparison used v15. I reran the current v17 with the same seed and two-second request in three layouts. I shuffled only the constraint declarations or only intact column blocks within their integrality marker runs. HiGHS verified equality of named coefficients, sides, domains, objective and offset. All points were checked on the original input.

| Layout | Feasible | Within 1% | Reported optimal | Mean capped primal distance |
|---|---:|---:|---:|---:|
| Original | 12 | 7 | 3 | .140 |
| Row permutation | 11 | 5 | 1 | .298 |
| Column permutation | 9 | 5 | 1 | .416 |

| Model | Original plan / bound | Reordered rows | Reordered columns |
|---|---:|---:|---:|
| net12 | 214 / 214 | 337 / 0 | 337 / 0 |
| radiationm18-12-05 | 17,566 / 17,566 | 44,557 / 17,562 | 42,930 / 17,562 |
| piperout-08 | 125,055 / 125,055 | 125,055 / 125,055 | 125,055 / 125,055 |
| nu25-pr12 | 54,405 / 53,905 | 53,910 / 53,501 | 53,905 / 53,504 |

The strongest evidence is the method change. On net12 the survivable-network algorithm finished in 30 ms. Both permutations went to the general solver and used about two seconds. The [network reader](../src/search/mip/construction/survivable.rs#L23) infers edge counts and paid variables from consecutive prefixes. The [interval algorithm](../src/search/mip/construction/segments.rs#L114) checks specific row and column positions. The [block relaxation](../src/search/mip/construction/blocks.rs#L20) uses the first row and ordered link blocks. The [refinement selector](../src/search/mip.rs#L2268) returns the first matching method. These choices can make equivalent presentations trigger different mathematics. There is no need to assume explicit instance-name dispatch to explain the effect.

Some permutations helped. On nu25-pr12 the column shuffle found the reference plan while weakening its bound. On piperout-08 the integer-channel route remained effective throughout. One permutation per axis, no equivalent peer stress test and timed search variation prevent any claim that all differences come from the readers or that competitors are invariant.

**Highest-value architecture change.** Identify row and variable roles by domains, coefficient signs and magnitudes, degrees and incidence relationships. Recover a mapping to the specialist's local representation. Validate every required equation and inequality against the original model. When multiple mappings fit, use deterministic tie handling or decline the specialization. Make recognition, construction, bound generation and verification separately observable. Test renamed, permuted and positively rescaled equivalents along with near-misses in which a single changed coefficient must invalidate a structural proof. Keep the original solver as a fallback.

## 4. Can customers trust the answer?

I reran the [five LP probes](check70/probes.csv). All three solvers returned 2 on all five. Before the repair, EdgeSolver returned 7 on four and could certify the wrong parsed model. I also reran [32 proof variants and four rejected source mutations](check70/verify.py) and [128 bounded integer programs](check70/enumerate_lp.py). All 128 matched independent enumeration and passed VIPR verification. This is meaningful evidence for the tested LP subset.

The [source verifier](../scripts/check_vipr.py) compares the original model against the proof, including bounds, integer domains and objective, and checks the witness. General proof coverage remains narrow. The [VIPR path](../src/search/mip.rs#L2663) excludes more than 2,000 rows. That alone rules out **nine of the twelve fresh models and all four previous headline optima**. The remaining three fresh models pass only the size test. No fresh optimum was reported.

I reran the separate [combinatorial lower bounds](milp70/bounds.py) for net12 and radiationm18-12-05 and the [strictly cheaper cutoff checks](milp70/pipe.py) for nu25-pr12 and piperout-08. All four supported the previous optima. These checks differ in assurance from a portable derivation for an arbitrary input. Publish the assurance level for every result, distinguishing a checked witness, a screened bound, a replayable lower bound and a matching proof. Keep explicit unsupported-input errors. Test infeasible and unbounded models with verifiable certificates too.

## 5. Where EdgeSolver could lead

The evidence below comes from archived campaigns. I [recomputed the main comparisons](assessment71/diagnose.py) from their CSV files. These are historical results from different builds. I did not rerun these full suites on v17.

| Area | Best evidence | Assessment |
|---|---|---|
| Fixed-route job shops | [242 one-second cases](roadmap/shop.csv), 216 wins, 26 ties, zero losses against the tested one-worker CP-SAT model. Median makespan reduction 8.96%. Reported optima 59 versus 23. Neither exceeded 1.1 seconds. | Strongest candidate for a narrow leadership claim. [Twelve later synthetic cases](review69/shop.csv) yielded seven wins and five ties, including four bottleneck ties. They cover only four underlying job sets. |
| Capacitated vehicle routing | [100 Set X instances](roadmap/route.csv), 73 wins, one tie, 26 losses against PyVRP. Mean distance reduction 0.13%. EdgeSolver exceeded 1.1 seconds in 73 cases versus three for PyVRP. Maximum elapsed 4.80 versus 1.18 seconds. | Competitive routes. Deadline overruns and losses large enough to erase most of the mean gain prevent a speed or quality leadership claim. Repeat with matched fleet and time policies. [Exact routing](roadmap/exact.csv) needs its own proof benchmark. |
| Continuous LP | [31 relaxations](roadmap/lp.csv), 29 joint optimal statuses. On those 29 EdgeSolver was slower in all 29, median paired elapsed ratio 6.49. | Serious end-to-end concern. CLI versus in-process overhead confounds the kernel comparison. Match APIs, tolerances, basis reuse, cold starts and presolve before attributing the difference. |
| General CP, nonlinear and global optimization | [Limited tests](roadmap/domains.csv) on difference constraints, quadratics and bilinear problems. | No credible general ranking. Score feasibility, stationarity and global optimality separately. Include infeasibility and scaling failures. |
| Black-box optimization | [Implementation](../src/search/bbo.rs) with insufficient independent comparative evidence. | Unranked. Assess evaluations to target, noise, rotations and restart failures across dimensions. |

The scheduling result deserves the next external test. A fixed machine order reduces schedule evaluation to precedence propagation along a graph. Search can focus on operations that determine makespan, with inexpensive checks of machine conflicts. Those advantages may change with optional machines, calendars, sequence-dependent setups and multiple objectives. Each extension needs separate evidence.

A [2026 study of 332 job shops](https://www.mdpi.com/2227-7390/14/12/2179) compares OptalCP, CP Optimizer, Hexaly and CP-SAT at 600 seconds. It reports 191 optima for OptalCP. It provides a useful opponent list and no direct rank for EdgeSolver at one second. Likewise the [2026 MiniZinc Challenge](https://www.minizinc.org/challenge/2026/results/) tests a broader range of constraint problems. Even a top job-shop score would leave general CP unranked.

For MILP, the [Mittelmann index](https://plato.asu.edu/bench.html) lists a December 18 benchmark, separate difficult and infeasibility tests, and omissions of major commercial solvers. Two open-source comparisons on one hardware platform cannot establish a world ranking. Include Gurobi, CPLEX, Xpress and COPT where licenses and publication terms permit. Explicitly label untested peers.

### CPU, GPU and compiler investment

The [warm crossover measurements](measure68/crossover.csv) show why a single hardware strategy would be costly. At size 16,384 with uniform coefficients, Metal took 28.34 ms and CPU rPDHG 33.62 ms. With varying coefficients Metal took 137.82 ms, CPU rPDHG 780.27 ms and CPU interior point 71.46 ms. The same GPU can beat one CPU algorithm by a factor of five while losing to another on the same workload.

For a sparse multiply that streams one 32-bit coefficient and one 32-bit index per multiply-add, those inputs alone cost eight bytes for two floating-point operations. That gives at most 0.25 operations per byte before vector traffic, assuming no matrix reuse. Measure bandwidth, synchronization, precision correction and time to a checked result. Batch repeated sparse operations on a resident matrix where reuse justifies it. Prioritize CPU locality for irregular propagation, sparse basis updates and certification. Compare profile-guided builds, vectorization and layout changes on disjoint families, including cold startup. Reject any gain that comes from relaxing feasibility or rounding guarantees.

## 6. What I would fund next

These are proposed acceptance tests. The new twelve models can now diagnose bugs, but they have lost their value as a blind test.

| Priority | Work | Decision rule |
|---|---|---|
| 1. Trust and time | Bind source, mappings, witness and proof. Stream checked incumbents and valid global bounds. Add an external deadline and memory cap. | Reject any wrong status, invalid witness or failed advertised certificate. Count every missed deadline. Report the fraction of results with portable proofs. |
| 2. Transfer | Replace positional recognition for the network and interval algorithms. Generate equivalent layouts and adversarial near-misses. | Recover the same recognized structure and sound bound on at least 20 unseen permutations per supported family. Require safe rejection when proof assumptions fail. |
| 3. General MILP | Trace root relaxation, cuts, time to feasibility, incumbent progress and tree bounds separately. Ablate each new policy against a frozen binary. | On a new family-held sample, reduce missing ten-second plans by at least 25% relative and mean capped bound distance by at least 10% relative. Require replication and report any losses. These targets indicate progress. Leadership still requires beating peers. |
| 4. Scheduling trial | External operators choose held-out instances and competitive formulations. Run at 1, 10, 60 and 600 seconds, single and multithreaded separately. | Claim leadership only for budgets and workloads where independent checks pass, actual time limits hold and the paired advantage over each declared strong competitor survives replication. |
| 5. Broad ranking | Run the entire MIPLIB benchmark, additional private families, infeasible cases and long horizons. Include two CPU architectures and report GPU use separately. | Publish all failures, raw witnesses, resource use, versions, seeds, time to first solution, primal and dual progress over time, proof coverage and shifted geometric mean solve time with declared timeout penalties. |

Use at least five seeds for stochastic comparisons. Hold out entire model generators and application families. Publish a frozen selection protocol before tuning, compare separate solve-only and end-to-end clocks, and estimate uncertainty by resampling families with all paired seeds together. A second operator should reproduce the release from source. Treat model count as the sample size only where the models are genuinely independent.

**My decision today.** Pursue a verified one-second job-shop result as the first leadership claim. Invest general solver effort in transfer, feasibility and reliable LP bounds. Pause expansion into additional problem classes until a new workload reproduces the progress. The most informative future number is how often EdgeSolver improves a checked decision or bound on problems its developers have never examined.
