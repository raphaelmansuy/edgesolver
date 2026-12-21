# EdgeSolver research plan and first measured implementation

**21 December 2026** · [Starting assessment](67-edgesolver-assessment.md) · [Reproduction guide](measure68/README.md) · [Solver results](measure68/results.csv) · [Hardware measurements](measure68/crossover.csv)

**Decision.** Keep the new parsing, presolve, scheduling and Metal checks. Limit the routing experiment to the pricing regime where it helped. The next general MILP investment should be finding the first feasible solution. The strongest candidate for a public leadership comparison remains fixed-route job-shop scheduling.

## 1. What constitutes progress

For minimization, a feasible assignment gives an upper bound U. A relaxation or valid inference gives a lower bound L. A third independent requirement is that the model optimized is the one submitted. A parser can reverse the objective while both bounds coincide and every constraint passes. A numerical algorithm can satisfy a scaled residual test while violating a small number of rows by too much. A fast heuristic can improve U with no change in L. Measure these events separately.

Use a sequence of gates for each domain.

1. **Semantics and decisions.** Reject unsupported syntax. Verify original domains, rows and objective after reconstruction. Treat every counterexample to a definitive status as a release blocker. Preserve unresolved outcomes.
2. **Quality over time.** Measure time to first valid point and time to each prescribed accuracy. With reference z and scale s = max(1, |z|), integrate min(1, max(0, (U−z)/s)) over the horizon and divide by elapsed budget. Use the analogous (z−L)/s for lower bounds. A missing endpoint costs one for its entire absence. Flag contradictions before clipping. Publish raw residuals, failures and uncapped final gaps too.
3. **Cost and robustness.** Compare peak memory, CPU time, energy per accepted answer, cold latency and repeated throughput on identical resources. A permutation is a robustness test. Count it once with its source family for generalization statistics.
4. **Independent leadership.** Pre-register workloads and primary metrics, with blind families held by an external evaluator. Require a second machine, an independent rerun, a practical effect threshold declared before the run and family-level uncertainty intervals. Make separate claims for best primal, proof and throughput.

These are proposed criteria. The experiments below measure endpoints on development models. They do not establish external leadership.

## 2. Executed work

### Input semantics

