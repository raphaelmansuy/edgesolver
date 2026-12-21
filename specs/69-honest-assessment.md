# How far is EdgeSolver from world leadership?

**21 December 2026 · Apple M4 Max · local release from [iteration 68](68-measured-plan.md) · [reproduction guide](review69/README.md)**

**Investment decision.** Fund a supervised pilot for short-deadline fixed-route job shops. Keep general MILP in comparative trials with an independent fallback. Block unattended acceptance of arbitrary LP text. A reproducible case returns an infeasible answer marked optimal, with a certificate that passes an external checker for the changed model. That takes priority over every speed improvement.

**Scientific judgment.** EdgeSolver has a plausible route to leadership in a specific scheduling workload. General MILP trails both open-source peers on the new sample. There is insufficient evidence to rank most other engines internationally. A single overall score would hide the most important finding. A user can obtain an excellent schedule from one part of the product and a wrong definitive answer from another.

## 1. The first requirement is solving the submitted problem

For minimization, a verified feasible point gives U and a valid lower bound gives L. Equality certifies optimality only for the same objective, domain and constraints. If the reader deletes a constraint, the search can establish L = U for a different feasible region. Rechecking the answer through the same reader will repeat the error.

I reran the four [earlier MPS probes](measure68/probes.csv). The fixes still hold. I then isolated three separate LP text patterns using one variable. The intended maximum is 2 in every case. X = 2 is allowed and X > 2 violates a row or variable bound. HiGHS and SCIP read all five as intended.

| [Input](review69/probes) | EdgeSolver result | What changed |
|---|---:|---|
| [Control](review69/probes/control.lp) | Optimal 2 | Ordinary line breaks |
| [First row](review69/probes/row.lp) | Optimal 7 | The cap follows Subject To on the same line |
| [First bound](review69/probes/bound.lp) | Optimal 7 | The cap follows Bounds on the same line |
| [Separated sign](review69/probes/sign.lp) | Optimal 7 | A space separates the minus sign from the lower endpoint. Both endpoints disappear |
| [Integer variant](review69/probes/integer.lp) | Optimal 7 | Same inline row failure with integrality and a redundant looser row |

