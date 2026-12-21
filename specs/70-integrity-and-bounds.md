# LP integrity and closing MILP gaps on twelve models

**22 December 2026 · Apple M4 Max · [Reproduction](milp70/README.md) · [Raw results](milp70/final.csv) · [Earlier assessment](69-honest-assessment.md)**

## What the evidence establishes

At both two and ten seconds, EdgeSolver returned a checked solution on **12 of 12** models, up from five. Six match the reference and four have matching independently checked lower bounds. No competing solution was better in the last full comparison. Six ten-second bounds lose to HiGHS and seven to SCIP.

This is a development panel. We used these twelve models to guide the algorithms. All measurements below use the same input hashes as the earlier assessment. No model name, source hash, reference objective or external solver result enters the Rust solver. The results say little about how often the structural tests will fire on new models.

## 1. Check the submitted problem first

Four of five original [LP probes](review69/probes.csv) previously returned 7 when the true optimum was 2. The integer probe even came with a valid proof for the wrong set of rows. The [new reader](../src/lp_fmt.rs) preserves inline section bodies, reads expressions across lines, parses signed and reversed bounds and rejects unsupported or incomplete input. Proof mode additionally rejects lossy decimal conversions, repeated terms and nonzero expression constants. The supported subset is documented in the [CLI guide](../README.md). All five [repeated probes](check70/probes.csv) now return 2 in EdgeSolver, HiGHS and SCIP.

The solver includes the certificate's variable ordering in JSON. The [independent verifier](../scripts/check_vipr.py) uses HiGHS to read the source, compares the full multiset of constraint sides including variable bounds, compares integer domains and objective, evaluates the witness with fractions, reconciles the JSON and runs viprchk. It checks that the files did not change during verification. It works at the independent reader's shortest-decimal precision. This is an explicit checking step. A successful viprchk run alone says nothing about a row dropped before export.

The [proof exercise](check70/verify.py) generated and checked 32 models covering signs, section breaks, numeric layout, integer declarations and objective direction. A further [128 signed models](check70/enumerate_lp.py) matched independent exhaustive enumeration and passed source and VIPR checking. Four mutations of source data failed. The earlier proof for the omitted row failed the source constraint count check. The [corrected certificate](check70/integer.vipr.txt) agrees with the [result](check70/integer.json). The four large MILP optimality checks below use separate arguments and solvers. They have no exported VIPR certificate.

## 2. Matched comparisons

| Seconds | Solver | Points | Match reference | Optimal status | Finite lower bounds | Max elapsed (s) |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 2 | EdgeSolver baseline | 5 | 1 | 0 | 12 | 2.115 |
| 2 | EdgeSolver v15 | 12 | 6 | 4 | 12 | 2.323 |
| 2 | HiGHS | 7 | 1 | 1 | 10 | 2.581 |
| 2 | SCIP | 6 | 1 | 0 | 10 | 2.122 |
| 10 | EdgeSolver baseline | 5 | 1 | 0 | 12 | 10.127 |
| 10 | EdgeSolver v15 | 12 | 6 | 4 | 12 | 10.116 |
| 10 | HiGHS | 9 | 3 | 1 | 11 | 10.454 |
| 10 | SCIP | 8 | 2 | 2 | 12 | 10.11 |

Each comparison reads **EdgeSolver wins / ties / losses / EdgeSolver only / opponent only / neither**. Smaller primal values and larger dual values win. Ties and reference matches use relative and absolute tolerances of 10⁻⁶. A match is distinct from a proof.

| Seconds | Compared with | Primal | Dual |
| ---: | --- | --- | --- |
| 2 | EdgeSolver baseline | 4/1/0/7/0/0 | 6/5/1/0/0/0 |
| 2 | HiGHS | 6/1/0/5/0/0 | 5/1/4/2/0/0 |
| 2 | SCIP | 5/1/0/6/0/0 | 6/1/3/2/0/0 |
| 10 | EdgeSolver baseline | 4/1/0/7/0/0 | 6/4/2/0/0/0 |
| 10 | HiGHS | 6/3/0/3/0/0 | 4/1/6/1/0/0 |
| 10 | SCIP | 5/3/0/4/0/0 | 3/2/7/0/0/0 |

Ten-second values below show **incumbent / lower bound**, rounded for display. The [CSV](milp70/final.csv) retains the original precision and elapsed times.