The [MPS reader](../src/mps.rs) now consumes inline and separate objective senses using one validator. It distinguishes bound-set identifiers from column names by record arity and type. Malformed senses and active bounds with unknown columns or nonfinite values fail closed. The [four analytical cases](measure68/probes.csv) improved from two correct outcomes to four. Both maximization encodings return 7 and both binary-bound encodings return −1. SCIP agreed on four. HiGHS returned −7 on the colliding bound name. The [MPS reference](https://docs.gurobi.com/projects/optimizer/en/current/reference/fileformats/modelformats.html) and elementary bounds give the independent standard.

### Infeasibility through integer arithmetic

The [new presolve pass](../src/search/lattice/homogeneous.rs) targets small homogeneous equality systems. It runs before ordinary fixed-variable substitution. For each reduced row write aD + Σ bᵢxᵢ = 0, where D collects equal-magnitude coefficients with their signs. With g = gcd(|bᵢ|), g/gcd(a,g) divides D. If the range of D excludes every nonzero multiple, D vanishes. If the remaining terms are empty, aD = 0 directly. Nonnegative variables can then be fixed at zero whenever every opposite-sign cancellation partner is incompatible, including via binary activation constraints.

This is a necessary-condition argument. Every deduction uses integer coefficients, exact zero equalities and bounded integer domains. Checked arithmetic abandons elimination on overflow. The pass caps matrix size and dense work. A skipped reduction leaves the existing solver available. The gate logic uses four 64-bit words per conflict set. A dense 96 by 256 i64 block occupies 192 KiB of numerical payload. That explicit size cap limits cache and arithmetic costs. No GPU dispatch is needed for this small, branch-dependent calculation.

**Independent proof on neos859080.** The [fraction checker](measure68/proof.py) parses the original file directly. It pairs 80 columns into 40 differences dⱼ in [−10,10]. Exact elimination gives rank 39 and d₀ = (463606/462873) d₃₉. Coprimality forces d₃₉ to be a multiple of 462873. Its bounds force zero and then all differences are zero. Equal nonnegative pair members cannot both be positive because their activation bits sum to at most one. Every pair vanishes, contradicting a required positive total.

In the final panel run the baseline returned Unknown in 1.77 s. EdgeSolver returned Infeasible with zero branch nodes in 8.95 ms, HiGHS in 86.06 ms and SCIP in 422.94 ms. All eleven original and permuted runs in the separate layout test closed at presolve. The exact argument applies to the original matrix and the permutation checker verifies equivalence. These timings include different interface costs and should not be extrapolated.

On [240 generated models](measure68/exact.csv) both builds matched all 205 finite optima and 35 infeasibility decisions by exhaustive enumeration. Total reported nodes fell from 1,629 to 1,603. No general node-speed claim follows. [SCIP 10's exact mode](https://scipopt.org/doc-10.0.0/html/RN10.php) sets a wider standard through rational presolve, safe bounds and branch-and-bound certification. The current independent derivation covers this instance. A general proof log for the new reductions is still needed.

### Recovering a schedule from equations

An exact slot equation represents a team on a date. A bye belongs to one slot, a game to two. Consecutive-bye exclusions form paths, prefix constraints suggest the time direction, and venue windows identify compatible game orientations. The [new recovery pass](../src/search/mip/league/layout.rs) proposes a bijection, checks it, permutes the model and invokes the same [structural and bound checks](../src/search/mip/league.rs) as the fast path. It maps the solution back before the original-space incumbent check. A failed mapping cannot justify pruning.

The baseline solved one of the three directly compared ns1208400 layouts. The revision solved three of three. Neither HiGHS nor SCIP supplied a point on those three runs within two seconds. The extended EdgeSolver test reached objective 2 in **15/15 layouts** at a median 60.4 ms. These include eight new permutation seeds. Each solution replayed with a 10⁻¹⁰ residual under the original decimals and zero residual with exact thirds. The [separate schedule argument](unseen/verify.py) establishes the lower bound and explains why literal decimal equality is inconsistent. This is a numerical optimum under the solver tolerance.

The recognizer still expects two divisions and specific types of windows. It is a model-family improvement. The reusable design principle is to infer roles from graph structure and validate them separately, as in [SCIP's discussion of formulation symmetry](https://www.scipopt.org/doc/html/SYMMETRY.php).

### General MILP transfer

| Final run at two seconds, seed zero | Baseline | EdgeSolver | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Checked plans on 12 feasible cases | 7 | 7 | 8 | 8 |
| Correctly classified on 2 infeasible cases | 0 | 1 | 1 | 1 |

EdgeSolver won, tied and lost 2/1/4 shared primal comparisons against HiGHS and 3/1/3 against SCIP. Each peer alone had one extra point. The dual comparisons were 1/5/6 and 2/5/4 with one SCIP bound unavailable. Relative to baseline the final run scored 1/6/0 on common objectives and 1/11/0 on bounds. The small timed changes on bppc4-08 and irp cannot be attributed to the new deductions. The five missing plans persist. All 46 returned assignments across the 100 final calls passed replay. [Earlier measurements](measure68/intermediate/results.csv) are separate. Local tests overlapped some runs.

## 3. Hardware and numerical accuracy

A sparse dot product streams values and indices to perform a multiply and add. For f32 values and u32 indices the matrix payload alone costs eight bytes per nonzero for two arithmetic operations. With little reuse this gives at most 0.25 FLOP per byte before accounting for vector accesses, pointer loads and writes. Cache reuse changes the traffic at each memory level. The [Roofline approach](https://crd.lbl.gov/assets/Uploads/InstructionRooflineModel-PMBS19-.pdf) suggests measuring sustained bandwidth, synchronization and instruction costs before optimizing arithmetic. Unified memory still has finite bandwidth, synchronization and allocation costs.

The relevant threshold is Tsetup / batch size + Tscale + Tdevice + Trecovery + Tcheck versus the fastest accepted CPU result. A hardware claim must include the recovery term. The [HPR-LP results](https://www.polyu.edu.hk/ama/ior/HPR-LP.html) motivate a comparison with matched presolve and tolerance. [HiGHS parallel documentation](https://ergo-code.github.io/HiGHS/dev/parallel/) also makes it important to report the actual algorithm and worker usage.

I built an [in-process comparison](../accelerators/metal/examples/lp_crossover.rs) with A having row sum 4. Set c = −Aᵀp for strictly positive p and constrain 0 ≤ Ax ≤ 4, 0 ≤ x ≤ 2. Summing the inequalities with p proves the optimum −4Σp, attained by x = 1. Changing only the price pattern tests a less uniform dual without changing matrix shape. The checker recomputes primal and dual objectives and maximum violation directly. The absolute row threshold is 10⁻⁶ and each objective must be within 10⁻⁶ relative to the analytic optimum.

The old [Metal implementation](../accelerators/metal/src/rpdhg.rs) could propagate an internal f32 stopping status beyond an unsuccessful CPU polish. It now checks the final point and finite conservative bound at the requested tolerance. CPU refinement uses a tighter normalized tolerance, respects the remaining work and deadline, and can consume at most sixteen 40-step checkpoints. Failed recovery returns a limit status. The compensated [original-space evaluation](../src/search/mip.rs) is shared with MIP validation, keeping integrality separate for LP relaxations.

[Before](measure68/before.csv) 18/36 Metal answers passed. A [300-step refinement cap](measure68/polish300.csv) reached 30/36 and honestly returned a limit for the largest varying case. The [final comparison](measure68/crossover.csv) reached **36/36**. Each cell below shows median milliseconds after one warm-up, five measured solves. A dash means no run met the common screen.

| Prices | Variables | CPU IPM | CPU rPDHG | Metal with recovery |
|---|---:|---:|---:|---:|
| Uniform | 512 | 1.46 | **1.07** | 4.47 |
| Uniform | 4,096 | 14.14 | **8.98** | 10.33 |
| Uniform | 16,384 | 68.29 | 33.62 | **28.34** |
| Varying | 512 | **1.40** | — | 6.31 |
| Varying | 4,096 | **16.45** | — | 37.96 |
| Varying | 16,384 | **71.46** | — | 137.82 |

The CPU rPDHG API still uses scaled KKT tests. Some numerical optimal statuses miss the stricter absolute or bound screen. IPM passed all 36. The largest uniform case saved 5.28 ms per warm solve against CPU rPDHG. Final pipeline construction alone took 51.76 ms, so at these medians about ten similar solves would amortize initialization. Initializations varied substantially across runs. The largest varying case reversed the ranking. A size-only device selector would make the wrong decision. Record convergence and recovery cost before introducing automatic device selection.

## 4. Routing regression and test disposition

The original X-n106-k14 release test missed the required 90% lower-bound threshold twice, including a serial run at 23,550 against 26,362. The pricing master begins with a depot round trip per customer. These expensive columns can distort the first dual prices. Each child also inherits the root bound, so arbitrarily early branching can repeat expensive work.

I tried more time at the root, an initial geometric price center and shared seed routes. More time alone still missed the threshold. Shared routes improved stability on X-n106 but the broad change weakened some X-n115 bounds. The [retained version](../src/search/vrp_cg.rs) starts each customer in turn, repeatedly appends the cheapest capacity-feasible detour and validates every column using the original demand. The master can choose among overlapping routes. These are neither a complete plan nor an upper bound. The policy applies only to large, dense bidirectional pricing with no supplied routes. A shared predicate for the half-route load limit keeps the pricing and initialization paths consistent.

| Published cutoff run | Earlier test / rerun | Final scoped runs | Required lower bound |
|---|---|---|---:|
| X-n106-k14, 2 s | 22,487 and 23,550 in failing tests, 24,794 on later baseline | 24,824 and 24,829 | 23,726 |
| X-n115-k10, 3 s | 10,857 on later baseline | 9,488 and 9,744 | 9,178 |

The final X-n115 bounds were weaker than that baseline even with its original pricing policy. Execution was time-limited, with wide variation between runs. Treat this as an unresolved performance risk. No thresholds changed. [All routing measurements](measure68/routing.csv) include alternate singleton cutoffs. No general routing improvement or proof claim follows from this exercise.

Final checks passed 309 release tests and all three opt-in campaigns run separately. Formatting, strict core Clippy and the Python lint checks passed. Metal was tested on the local Apple device. The new evidence does not include NVIDIA, commercial MILP solvers or an external research team's replication.

## 5. Next experiments in order

The following work is proposed. Each experiment must use the identical input, seed, resource cap and incumbent policy on both sides, plus a held-out family. Keep a fixed-work comparison alongside the time budget to distinguish search changes from throughput.

| Horizon | First-principles hypothesis and intervention | Decision rule |
|---|---|---|
| 0–30 days | A feasible plan has to satisfy all constraints simultaneously. Record the first violated rows, propagation depth and domain changes in dives. Compare conflict-directed repair, feasibility pump and restricted local branching. Separate root acquisition, rounding and repair on CMS750_4, wachplan and unitcal_7. | Promote only with better held-out time to first checked plan and no increase in wrong statuses. Set a development milestone of at least 9/12 plans at two seconds. |
| 0–30 days | A dual bound is lost either in modeling the relaxation, solving it, certifying it or managing open nodes. Log all four values for swath1 and mc11. Export each LP to an independent solver and record cut efficacy per second and per added nonzero. | Require lower dual shortfall integral with feasible coverage preserved. Replay every new class of reduction and cut before trusting pruning. |
| 30–60 days | CPU time is spent on bytes touched, branches and dependent operations. Trace pivots, factor fill, hot rows, allocations and cache misses. Compare portable release, native tuning, thin LTO and training-only PGO, one factor at a time. Use contiguous sparse workspaces, shared symbolic orderings and incremental updates only where profiles predict savings. | Predeclare 5% median end-to-end improvement as a promotion threshold, with no material tail or memory regression. Reject any change to numerical validity. Check x86-64 and ARM separately. |
| 30–90 days | GPU throughput depends on data residency, active constraints and iterations until high-precision recovery. Compare a persistent batch interface, mixed-precision residual replacement and CPU fallback against IPM and HPR-LP. Vary scaling, density and conditioning independently. | Publish accepted solves per second, cold and warm latency, bytes transferred and joules per accepted result. No automatic routing until held-out prediction beats always running the best single backend. Extend the same optional absolute accuracy screen to CPU rPDHG. |
| 30–90 days | On a fixed-route shop the critical path sets the makespan. A move can improve it only if all active longest paths are cut or shortened. Compare critical-block neighborhoods, incremental graph updates and exact CP polishing on the [332-case study](https://www.mdpi.com/2227-7390/14/12/2179) plus industrial holdouts. | Match CP-SAT, OptalCP, Hexaly and CP Optimizer at 1, 10, 60 and 600 seconds. Publish independently replayed makespan, lower bounds and memory by family. |
| 90–180 days | Verify broader transfer on the full [MIPLIB benchmark](https://miplib.zib.de/set_benchmark.html), [MiniZinc Challenge](https://www.minizinc.org/challenge/2026/results/), CVRPLIB, CUTEst, PGLib-OPF, [MINLPLib](https://minlplib.org/index.html) and [COCO](https://coco-platform.org/). Use commercial MILP peers where licensed. | Publish the complete failure ledger. For NLP distinguish local stationarity from global certification. For routing separate fleet size from distance. For black boxes match evaluation counts. External reproduction is required before a public leadership claim. |

The near-term objective is to solve more unfamiliar models correctly. Treat the current panel, its permutations and the analytical GPU families as development data from here onward.