The [reader](../src/lp_fmt.rs#L94) changes sections and skips the rest of each header. The [bound parser](../src/lp_fmt.rs#L281) silently skips unexpected token patterns. Dialects can differ. Rejecting unsupported syntax explicitly is safe. Ignoring the text and returning a definitive answer is a correctness failure. These are adversarial probes, so four failures in five files do not estimate prevalence.

**I tested the proof path as well.** On the integer file, the CLI reports one constraint, objective and dual 7, violation zero and gap zero. The [exported proof](review69/integer.vipr.txt) contains the lower bound 0 and two upper bounds of 7. The 2 is absent. Local viprchk accepted the range [7, 7]. The checker did its job. The [documented guarantee](../README.md#L181) covers the parsed model. A certificate can be internally correct while the original decision is wrong.

**Release criterion.** Require a result of 2 or an explicit unsupported-input error on each probe. Generate semantically equivalent files varying whitespace, signs, section boundaries, offsets, objective direction, names, ranges and integer markers. Compare independently parsed canonical models including variable mappings, row coefficients and domains. Bind the submitted file and normalized model to each certificate, check their equivalence and replay the answer against the original. Hashes alone establish identity of bytes, never equality of meaning. Run this before any proof or speed claim. [SCIP 10's exact mode](https://scipopt.org/doc-10.0.0/html/RN10.php) is a useful reference for rational solving and certification downstream of parsing.

## 2. How well does general MILP transfer?

The previous [35-model development campaign](unseen/) returned a solution on all 70 runs over two seeds, with zero losses on shared primal and dual comparisons in that campaign. Those models guided iteration. The subsequent [iteration 68 audit](measure68/results.csv) found solutions on 7/12 feasible models versus 8/12 for each peer at two seconds. I replayed its 46 stored points and reran the exact [neos859080 argument](measure68/proof.py). The gains are real. The samples, revisions and levels of prior exposure differ. Subtracting their win rates would give a misleading regression estimate.

### New test on the current binary

I selected [12 further models](review69/panel.csv) before solving from the [240-model MIPLIB 2017 benchmark](https://miplib.zib.de/set_benchmark.html). The [selection script](review69/select_models.py) hash-ranks eligible names within four nonzero-count bands up to 350,000, taking three each. It excludes earlier name prefixes and infeasible references. Prefixes give imperfect separation. For example, rocI and rocII are related. All twelve have the library label easy. This sample excludes the largest models and cannot estimate full-suite performance or infeasibility detection.

| Horizon and solver | Feasible / 12 | Within 1% of reference | Reported optimal | Finite bound | Bound within 1% | Capped primal / dual distance |
|---|---:|---:|---:|---:|---:|---:|
| 2 s EdgeSolver | 5 | 1 | 0 | 12 | 2 | 0.747 / 0.579 |
| 2 s HiGHS | 7 | 1 | 1 | 10 | 2 | 0.639 / 0.460 |
| 2 s SCIP | 6 | 1 | 0 | 10 | 2 | 0.761 / 0.521 |
| 10 s EdgeSolver | 5 | 1 | 0 | 12 | 2 | 0.747 / 0.438 |
| 10 s HiGHS | 9 | 3 | 1 | 11 | 3 | 0.460 / 0.298 |
| 10 s SCIP | 8 | 2 | 2 | 12 | 3 | 0.543 / 0.321 |

Distance is the mean of min(1, |value − reference| / max(1, |reference|)), with one for absence. Lower is better. It penalizes missing values but truncates very poor ones. It is an endpoint diagnostic and sensitive to objective offsets. Raw [objectives and bounds](review69/results.csv) remain primary. Optimal is a solver status under each solver's tolerances. HiGHS reports optimal on nu25-pr12 at 53,905 with a lower bound of 53,900. Matching an objective and proving exact equality are different achievements.

| Ten-second comparison | Edge better | Tie | Peer better | Edge only | Peer only | Neither |
|---|---:|---:|---:|---:|---:|---:|
| Primal vs HiGHS | 0 | 1 | 3 | 1 | 5 | 2 |
| Primal vs SCIP | 1 | 1 | 2 | 1 | 4 | 3 |
| Dual vs HiGHS | 1 | 1 | 9 | 1 | 0 | 0 |
| Dual vs SCIP | 1 | 0 | 11 | 0 | 0 | 0 |

The positive result is bound availability. EdgeSolver reported a finite lower bound every time. The negative result is the quality of those bounds and the lack of usable plans. EdgeSolver found feasible points on the same five models at both horizons. Four objectives were unchanged. The fifth improved from 44,556 to 44,554 against a reference of 17,566. These were separate runs, so the data cannot reveal the search trajectory between deadlines.

**Protocol and confidence.** Seed zero, HiGHS 1.16.1 and SCIP 10.0.2, nominal two and ten seconds, three concurrent processes with rotating solver order. The peer thread limits were four. EdgeSolver's [parallel tree](../src/search/mip.rs#L4477) caps workers at four. Actual core use, concurrent pressure and stopping rules differ. EdgeSolver elapsed includes CLI startup, parsing and output. Peer elapsed measures the solve in process. No reference or warm start was supplied. A [serial two-second repeat](review69/serial.csv) reproduced the feasibility counts and pairwise counts. This reduces one concern about contention. It leaves single-seed, machine, interface and ten-second sensitivity open.

Across 108 calls, all 58 returned solutions passed an original-matrix NumPy check with the HiGHS reader and [replay](review69/replay.py) with SCIP, including objective reconstruction. The absolute row, domain and integrality screen was 10⁻⁶. Objective tolerances were 10⁻⁶ absolute and 10⁻⁸ relative. Finite bounds did not contradict the references or accepted points at comparison tolerance. This is weaker than checking a dual or tree certificate. The experiments are locally reproducible and have no independent third-party replication.

## 3. Four different MILP problems need different investments

For each original minimization model I relaxed only integrality and solved the continuous LP in a separate one-thread HiGHS run. All twelve [relaxations](review69/relax.csv) received numerical optimal status with recomputed primal violations below 10⁻⁶. Let R be this LP objective and z the reference. Then z − L = (z − R) + (R − L). The first term measures the weakness of the original formulation. A positive second term measures how far the reported bound falls short of even that continuous comparison. A negative second term indicates progress beyond it. This is a useful diagnostic, with numerical LP values in place of formal optima.

| Model | Reference | Plain LP R | Edge L at 10 s | Edge feasible objective | Main signal |
|---|---:|---:|---:|---:|---|
| cvs16r128-89 | −97 | −128 | −128 | −72 | Plain LP plateau |
| nu25-pr12 | 53,905 | 52,757.5 | 53,590 | 53,905 | Right answer, proof remains |
| milo-v12-6-r2-40-1 | 326,481.14 | 205,532.32 | 218,812.74 | — | No plan despite some strengthening |
| rocI-4-11 | −6,020,203 | −11,111,086.67 | −11,110,705 | — | Very weak relaxation and little strengthening |
| rmatr100-p10 | 423 | 360.59 | 388.86 | 476 | Best bound among all three, worse plan than both |
| piperout-08 | 125,055 | 99,128.92 | 95,783 | — | Below original LP. SCIP closed the instance |
| net12 | 214 | 17.25 | 37 | 337 | Strengthening insufficient. HiGHS found 214 |
| brazil3 | 24 | 2 | 2 | — | HiGHS reached a bound of 24 but its plan cost 640 |
| radiationm18-12-05 | 17,566 | 17,554.5 | 17,562 | 44,554 | Excellent bound, poor plan |
| atlanta-ip | 90.0099 | 81.2432 | 54.8927 | — | Below original LP |
| blp-ic98 | 4,491.45 | 4,331.17 | 3,117.25 | — | Below original LP |
| rocII-5-11 | −6.6755 | −11.9497 | −13.4652 | — | Below original LP, all three lack plans |

1. **Recover a reliable root bound.** On the four below-LP cases, HiGHS solved the separate LP in approximately 0.108, 3.838, 0.079 and 0.125 seconds respectively in table order. A tree can legitimately report a weak bound. These observations cannot tell whether root convergence, dual recovery, presolve reversal, time allocation or unresolved nodes caused it. Trace the original, presolved, post-cut and global bounds separately. Compare dual simplex, interior point and first-order methods on the same matrices. Test an independently validated fallback before adding separators. Never use a feasible LP primal objective as a pruning bound without a valid dual argument.
2. **Improve the formulation where the LP itself is weak.** On brazil3, perfectly solving the same relaxation still leaves 22 of the 24 units to prove. Profile propagation and probing, then test cuts appropriate to the detected row structure. Charge each cut for separation, numerical risk, fill and future reoptimization. Measure validated lower-bound gain per second and subsequent tree cost.
3. **Find a plan and improve it.** On radiationm18-12-05, eliminating the last four units of dual shortfall would leave a 26,988-unit primal shortfall. Record when the first fractional point is available, how many integer fixings survive propagation and which original rows defeat repair. Test limited dives, conflict-guided repair and a restricted integer subproblem, followed by local improvement. Score time to first accepted point including failures. Preserve a valid incumbent across restarts.
4. **Close proofs when the plan is already good.** For nu25-pr12, faster primal search has no visible upside on this run. Inspect the minimum bound of unresolved subtrees and strong-branching cost. Test basis reuse, pseudocost reliability and cut retention. Record seconds to prove and certificate coverage. Require independent replay of every new inference rule on small exact models.

**What transfers from the recent successes?** The new integer elimination on neos859080 produces a short, independently checkable argument from divisibility and limited domains. The other major win, ns1208400, survived 15 layouts with objective 2. Its literal decimal equations are inconsistent in exact arithmetic. The numerical witness has residual 10⁻¹⁰ and the intended exact-thirds model has a separate proof. [The derivations](68-measured-plan.md) show why structural solvers merit investment. Fifteen reorderings are one model family. Test changes in coefficients, dimensions, coupling and symmetry, with a verified fallback whenever the specialized assumptions fail.

## 4. The leadership candidate is fixed-route job-shop scheduling

In this problem, an order on each machine plus job precedences determines a directed graph. An acyclic ordering gives a feasible schedule by longest paths. This allows a search over discrete orderings and a compact independent verifier. A general scheduling engine also has to support much richer constraints. The advantage of specialization should be strongest on the narrow contract where this graph captures the whole model.

I generated four shapes from 10×10 through 30×15, using the same base job-machine times across three variants per shape. Random routes were uniform permutations. Similar routes swapped one pair per job from a common order. Bottleneck cases reused the random routes and multiplied machine one's times by six. Seed zero, one worker, one nominal second, serial alternating order. OR-Tools CP-SAT 9.15.6755 used intervals and no-overlap. I [reconstructed](../scripts/shop-check.py) all 24 schedules from [machine orders](review69/orders.json) and compared earliest makespans. This removes avoidable idle time for either solver. Two CP-SAT schedules shortened by one and two units.

| [New jobs](review69/shop.csv) | Edge wins / ties / losses | Mean per-instance reduction vs CP-SAT |
|---|---:|---:|
| Random | 3 / 1 / 0 | 7.34% |
| Similar routes | 4 / 0 / 0 | 11.70% |
| Dominant bottleneck | 0 / 4 / 0 | 0% |
| All | 7 / 5 / 0 | 6.35% |

Both engines reported optimality on the same five ties. All reported lower bounds were consistent with both reconstructed schedules. Median elapsed was 0.381 s for the EdgeSolver CLI and 1.001 s for CP-SAT setup plus solve. The sample has four underlying generated job sets. The mean depends on the chosen mix. The bottleneck ties are informative. A dominant machine can leave little room for search quality to matter.

The earlier [242-case campaign](roadmap/shop.csv) scored 216/26/0 against one-worker CP-SAT. The [million-operation comparison](assessment/large.csv) is encouraging but used published targets on different hardware. The new evidence supports a short-horizon advantage against this CP-SAT model. It does not establish general CP leadership or long-horizon proof speed. The [2026 MiniZinc results](https://www.minizinc.org/challenge/2026/results/) cover multiple categories of constraint programming. A [332-instance job-shop study](https://www.mdpi.com/2227-7390/14/12/2179) reports 191 optima for OptalCP and 144 for OR-Tools, with Hexaly strong at industrial scale. Those results motivate the next opponents and give no direct ranking for EdgeSolver.

**First public claim to attempt.** Best verified schedule quality by one second on a declared fixed-route workload and resource budget. Include a second, independently modeled CP-SAT entry, OptalCP, IBM CP Optimizer and Hexaly. Compare one and multiple workers separately, then rerun at 10, 60 and 600 seconds. Include time to first plan, gap to best known, proof count, peak memory and failures. Test calendars, optional machines and sequence-dependent setups as separate workloads before extending the claim.

## 5. The rest of the platform

The following evidence comes from earlier campaigns. I did not rerun these full suites in this assessment.

| Area | Evidence and judgment | What would change the judgment |
|---|---|---|
| Heuristic routing | [100 Set X cases](roadmap/route.csv) gave 73 wins, 1 tie and 26 losses against PyVRP. Mean distance difference −0.13%, paired interval −0.56% to +0.51%. Median elapsed 1.212 versus 1.017 seconds. Competitive, unresolved overall. | Enforce actual deadlines, match vehicle penalties, rounding and fleet policy. Compare distance and feasibility across withheld families against PyVRP, HGS and Hexaly. |
| Exact routing | [Small checks](roadmap/exact.csv) passed. [X-n115-k10](measure68/routing.csv) ended with bounds 9,488 and 9,744 against a baseline run of 10,857. Timed variation leaves attribution open. | Repeat cold starts without best-known cutoffs. Independently validate pricing, branching and route feasibility. |
| Continuous LP | [31 prior relaxations](roadmap/lp.csv) had 29 optimal-status agreements with HiGHS. The new relaxation experiment diagnoses the MILP search only. | Match interfaces and tolerances. Include industrial sparse matrices, degeneracy, scaling, infeasibility rays and repeated basis changes. |
| General CP, NLP and global MINLP | [48 difference models, 10 quadratic tests and 16 bilinear cases](roadmap/domains.csv) validate limited constructions. No broad rank. | Enter external CP tests. Use CUTEst and PGLib-OPF for local nonlinear optimization and MINLPLib for global bounds. Separate feasible, stationary and globally certified results. |
| Black-box search | [CMA-ES code](../src/search/bbo.rs) proves implementation coverage. No broad competitive result. | Compare by function evaluations to target on held-out rotations, noise levels and dimensions. Report repeated failures and restarts. |
| CPU and GPU | [Warm Metal measurements](measure68/crossover.csv) show a real but conditional advantage. At size 16,384 with uniform prices, 28.34 ms versus 33.62 ms CPU rPDHG. Varying prices, 137.82 ms versus 71.46 ms CPU interior point. | Include setup, transfers, recovery and verification. Measure cold, repeated and batched solves on each architecture. Require the same residual threshold and fastest accepted CPU comparator. |

**Hardware strategy.** An uncached stream of f32 coefficients and 32-bit indices needs eight bytes per nonzero for a multiply and add, at most 0.25 arithmetic operations per byte before vector traffic. Reuse, sparsity pattern, memory level and synchronization determine actual performance. For irregular, incremental tree work, profile cache misses, allocator traffic and factor updates on CPU. For repeated sparse products, measure resident GPU batches with precision recovery. Compare compiler profiles, vectorization and data layouts only at equal verification quality. The two price patterns reverse the hardware choice at identical size. A dimension threshold alone is inadequate. No CUDA, energy or general GPU leadership follows from these Metal data.

## 6. A falsifiable ambition and investment sequence

An arbitrary black-box objective can agree with every evaluation so far and still put its unique minimum at either of two unobserved points. An algorithm given only that transcript cannot guarantee both answers. This limits the universal ambition for unrestricted problems under finite budgets. It provides no excuse for weak performance on a declared problem class. Even on a single MILP, first feasible, best plan by deadline and fastest proof reward different work.

**Proposed objective** — Lead independently reproduced comparisons on published workload classes and make every supported definitive result accountable to the submitted model.

| Priority | Experiment | Proposed gate before expanding the claim |
|---|---|---|
| Immediate | Fix the LP reader and enforce source-to-proof equivalence. Add the supplied probes and generated equivalent representations to CI. | Zero silent changes on the suite. Fail explicitly on unsupported forms. No known wrong definitive answer. |
| Next MILP cycle | Trace root progress and first-feasible search separately. Compare each change to a frozen release, with ablations. | On a new family-held panel, cut missing plans by at least 25% relative and reduce mean capped dual distance by at least 10% relative at ten seconds. Reject new correctness failures. These are proposed targets. |
| Parallel scheduling trial | Pre-register endpoints, resource limits and practical effect. Use an independent evaluator and withheld industrial families. | Show at least a 1% mean makespan advantage over each named peer at the declared horizon, with family-level uncertainty excluding zero after multiple comparisons. Retain feasibility and respect the wall budget. |
| Broader claims | Publish full failure ledgers and verified witnesses, rerun on a second machine and include commercial peers where available. | Report class, hardware, horizon, comparison set and metric with every leadership statement. Mark untested cells unranked. |

Allocate the next cycle roughly 35% to model integrity and verification, 35% to general LP/MILP, 20% to the external scheduling trial and 10% to routing reliability. This allocation reflects my judgment about risk and expected value. Keep other engines under correctness maintenance until a customer workload or external benchmark justifies more work. Retire these 12 models and generated shops from blind evaluation now that they have informed the plan.

**Bottom line.** A customer asking for a good fixed-route schedule in a second has a reason to test EdgeSolver today. A customer importing arbitrary LP text has a reason to wait. The most valuable engineering milestone is a solver whose source interpretation, returned decisions and certificates agree, followed by a reproducible win on one demanding workload.