| Model | EdgeSolver baseline | EdgeSolver v15 | HiGHS | SCIP |
| --- | ---: | ---: | ---: | ---: |
| cvs16r128-89 | -72 / -128 | -97 / -128 | -87 / -128 | -67 / -127.60578 |
| nu25-pr12 | 53905 / 53593 | 53905 / 53905 | 53905 / 53900 | 53905 / 53905 |
| milo-v12-6-r2-40-1 | — / 219970.36 | 328857.02 / 217782.7 | 333055.99 / 316270.22 | 1468763.6 / 245630.34 |
| rocI-4-11 | — / -11110705 | -5050303 / -11110705 | -4040303 / -11060502 | -5050303 / -11070219 |
| rmatr100-p10 | 476 / 389.61066 | 423 / 389.61066 | 423 / 380.09559 | 474 / 367.02678 |
| piperout-08 | — / 96611 | 125055 / 125055 | — / — | 125055 / 125055 |
| net12 | 296 / 35 | 214 / 214 | 214 / 131 | — / 86 |
| brazil3 | — / 2 | 219 / 2 | 640 / 24 | — / 4.5987654 |
| radiationm18-12-05 | 44554 / 17562 | 17566 / 17566 | — / 17565 | 27007 / 17564 |
| atlanta-ip | — / 44.989345 | 102.00968 / 44.986101 | 182.02123 / 81.66462 | — / 81.254953 |
| blp-ic98 | — / 3864.5796 | 4780.871 / 4386.1274 | 4804.0953 / 4441.4903 | 6215.1388 / 4394.494 |
| rocII-5-11 | — / -13.343649 | -5.6489539 / -11.901512 | — / -11.834698 | — / -11.865776 |

## 3. Why each bound can close

For a minimization model the incumbent supplies an upper bound. A relaxation supplies a lower bound only when every feasible original assignment projects to a relaxation assignment at equal or lower cost. These implementations check structural conditions before applying a bound. They may ignore constraints when relaxing a model, then must check the returned point against all original rows.

* **net12, 214.** Delete one link across a cut. If directional demand is D > 0, at least ceil(D/C) links must remain, for directed capacity C. Apply this to both directions and charge the cheapest required additional ports at each vertex. Enumerating all 131,072 designs leaves 64 satisfying the cut inequalities. The cheapest costs 214. The [network solver](../src/search/mip/construction/survivable.rs) searches for edge-disjoint primary and backup paths with that cost. The path search can miss a witness. Only a feasible witness attaining the lower bound closes the model.
* **radiationm18-12-05, 17,566.** A line of heights needs at least its initial height plus its positive jumps in total beam weight. The largest such lower bound is 54. For each weight, the stock must cover the initial count and all positive changes on every line. The [interval program](../src/search/mip/construction/segments.rs) enumerates stock by cardinality at weight 54 and uses dynamic programming over adjacent layer counts. The first feasible cardinality is 16. One more unit of weight costs 325, so the optimum is 325 × 54 + 16. The [independent calculation](milp70/bounds.py) screens smaller stocks and rejects the 839 remaining candidates by tracking active and retired intervals.
* **piperout-08, 125,055.** A one-hot choice and its weighted code equation restrict the code to the remaining indicator values. [Integer propagation](../src/search/mip/construction/channel.rs) runs a queue of affected constraints. Domains split into exhaustive disjoint subintervals. The reader requires bounded integral coefficients and domains, including proof of integrality for any continuous copies. An interrupted tree can only supply a candidate. [CP-SAT](milp70/pipe.py) independently found no solution at 125,054 or lower in the original rows.
* **nu25-pr12, 53,905.** Positive unit flows contain a simple source-to-sink path. Deleting cycles decreases load and cost. The [network projection](../src/search/mip/construction/blocks.rs) divides links at articulation vertices and projects every possible simple path onto each block. Independent choices per block, splitting loads continuously and dropping other design restrictions all relax feasibility. Shared purchases remain integer. Branch on fractional purchases and independently reprice each bounded box using outward rounding. Rounding a block lower bound upward is valid because every projected original path has integral cost. Even a fractional leaf estimate remains only a bound. The sum over 15 blocks matches an original feasible plan. SCIP also solved the original model at 53,905 and separately found the original constraints infeasible under a cutoff of 53,904. A separate 90-second CP-SAT cutoff run was inconclusive.

## 4. Development measurements and tradeoffs

The [targeted measurements](milp70/steps.csv) use the same solver adapters as the four full campaigns. Stages include interacting changes. They establish observations on these models, without independently isolating every line of code.

