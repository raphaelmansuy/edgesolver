# How close is EdgeSolver to leading the field?

**21 December 2026 · v0.2.0 · main at 8b68a0f · local audit of the unchanged release binary, with separate checkers**

[Reproduce the audit](audit67/README.md) · [Benchmark results](audit67/results.csv) · [Solution archive](audit67/witnesses.json) · [Parser counterexamples](audit67/probes.csv)

## Decision

**EdgeSolver has a credible opportunity to lead in large fixed-route job-shop scheduling. General optimization leadership is far away.** I would fund a supervised scheduling pilot, keep routing in comparative trials, and block unattended use of arbitrary MPS files until two reproducible wrong answers are fixed. I would stop using zero losses on the development panel as a release objective.

The strongest asset is the ability to exploit structure to make a large decision cheap. The largest risk is confusing success on a recognized representation with success on its underlying problem. Three observations changed my assessment.

1. Two tiny MPS models produced incorrect `Optimal` results with zero reported gap and zero reported violation. One even fooled the usual comparison solver.
2. The prior development results are real. On a fresh sample, EdgeSolver went from finding points in every development run to finding them on seven of twelve feasible models. Five times the budget improved objectives and bounds on some models but did not recover any of the five missing plans.
3. Simply permuting columns took a recent headline result from a 47 ms numerical optimum to no incumbent in two seconds. A different specialized method survived both permutations and retained its proof. These are different engineering outcomes and should be rewarded differently.

## 1. Define the ambition so it can be tested

A universal winner on every problem, budget and metric is an unsuitable engineering target. Consider an arbitrary simulator on a finite domain with at least two unqueried points. Two objective functions can agree on every measurement and have different unique minimizers at those points. No algorithm observing that transcript can certify both answers without assumptions or further evaluations. This argument concerns unrestricted black boxes. It says nothing against winning a defined MILP championship.

Even for one fully specified minimization model, the customer might value the first feasible plan, the best plan by a deadline, a lower bound, an infeasibility proof, or repeatable latency. A better plan can arrive from a solver that cannot prove its quality. A faster proof can consume more memory. Measure all of them.

**A useful ambition is to lead independently reproduced comparisons across declared workload classes, with trustworthy results everywhere supported.** For each class publish the model semantics, input distribution, permitted hardware, deadline and primary metric in advance. Include a fallback for unfamiliar structure. Report losses and failures alongside wins. Label any portfolio that uses outside solvers separately from native performance.

## 2. Two correctness failures outrank every speed improvement