| Build | Change | Observation |
|---|---|---|
| v1 | Resource placement with incremental load scores and prefix-chain projection with cached nearest sites | Objectives −97 and 423, previously −72 and 476 |
| v2 | Eliminate degree-one activity columns and restore violated choice rows | blp bound 4,331.17. The ten-second call missed a plan |
| v3–4 | Solve elastic equilibrium with discrete areas, repair overloads and correct incumbent handling. Add rounded covering inequalities | v3 returned no point. An infeasible trial's cost could block the first real point. v4 recovered 339,718.18 on the truss and 4,848.29 on blp with bound 4,386.13 |
| v5–6 | Outage cut enumeration and shared stock dynamic programming | Closed net12 and radiation. [First full comparison](milp70/results.csv) |
| v7–8 | Maximize the box dual one coordinate at a time at reduced-cost breakpoints. Reprice conservatively without using old prices for fixing. Narrow the longer root allocation after mixed outcomes. Improve cover exchanges and truss repairs | Targeted ten-second truss objective 328,857.02 and blp objective 4,727.94. Results varied with available time |
| v9–10 | Recover timetable starts and sample continuous controls linked to binary decisions | brazil3 reached 219. Both ROC models obtained plans. [Second full comparison](milp70/v10.csv) |
| v11 | Skip structural zero prefixes in the repeated Cholesky factorization of the stiffness matrix | Reached 328,857.02 at two seconds. Ten-second bound 221,609.11 in isolation, sensitive to load |
| v12 | Recover unit-flow graphs, price conflicting routes and shrink discrete capacity choices | atlanta-ip reached 102.00968 |
| v13 | Branch on integer codes and propagate only affected rows | piperout-08 closed in 3,483 nodes. [Third full comparison](milp70/v13.csv) |
| v14 | Decompose capacitated flow and verify integer leaves with exact integer activity sums | nu25-pr12 closed at both budgets |
| v15 | Reduce repeated propagation at short deadlines and stop unchanged rounds | brazil3 recovered bound 2 in the targeted run at the cost of a weaker early solution. The short ROC II bound remained weak. [Last full comparison](milp70/final.csv) |
| v16 | Share numeric guards and reject overlapping placement groups | Post-refactor rerun on the four affected models |
| v17 | Iterate over network incidence masks directly for Rust 1.100.1 Clippy | Repeated net12 at both limits. The objective and bound remained 214 |

For the truss, member stiffness and area determine a positive definite reduced displacement system when sufficiently constrained. Recovering forces and checking stress and buckling leads to discrete area updates. The heuristic can cycle, so it perturbs a feasible design and repeats under a time cap. This physics calculation supplies candidates only. Likewise, routing, placement, control and timetable heuristics have no permission to infer infeasibility from failure. A reconstructed point is offered only after an original-space check.

## 5. Limits and remaining work

Across four complete comparisons and 67 targeted calls, all **292 returned assignments from 451 calls** passed two checks. HiGHS read the original matrix for independent NumPy evaluation, then SCIP checked the saved point in the original model. Maximum allowed absolute constraint, domain or integrality violation was 10⁻⁶. Objective tolerances were 10⁻⁶ absolute and 10⁻⁸ relative. Every finite bound was checked for consistency against the best known reference and saved feasible points. These comparisons can detect contradictions. They do not prove the eight open lower bounds.

The baseline, candidate and two opponents ran with seed zero on the same host under three rotating worker processes. The [adapters](audit67/run.py) set four threads for HiGHS 1.16.1 and a four-thread maximum for SCIP 10.0.2. EdgeSolver used the native release CLI defaults. Process startup, input and output are included for EdgeSolver, while peer timers cover optimization. The tables use nominal limits. The post-refactor two-second spot checks took up to 3.79 seconds end to end. Single-seed timings can vary, especially under contention. [Binary hashes](milp70/binaries.txt) identify all measured versions. The last full comparison used v15. The v16 guard refactor retained the objective and bound on each of the four affected models at both budgets.

**Regressions against the paired baseline.** At two seconds the rocII-5-11 bound fell from −13.59395 to −15.98867. At ten seconds the truss bound fell from 219,970.36 to 217,782.70, and atlanta-ip moved from 44.98935 to 44.98610. All three gained feasible points. These remain measured losses even though the isolated truss run went the other way.

**Next priorities by mathematical bottleneck**

1. Close the root relaxation on atlanta-ip. The [independent LP measurement](review69/relax.csv) is 81.2432. A ten-second lower bound of 44.9861 leaves considerable room before integer cuts matter. Instrument simplex restarts, dual infeasibilities and the cost of reoptimization after bound changes.
2. Improve the formulation for the truss, brazil3, blp-ic98 and both ROC models. The ten-second bounds are already at least as strong as their original LP relaxations. Separate disjunctions over neighboring truss members, timetable resource conflicts and shared threshold choices. Measure valid bound gain per unit of root solve time on new models before widening dispatch.
3. cvs16r128-89 and rmatr100-p10 already match their reference objectives. They still need lower bounds. The former loses to SCIP, while the latter beats both opponents on the bound. Neither reference match licenses an optimal status.
4. Repeat on a new frozen panel, additional seeds and serial workers. Track original-row feasibility, time to first point, bound and incumbent trajectories, proof availability and elapsed time. Keep the twelve models here as regression cases.