I used the [published MPS grammar for objective sense and named bounds](https://docs.gurobi.com/projects/optimizer/en/current/reference/fileformats/modelformats.html). Both answers follow directly from the variable domains. The [four files](audit67/probes/) differ within each pair by a line break or a bound-set name. All twelve solver calls reported optimality.

| Input | Mathematical optimum | EdgeSolver | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| [Inline OBJSENSE MAX](audit67/probes/inline.mps) | 7 | **0** | 7 | 7 |
| [MAX on following line](audit67/probes/split.mps) | 7 | 7 | 7 | 7 |
| [Binary bound with name collision](audit67/probes/bound.mps) | −1 | **−7** | **−7** | −1 |
| [Same bound with set renamed](audit67/probes/renamed.mps) | −1 | −1 | −1 | −1 |

**Objective direction.** Maximize X with 0 ≤ X ≤ 7. The [header handler](../src/mps.rs#L110) enters the objective-sense section and discards the rest of that line. The default minimization survives. X = 0 is feasible, so even a correct independent primal feasibility check alone misses the error.

**Binary domain.** Minimize 2 BND − X with BND ≥ 0, X binary and BND + X ≤ 7. Therefore 2 BND − X ≥ −1 and (0, 1) attains it. In `BV BND X`, BND names a bound set and also happens to be a column. The [bound parser](../src/mps.rs#L293) uses column-name membership to guess whether the set name was omitted. It applies the binary restriction to BND. X = 7 violates the submitted domain. I inspected the HiGHS import and found the same swapped domain. SCIP retained X as binary. Agreement between two solvers would have reinforced the wrong answer.

**Release gate.** Parse by grammar and record type. Reject unsupported or ambiguous records explicitly. Compare a canonical model after import with an independent representation of the intended model. Include sense, offset, row ranges, integer flags, bounds and names. Test equivalent encodings, malformed inputs, presolve reconstruction and every supported frontend. An exact certificate for a wrongly imported problem still proves the wrong claim. The earlier [FlatZinc and certificate repairs](54-result-integrity-and-frontier.md) are progress. These new counterexamples concern the current MPS path. They do not establish a failure rate or show that the sampled MIPLIB models were misread.

## 3. General MILP under a fresh test

### Why the previous results looked exceptional

I rescored [the previous 31 models](unseen/all0.csv) and [the next four](unseen/check20.csv) across both seeds using the final swap66 columns, before the last Clippy edit. All 35 had informed development. The two experiments used different concurrency. The pooled numbers describe development outcomes.

| Two seconds × two seeds | EdgeSolver | HiGHS | SCIP |
|---|---:|---:|---:|
| Accepted incumbents | 70/70 | 61/70 | 64/70 |
| Solver-reported optimal | 26/70 | 4/70 | 4/70 |
| Reference objective matches where available | 41/66 | 14/66 | 11/66 |
| Within 1% of reference | 51/66 | 30/66 | 22/66 |

On shared finite objectives, EdgeSolver scored 45 wins, 16 ties and zero losses against HiGHS, and 51/13/0 against SCIP. Lower bounds scored 56/14/0 and 58/12/0. Two models lacked references in this comparison. Seeds repeat models. A better incumbent than both peers can still be far from optimal, as on markshare2 with 33 against a reference of 1. On the positive side, I reran the [independent lot-sizing calculation](covers/prove_lots.py) for tr12-30 and the [schedule and cut checks](unseen/verify.py). Those results have mathematical substance.

### What transferred

I froze [14 additional inputs](audit67/panel.csv) from the [240-model MIPLIB benchmark](https://miplib.zib.de/index.html) by deterministic hash and nonzero-count strata before running this comparison. Twelve have finite references and two are infeasible. The size cap was 150,000 nonzeros. All finite cases carry MIPLIB's easy label. Some are related to development families. This is a test of new files, with no assurance of family independence. The sample can disprove a universal claim. It cannot estimate a population win rate or isolate the effect of tuning from differences in difficulty.

| Fresh feasible models, out of 12 | EdgeSolver | HiGHS | SCIP |
|---|---:|---:|---:|
| Feasible at 2 s, seeds 0 / 1 | 7 / 7 | 9 / 9 | 8 / 7 |
| Feasible at 2 s, serial repeat of seed 0 | 7 | 9 | 8 |
| Feasible at 10 s, seed 0 | **7** | **11** | **8** |
| Within 5% of reference at 10 s | 6 | 9 | 8 |
| Within 1% at 10 s | 4 | 8 | 6 |
| Matched reference objective at 10 s | 2 | 6 | 3 |
| Reported optimal at 10 s | 2 | 3 | 2 |
| Lower bound within 1% of reference at 10 s | 5 | 7 | 7 |

At ten seconds EdgeSolver tied HiGHS twice and lost five times on the seven shared points. HiGHS alone found four more. Neither found a point on elvire. Against SCIP the record was two wins, one tie, four losses, one SCIP-only solution and four joint misses. On twelve finite lower-bound pairs EdgeSolver scored **1/7/4 against HiGHS and 2/5/5 against SCIP**. In each two-second seed it won two shared primals against HiGHS. The short-budget lead on those cases did not survive the longer comparison.

| Model, 10 s | Reference | EdgeSolver U / L | HiGHS U / L | SCIP U / L |
|---|---:|---:|---:|---:|
| mc11 | 11689 | 12112 / 9875 | 11689 / 11551 | 11698 / 11570.79 |
| neos-5075914-elvire | 323.84 | — / 278.79 | — / 277.82 | — / 280.48 |
| gmu-35-50 | −2607958.33 | −2605962 / −2608070 | −2607584 / −2608070 | −2604188 / −2608070 |
| sp150x300d | 69 | 69 / 69 | 69 / 69 | 69 / 69 |
| icir97_tension | 6375 | — / 6320.03 | 6393 / 6362 | — / 6357.26 |
| bppc4-08 | 53 | 60 / 52 | 54 / 52 | 55 / 52 |
| CMS750_4 | 252 | — / 250 | 342 / 250 | 261 / 250 |
| swath1 | 379.07 | 381.70 / 0 | 379.07 / 379.07 | 379.07 / 379.07 |
| glass-sc | 23 | 24 / 15 | 23 / 15 | 23 / 14.73 |
| unitcal_7 | 19635558 | — / 19395811 | 20704722 / 19602306 | — / 19449595 |
| irp | 12159.49 | 12159.49 / 12159.49 | 12159.49 / 12159.49 | 12162.38 / 12159.22 |
| wachplan | −8 | — / −9 | −8 / −9 | — / −9 |

U is an accepted feasible objective, L is a reported lower bound and a dash is a missing plan. Values above are rounded for reading. [Full precision](audit67/results.csv) determines scoring. The proximity denominator is max(1, |reference|), including negative objectives. Reference matches and optimal statuses count separately.

**Infeasibility is a separate product capability.** On neos859080 the ten-second run ended Unknown for EdgeSolver after 13,803 nodes. HiGHS and SCIP reported infeasible in 0.077 and 0.346 seconds. All three left fhnw-binpack4-4 unresolved. Unknown is an honest outcome. A customer trying to diagnose an impossible plan still has no answer.

**Evidence limits.** The audit used an Apple M4 Max, three simultaneous jobs, rotating order, native solver defaults with up to four workers requested or allowed, and no pinned cores. CLI time includes launch and serialization while peers time their solve calls. The [serial cross-check](audit67/serial.csv) limits one source of bias. The worst two-second EdgeSolver elapsed time was 2.705 s in the main runs and 2.092 s in the serial run. These data support deadline-quality comparisons under the stated harness. They cannot establish CPU efficiency, hard deadline compliance, energy consumption or commercial parity.

I checked all **133 returned benchmark assignments** across the main, ordering and serial experiments with a HiGHS matrix plus NumPy and an original-model SCIP replay. All passed. No fresh finite lower bound exceeded a reference or a competing feasible value beyond tolerance. None of those screens proves the search tree, every bound, or infeasibility. The four deliberately constructed parser probes are separate. [Checks, versions and hashes](audit67/README.md).

## 4. Does a mathematical insight survive a different file layout?

For twelve recent development targets I kept solver seed zero and a two-second limit. I permuted constraint declarations and entire column blocks within integer-marker segments twice. I compared the resulting matrices by variable and constraint name, including bounds, integrality, objective, sense and offset. Every pair agreed. Each returned point was checked on the original model.

Across 24 comparisons to the original, [reordering](audit67/order.csv) improved four objectives, tied thirteen, worsened five and lost two incumbents. Bounds improved zero times, tied fifteen and weakened nine times. This deliberately selected sample is sensitive to wall time and ordinary search tie-breaking. A controlled follow-up shows an identifiable failure mechanism.

| ns1208400 | Recorded method | Outcome | Elapsed |
|---|---|---|---:|
| Original | league-matching | Optimal at 2 | 47 ms |
| Only rows shuffled, twice | league-matching | Optimal at 2 both times | 41–42 ms |
| Only columns shuffled, twice | rpdhg-mip | Unknown both times | 2.05–2.06 s |
| Rows and columns shuffled, twice | rpdhg-mip | Unknown both times | 2.04–2.07 s |

The [league detector](../src/search/mip/league.rs#L18) calculates indices from consecutive home fixtures, opponents and byes. The underlying scheduling problem has no such requirement. This is a real structural algorithm with a fragile entry condition. The [prior exact check](66-milp-unseen-and-timetables.md#why-ns1208400-needs-two-interpretations) also matters. The schedule has a 10⁻¹⁰ residual on decimal input. With exact one-third coefficients it attains 2 exactly. With literal finite decimals the constraints are inconsistent. Report numerical and exact conclusions separately.

**A positive control matters.** The lot-calendar engine solved tr12-30 at 130596 in all three layouts in 0.240–0.257 seconds. This demonstrates the kind of specialist worth retaining. A less visible failure occurs on assign1-5-8. Its primal stayed at 212 while its bound fell from 210 to 190 in both permutations.

The [dispatcher](../src/search/mip.rs#L2258) selects at most one time-limited refinement, with additional early exits for specialized solvers. That simplifies budgeting. It makes detector precedence consequential and can hide opportunities when structures overlap. A growing list of detectors creates a maintenance cost even when each algorithm is sound.

**Design recommendation.** Build a shared sparse row–column incidence representation with domain, coefficient and objective labels. Infer candidate roles from invariant neighborhoods. Verify every proposed mapping against the original equations before exploiting it. Permit multiple equivalent mappings under symmetry. Keep inverse maps through presolve. Separate the responsibilities of recognizing structure, proposing a point, certifying a bound and deciding how much time to spend. Have one original-space validator and a common deadline for all paths. Log the selected route, failed preconditions, time, work and marginal improvement. Require ablations against the generic path, unseen siblings and equivalent reformulations before promoting a new specialist.

## 5. Where each engine stands

These are earlier repository measurements except for the new MILP and MPS tests. They carry different revisions, horizons and execution models. I would reject an overall average across them.

| Area | Best evidence | Judgment and next credible comparison |
|---|---|---|
| Fixed-route job shop | [Ten million-operation schedules](assessment/large.csv) independently replayed, mean makespan 3.55% shorter than published Hexaly 16 values on different hardware. In the [242-case one-second experiment](roadmap/shop.csv), both the prior build and the opt-in critical-path experiment beat one-worker CP-SAT 216 times and tied 26. Median elapsed 0.438–0.439 s versus 1.000 s. | **Strongest candidate.** Same 216 wins for both builds means that headline gives no evidence for the incremental change. The experiment's mean change was −0.087%, with its family interval crossing zero. Compare OptalCP, CP Optimizer, Hexaly and CP-SAT at matched horizons, including proof quality. |
| Flexible scheduling and general CP | [48 generated difference models](roadmap/domains.csv) agreed with enumeration and CP-SAT. A large flexible-shop scale test ran. | Narrow validation. Measure alternative machines, calendars, setups, optional tasks, satisfaction and proof on held-out models. The [2026 MiniZinc results](https://www.minizinc.org/challenge/2026/results/) place CP-SAT first in four categories and QiuQi-MIXSolver first in local search. |
| Heuristic routing | [100 Set X cases](roadmap/route.csv) scored 73/1/26 versus PyVRP. Mean distance difference −0.13% with paired interval −0.56% to +0.51%. Median elapsed 1.212 versus 1.017 s, EdgeSolver maximum 4.804 s at a nominal second. | Competitive. The win count conceals loss magnitude and time. Match elapsed, fleet semantics, capacities, rounding and vehicle penalties. Compare PyVRP, HGS and Hexaly on distance, then fleet-first and time windows separately. |
| Exact routing | [20 cases with 4–7 customers](roadmap/exact.csv) matched enumeration. [27 Augerat runs](roadmap/augerat.csv) used best-known cutoffs. | Good small-case checks. Require cold starts, retained feasible routes and independently verified pricing bounds on larger instances against an exact branch-price-and-cut solver. |
| Continuous LP | [31 relaxations](roadmap/lp.csv) were feasible, 29 optimal statuses agreed with HiGHS. Median 20.02 ms CLI versus 3.91 ms in process. | Insufficient scale and unmatched interfaces. Use sparse industrial models, degeneracy, badly scaled matrices, warm reoptimization and explicit rays. The [Mittelmann LP feasibility benchmark](https://plato.asu.edu/ftp/lpfeas.html) also illustrates a distinct target from full optimization. |
| NLP and energy systems | [Ten equality-constrained quadratics](roadmap/domains.csv) agreed with analytic solutions and SLSQP. | An optimum on a convex quadratic offers little evidence for a nonconvex grid model. Require CUTEst and PGLib-OPF, original residuals, complementarity, stationarity and restoration failures versus Ipopt and a second strong nonlinear solver. Separate local stationarity from global optimality. |
| Global MINLP | [Sixteen bilinear cases](roadmap/domains.csv) agreed with enumeration and SCIP. | Early validation. Use [MINLPLib](https://minlplib.org/index.html) and compare SCIP and BARON with identical domains, nonlinear semantics, proof gaps and limits. Validate interval bounds at discontinuities and singularities. |
| Black-box optimization | [CMA-ES implementation](../src/search/bbo.rs) with focused tests. | Unranked. Run [COCO/BBOB](https://coco-platform.org/) at matched evaluation budgets, including rotations, conditioning, noise and repeated seeds. |
| CPU, compiler and GPU | [24 Metal checks](roadmap/gpu.csv) matched analytical targets. Native CPU interior point was faster on both measured sizes. | No demonstrated general acceleration. Compare device-resident batches with the best CPU path and [HPR-LP](https://www.polyu.edu.hk/ama/ior/HPR-LP.html) on appropriate hardware. No CUDA ranking follows from a Metal run. |

**Why scheduling warrants investment.** Once machine order is chosen, each operation's earliest finish follows from its duration and two predecessors. Critical paths focus changes on operations capable of reducing makespan. Local graph updates can reuse most of a million-operation schedule. Alternative machines, sequence-dependent setups or calendar constraints change which moves are valid. The [332-instance, 600-second study](https://www.mdpi.com/2227-7390/14/12/2179) reports 191 certified optima for OptalCP. The [earlier local comparison](54-result-integrity-and-frontier.md) still trailed its published objectives on nine of fifteen smaller shops at a much shorter budget. Neither comparison establishes who wins on identical hardware. This is the most valuable direct contest to run.

## 6. Where to spend the next engineering effort

The following are proposed experiments and release gates. None is a measured future gain.

### First 30 days — preserve meaning and measure the whole search

1. **Block incorrect answers.** Fix the two MPS paths and turn each probe pair into an automated regression. Use generated tiny models with exact enumeration and metamorphic tests across MPS, LP, FlatZinc and native APIs. Test renaming, permutation, positive scaling, objective reversal, fixed-variable substitution and postsolve. A false optimal, infeasible or unbounded status blocks release. Preserve unresolved and numerical outcomes.
2. **Make status auditable.** Store the input digest, model fingerprint, tolerance policy, stopping reason, feasible vector, objective components, lower-bound origin and transformation log. Distinguish primal replay, solver-reported numerical optimality and independently checked certificates. Exercise the [existing proof path](roadmap/proof.json) on failures and incomplete searches. Test cancellations, memory limits, determinism and API consistency.
3. **Retire this sample as a holdout.** The moment these findings inform development, these models become regression tests. Freeze disjoint external families and private customer models before the next changes. Keep the complete public library as a visible comparison, and publish failures and rejected runs.

### Days 31–90 — improve the generic MILP path and test scheduling leadership

| Observation | Hypothesis to test | Experiment and success measure |
|---|---|---|
| CMS750_4 has L = 250 against 252, yet no point. wachplan has L = −9 against −8. | Feasibility search is limiting value even when the relaxation is useful. | Instrument time to first fractional solution, domain propagation and repair. Compare bounded dives, propagation-guided repair and restricted subproblems. Score time to first checked point and missed-feasibility rate. |
| swath1 reaches 381.70 against 379.07 but L stays at zero. mc11 has large bound shortfall. | Either relaxation quality or getting a valid bound out of the computation is limiting progress. | Trace raw LP, presolved LP, post-cut root, recovered dual and open-node bound separately. Compare to an independent LP on identical rows. Change cuts only after locating the loss. Score bound improvement per second and proof progress. |
| neos859080 remains unresolved after thousands of nodes. | Contradictions may be discovered repeatedly or too late. | Record propagation failures, conflicts, learned constraints, restarts and proof coverage. Test probing and conflict reuse against proof time on held-out infeasible families. |
| ns1208400 changes solver paths after a permutation. | Layout assumptions limit reuse. | Replace index arithmetic with verified structural maps. Require both equivalent encodings and genuine unseen variants. Measure recognition cost and wrong detections. |
| The strongest scheduling comparison uses one worker and one second. | Advantage may depend on horizon or problem shape. | Run all 332 standard shops plus isolated industrial families at 1, 10, 60 and 600 seconds. Publish first plan, final makespan, bounds, proof counts and memory at one and multiple workers. |

For hardware, first profile sparse matrix traffic, factor fill, basis updates, allocations, cache misses, bandwidth and synchronization. Branch-heavy irregular work and long device batches have different costs. A GPU wins the full solve only if host setup, transfers, device iterations, recovery and validation together beat the CPU at equal accuracy. Compare generic release, target-specific compilation, thin LTO and profile-guided builds one variable at a time. Train profiles on development families only. Retest numerical behavior after every compiler change.

### Days 91–180 — earn a public claim

- Publish full MIPLIB results with HiGHS, SCIP and, where licensed, Gurobi, CPLEX and Xpress. Separate cold starts, warm starts and supplied cutoffs. Use matched CPU sets, wall and memory limits, independent machines, randomized run order and multiple seeds. Include import and serialization in an end-to-end track and isolate solver calls in a second track.
- Record time series U(t) and L(t). With a known reference, integrate normalized primal excess and dual shortfall over time, predeclaring the cap and missing-value penalty. Publish raw coverage and uncapped errors too. When no reference exists, keep feasible quality and certified gaps separate. Compare solved counts, time-to-target curves, shifted geometric means, high-percentile latency and peak memory. Bootstrap whole problem families and keep repeated seeds together.
- Require an external rerun on another CPU architecture, zero known wrong statuses, and a prespecified meaningful advantage against the strongest relevant peers with uncertainty reported. A family with insufficient data stays unranked. Make public claims as specific as the evidence, including the objective, allowed time and supported model features.

**My allocation for the next quarter** would be 35% model integrity, proof and measurement, 35% reusable MILP and LP work, 20% scheduling leadership and 10% routing. Keep other engines under correctness maintenance. Reopen large standalone GPU and global optimization investments when profiles or external workloads justify them. I would expand the leadership claim one workload at a time, after a second team reproduces each result.
