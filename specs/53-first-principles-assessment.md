# EdgeSolver against the optimization frontier

**20 December 2026 · v0.2.0 · revision `934ea0a` · CPU measurements on macOS arm64**

This is a baseline snapshot. See [repairs and reruns](54-result-integrity-and-frontier.md) for the subsequent implementation.

**Recommendation.** Use the fixed-route job-shop engine in a supervised scheduling pilot today. Evaluate the routing heuristic against actual fleet objectives. Treat general LP, MILP, FlatZinc and global optimization results as experimental until a separate checker accepts the original model and the returned solution. A decision that depends on optimality or infeasibility needs a verified bound or an independent solve.

The strongest finding is the quality of schedules on a million operations. The most consequential finding is that a valid-looking status can describe a different problem from the one the caller submitted. Both findings survived direct tests. The right investment is to preserve the specialized searches and make every engine satisfy the same result contract.

[Raw data and reproductions](assessment/) · [Benchmark runner](assessment/compare.py) · [Recompute statistics](assessment/summary.py) · [Earlier release claims](52-first-principles-h100-closures.md)

| Workload | Conclusion | Decisive observation |
|---|---|---|
| Fixed job shops | Strongest use case | All ten million-operation schedules replayed and averaged 3.55% shorter than published Hexaly 16 targets. On 15 smaller shops EdgeSolver won eight by median against local CP-SAT. |
| Distance-only CVRP | Competitive on this sample | The mean reference gap was 0.404% versus 0.372% for PyVRP when given EdgeSolver’s elapsed time. |
| General MILP | Useful source of initial plans | More checked incumbents than HiGHS, but HiGHS won 17 of the 25 shared objective comparisons. |
| Continuous LP | Promising on these relaxations | Both reported the same 29 optima within objective tolerance. Two EdgeSolver assignments missed the audit's feasibility threshold. |
| General CP and certification | Blocked on correctness | A required equality disappeared. A numerical lower bound exceeded a known feasible value. |
| Nonlinear and GPU workloads | No defensible public ranking yet | Structured examples lack a matched suite and common stopping criteria. |

## 1. What a solver has to establish

For minimization on a feasible set F, a feasible assignment x supplies an upper bound U = f(x). A valid relaxation supplies L ≤ min f over F. These are different deliverables. A small U is useful to a dispatcher. A high L is useful to someone deciding when search can stop. Infeasibility requires ruling out every assignment, and unboundedness requires more than a missing finite bound.

| Decision | Evidence required | Failure that invalidates it |
|---|---|---|
| Can I execute the plan? | Re-evaluate all original constraints, domains and objective components after reconstruction | A dropped constraint, fractional binary or missing customer |
| Is more search worthwhile? | U and L in the same units, direction and objective stage, with a declared gap rule | Comparing a distance bound to a number of vehicles |
| Can I depend on the answer? | Status, tolerances, stop reason and a replayable witness or independently checked proof | A rounded bound that cuts off the optimum or a partial proof labelled complete |
| Is this engine faster for my use? | Time to the same verified target, including setup and output, under equal resources | Comparing kernel time to process time, or a local optimum to global closure |

Three kinds of evidence appear below. **Measured** means I ran the pinned local code and checked the results. **Published** refers to a different experiment whose protocol matters. **Source review** identifies capabilities and risks without assigning a speed ranking. The comparison uses information available through December 20. It makes no projection for the rest of December.

## 2. Scheduling provides the strongest evidence

### Million-operation job shops — measured against published targets

I ran all ten Da Col–Teppan 1,000 × 1,000 instances. Each job visits every machine once. The [industrial adapter](../examples/industrial.rs) used four workers, seed 1, a ten-second search budget and a 250-million-probe cap. A separate [Python replay](../scripts/bottleneck.py) checked every machine permutation, rebuilt the job and machine precedence graph, rejected cycles and recomputed the longest path. All ten schedules passed. The [instance mapping](../scripts/bottleneck.py) uses the original names in the [SchedulingLab data](https://github.com/SchedulingLab/jsp-instances).

| Instance | EdgeSolver makespan | Hexaly 16 published, 600 s | Shorter by | Edge solve s |
|---|---:|---:|---:|---:|
| LTA81 | 845,709 | 877,025 | 3.57% | 9.74 |
| LTA82 | 844,497 | 876,904 | 3.70% | 9.56 |
| LTA83 | 845,856 | 878,270 | 3.69% | 9.62 |
| LTA84 | 844,756 | 876,534 | 3.63% | 9.62 |
| LTA85 | 846,299 | 877,537 | 3.56% | 10.27 |
| LTA86 | 845,221 | 875,830 | 3.49% | 9.67 |
| LTA87 | 847,346 | 876,140 | 3.29% | 9.84 |
| LTA88 | 846,996 | 875,842 | 3.29% | 10.30 |
| LTA89 | 844,804 | 876,086 | 3.57% | 9.85 |
| LTA90 | 842,289 | 875,021 | 3.74% | 9.79 |

**Mean improvement was 3.55%**, weighting each instance equally. Setup, search and output averaged 0.31, 9.83 and 0.32 seconds, respectively. [Measured rows](assessment/large.csv) and [Hexaly’s vendor table](https://www.hexaly.com/benchmarks/hexaly-vs-cp-optimizer-vs-or-tools-on-the-job-shop-scheduling-problem-jssp) use different machines. Hexaly used a Ryzen 7 7700. I did not run its binary. There is no supported speedup factor or world-record claim here. All ten EdgeSolver statuses were Feasible. The lower bounds remain roughly 35% below the returned schedules.

**Why this scales.** Once each machine's order is chosen, the earliest finish of an operation is its duration plus the later of its job and machine predecessors' finishes. Scoring an acyclic order takes linear time in operations. A million operations need about two million immediate precedence edges, compared with 499.5 million possible pairwise order decisions on the machines. This comparison describes two representations, not the internal storage of any competitor. EdgeSolver [renumbers tasks topologically](../src/search/shop/dense/wave.rs), scans compact predecessor and successor arrays, and changes blocks near critical paths. It avoids paying for general propagation on every move. The [proof engine](../src/search/shop/proof.rs) faces a harder question, whether *every* ordering fails at a shorter horizon. Machine load remains a weak bound when waiting across many machines dominates.

### Conventional shops — measured against OR-Tools CP-SAT 9.15.6755

[15 selected instances × three seeds](assessment/shop.csv), one second per solve, four requested workers each. Both sides used mandatory fixed-duration operations, job precedence, machine exclusivity and makespan. I checked both schedules from start times and durations, including machine overlap and the actual finish time.

- EdgeSolver produced shorter schedules in **29 runs, tied 8 and lost 8**. Comparing each instance's median over seeds gives **8 wins, 3 ties and 4 losses**. The median relative change across those 15 pairs was −1.35%. The mean across 45 runs was −2.61%, helped by SWV11 (median 3,152 vs 3,731).
- EdgeSolver reported Optimal 9 times and CP-SAT 8. The EdgeSolver lower bound was higher 16 times, equal 28 and lower once. Feasibility replay does not independently establish either solver's proof.
- On FT10 the three EdgeSolver makespans were 930, 952 and 981. CP-SAT's median was 940. A single favorable seed reverses the median verdict. In 24 of 45 runs EdgeSolver returned in under 100 ms. Instrument stop reasons and test larger iteration budgets before attributing this to convergence.

**Where that result travels.** It supports the fixed-route specialization. Optional operations, alternatives, calendars and setup times change both the graph and the neighborhoods. A [2026 controlled 332-case study](https://www.mdpi.com/2227-7390/14/12/2179) with 600 seconds per instance reports 191 optima for OptalCP, 166 for CP Optimizer, 144 for OR-Tools and 116 for Hexaly 14. Its results vary substantially with shop shape. EdgeSolver's [earlier internal 332-case study](22-congestion.md) recorded 427 closures across 996 runs, with 136 instances closed on all three seeds. Those protocols cannot be pooled. OptalCP and CP Optimizer belong in the next direct comparison.

**How much improvement remains on smaller shops?** I matched the 15 one-second EdgeSolver medians to the [published 600-second results archived by instance](frontier/joined.csv) from the [study workbook](https://github.com/fjyuraszeck/CP-Benchmark). EdgeSolver tied OptalCP four times and trailed it eleven times, averaging 4.80% longer. The corresponding mean excesses were 4.00% against CP Optimizer, 3.87% against OR-Tools 9.14 and 2.66% against Hexaly 14. These are useful quality targets for a longer run. Comparing CP-SAT at one second and 600 seconds also illustrates why a short-budget advantage cannot establish general superiority.

## 3. Routing comes close on distance, with material limits on proof

The [repository comparison](../scripts/full-7suite-ci.py) runs a model that minimizes vehicles first and distance second, then scores only distance against PyVRP. It also gives EdgeSolver four requested workers. Those choices can change the winner. I removed the fleet objective in a temporary model, allowed one vehicle per customer on both sides, used rounded Euclidean distances and requested one EdgeSolver worker against [PyVRP's single-trajectory ILS](https://pyvrp.org/stable/dev/algorithm.html). The checker reconstructed depot legs, total distance, demand and exactly-once service for both outputs.

| Seven Set X cases × three seeds | Edge wins / ties / losses | Mean gap, Edge | Mean gap, PyVRP 0.14.1 | Median elapsed, Edge / peer |
|---|---:|---:|---:|---:|
| [Two seconds requested](assessment/route.csv) | 10 / 3 / 8 | 0.404% | 0.401% | 2.424 / 2.005 s |
| [PyVRP rerun with each Edge elapsed time](assessment/matched.csv) | 8 / 4 / 9 | 0.404% | 0.372% | 2.424 / 2.429 s |

Gap means 100 × (distance / [CVRPLIB reference](https://galgos.inf.puc-rio.br/cvrplib/en/instances) − 1), averaged over runs. Comparing the seven seed medians changes from 5/1/1 to 2/2/3. The second experiment reuses the same EdgeSolver outputs and gives PyVRP's solve call the entire Edge CLI duration. It favors the peer on setup. The small change in winner is the point. **The data support competitive quality and no reliable lead.** These are the first seven small X cases, with 100–128 customers. They do not establish performance on rich fleets, hard time windows or 30,000 stops.

The [local search](../src/search/routes_local.rs) can score a relocation by replacing a few arcs. This computational advantage shrinks when feasibility depends on downstream time windows or linked pickups. A branch-price-and-cut engine has a different burden. The restricted master contains only some routes. For minimization its optimum can exceed the full LP optimum. Closing a node requires pricing over the relevant route space, or a valid correction for any missing negative reduced costs.

**I tested the effect of supplying a known answer.** The [release test](../tests/phase25_first_principles_closures.rs#L122) passes the published objective as the upper cutoff, ignores the returned upper bound and can skip missing files. I reran the [direct BPC API](../src/search/vrp_cg.rs#L1675) with that cutoff and with an independently computable feasible cost, one trip per customer. Neither experiment provided routes.

| Instance | Budget | Singleton cutoff → returned [L, U] | Published cutoff → returned [L, U] |
|---|---:|---:|---:|
| X-n106-k14 | 2 s | 182,312 → [24,811, 182,312] | 26,362 → [24,820, 26,362] |
| X-n115-k10 | 3 s | 83,778 → [10,606, 83,778] | 12,747 → [10,589, 12,747] |

[Probe](assessment/pricing.rs) · [Results](assessment/pricing.csv). Lower bounds were similar. Every upper bound remained the input value. The release percentages measure distance from the published answer. They give no evidence the bound routine discovered such a route. An effective production combination would start with a checked heuristic route, preserve its witness alongside its cost and verify the final pair. The direct API accepts 3–250 customers and the [search loop](../src/search/vrp_cg.rs#L2704) stops at 120 nodes. The [automatic HXM path](../src/search/vrp.rs#L1386) has a 65-customer ceiling. Compare full proof times and open gaps with VRPSolver and [RouteOpt, including its 2026 replicated branching study](https://pubsonline.informs.org/doi/10.1287/opre.2023.0615).

## 4. LP and MILP separate the value of finding a plan from proving it

**Measured against HiGHS 1.16.1.** I used all 31 cached minimization MPS files with a two-second requested budget and seed zero. HiGHS was set to four threads. EdgeSolver's [tree worker count](../src/search/mip.rs#L3629) is capped at four, with no equivalent global thread control in the MPS CLI. I checked both assignments against the matrix read by HiGHS, recomputing bounds, integrality, row activities and objective. The check uses independent arithmetic in Python and NumPy. HiGHS supplies the parser, so this is not two independent interpretations of MPS.

| [MILP outcome](assessment/mip.csv) | EdgeSolver | HiGHS |
|---|---:|---:|
| Incumbents passing the absolute 10⁻⁶ screen | 28/31 | 26/31 |
| Only solver with a passing incumbent | 3 | 1 |
| Strictly better objective, 25 jointly valid pairs | 5 | 17 |
| Stronger reported lower bound, 31 pairs | 7 | 17 |
| Reported Optimal | 1 | 2 |
| Median normalized lower-bound shortfall on 29 reference cases | 7.53% | 2.41% |

There were three objective ties, seven bound ties and two cases where neither passed. Ties use 10⁻⁶ × max(1, |a|, |b|). Of the 31 names, **29** match the [official 240-case benchmark](https://miplib.zib.de/set_benchmark.html), all labelled easy there. I excluded `flugpl` and `k16x240b` from the reference calculation. Shortfall is 100 × (reference − L) / max(1, |reference|). Neither solver exceeded the [29 reference objectives](assessment/reference.csv) beyond tolerance. This is a one-sided error screen, not a proof of soundness.

**Three cases explain the trade-off.**

- On `enlight_hard`, EdgeSolver found the [known optimum of 37](https://miplib.zib.de/instance_details_enlight_hard.html) but reported L = 24 and Feasible. HiGHS found no incumbent. EdgeSolver also supplied the only passing solutions on `ic97_potential` and `neos-3024952-loue`. The [CDCL feasibility heuristic](../src/search/heuristics.rs) is worth isolating in an ablation.
- On `gen-ip054`, EdgeSolver delivered [6,779.67, 6,858.88] versus [6,770.60, 6,864.70]. It improved both endpoints. On `tr12-30`, EdgeSolver delivered [93,009, 138,895] versus [130,364, 131,321]. The latter comparison illustrates why counting bound wins hides the size of the remaining search.
- On `mas74` the apparent win fails the integrality check below. A user might reasonably accept the JSON at face value. A benchmarking system must reject it.

**LP control.** I removed integrality with HiGHS, serialized each relaxation, then reread exactly that file for both solvers. [Both reported Optimal on the same 29/31](assessment/lp.csv), with all 29 objective pairs agreeing to the comparison tolerance. Two EdgeSolver points exceeded the absolute feasibility screen, `pk1` at 1.19 × 10⁻⁶ and `neos-3083819-nubu` at 1.84 × 10⁻⁵. All 29 HiGHS points passed. The release uses a different [scaled and aggregate rule](../src/search/mip.rs#L2346). On `cod105` and `qap10` only EdgeSolver returned a passing feasible point within these runs. Median durations were 17.5 ms for the Edge process and 4.1 ms for the HiGHS run call. Setup and serialization differ too much to infer a kernel speed ratio.

**Why the distinction matters.** A MILP solver spends its budget on root processing and then repeated related LPs, propagation, cut separation and heuristics. A slower root step can be profitable if it eliminates enough future nodes. Cold LP agreement says little about warm reoptimization after one bound changes. Measure root gap closed per second, time to first verified incumbent, basis reuse, refactorizations, and the time integral of the remaining gap. For instance, the `tr12-30` raw LP is about 14,210 for both. The engineering question is how HiGHS raises that to 130,364 while EdgeSolver reaches 93,009. A profile of presolve, root cuts and subsequent branching can isolate the difference. These measurements alone cannot.

## 5. Six reproducible reasons to limit trust in the current release

The release build passed **235 tests, 3 ignored**. The [vendor quality check](../scripts/vendor.py) also completed all 33 reference cases. Neither suite rules out the failures below. The first four affect the meaning of a numerical answer. The last two affect proof export and integration.

| Finding on this revision | Evidence and consequence | Acceptance test for a fix |
|---|---|---|
| FlatZinc drops a standard constraint | [Three lines](assessment/equality.fzn) require x = 1 and minimize x. The CLI returns **Optimal, x = 0, violation = 0**. The [parser default](../src/fzn_fmt.rs#L494) ignores unrecognized predicates, including [int_eq](https://docs.minizinc.dev/en/stable/lib-flatzinc-int.html). | Return x = 1. Reject every unsupported predicate, domain and objective explicitly. Replay against the source model. |
| A fractional MILP incumbent passes | [Second mas74 run](assessment/mas74.json) reports Feasible at 11,801.1209176 with zero violation. Binary x47 = 0.0000518491 and x102 = 0.999948151. [eval_primal](../src/search/mip.rs#L300) checks rows only and the [postsolve path](../src/search/mip.rs#L2346) reuses it. | Check all original variable bounds and integrality before publishing or pruning with any incumbent. Reject or repair and recheck. |
| An unbounded LP emits an infeasible point | [Minimize −x subject to x ≥ 1](assessment/unbounded.lp) has a feasible ray x = 1 + t for t ≥ 0. HiGHS reports Unbounded. EdgeSolver returns **Feasible, x = 0, violation = 1**. Its [public status enum](../src/search.rs#L72) lacks Unbounded and the postsolve fallback only downgrades Optimal. | Return Unbounded with a verified point and ray, or Unknown. Never publish x = 0 as feasible. |
| A claimed safe lower bound exceeds the optimum | The [standalone Rust example](assessment/bound.rs) returns −5,793.325815 for an LP with exact minimum −8,192. The error is +2,398.67. | Require L ≤ −8,192. Test reordered coefficients, scaling, cancellation, unbounded boxes and nonfinite data against exact arithmetic. |
| The proof file cannot establish the JSON result | On `flugpl` the CLI reports Optimal at 1,201,500. The [actual export](assessment/flugpl.vipr.txt) gives a range starting at 1,167,185.73. The [writer](../src/cert.rs#L60) omits names, integer declarations, the objective, row definitions and branch assumptions required to reconstruct a [VIPR 1.0 proof](https://github.com/scipopt/vipr/blob/master/cert_spec_v1_0.md). | Issue one solve ID and one deadline. Distinguish a partial bound from a full proof. Require acceptance by [vprchck](https://github.com/scipopt/vipr) and equality to the returned claim. I inspected the format directly. The checker was unavailable. |
| Two-objective CVRP mixes bound units | The cached A-n33-k5 model with four workers and one second failed with `inconsistent job-shop certificate`. The [parallel path](../src/search.rs#L327) compares distance with the last objective, then [finish](../src/search.rs#L455) compares the bound to the first, fleet size. | Tag every bound with objective index, sense and assumptions. Prove fleet size before conditioning on it to certify distance. |

### Why a small arithmetic helper matters so much

For row bounds ℓ ≤ Ax ≤ u, box bounds a ≤ x ≤ b and any vector y, write

```text
c₀ + cᵀx = c₀ + yᵀAx + (c − Aᵀy)ᵀx

L(y) = c₀ + Σᵢ min{yᵢℓᵢ, yᵢuᵢ} + Σⱼ min{rⱼaⱼ, rⱼbⱼ},  r = c − Aᵀy
```

With the usual zero-multiplier convention, each term minimizes over a superset of attainable values. This is a valid lower bound in exact arithmetic. A floating-point implementation must also bound the accumulation error in the adverse direction.

Take 8,193 variables in [0,1], no rows, and objective 2⁵⁴ − Σⱼ₌₁…₈₁₉₂ xⱼ − 2⁵⁴ x₈₁₉₃. Setting every variable to one is optimal. Repeated subtraction of one from 2⁵⁴ rounds back to 2⁵⁴ in binary64. The final large subtraction cancels the constant. The [box-bound routine](../src/search/lp.rs#L239) subtracts an allowance proportional to √n, which is insufficient for these errors with the same sign. Taking the maximum with another estimate preserves the invalid bound. This reproduces a failure in the public helper. It does **not** show a wrong optimum on the 29 benchmark rows.

The risk spreads because [GPU probes](../src/search/gpu.rs#L155), [certificate verification](../src/cert.rs#L168) and [spatial branch-and-bound](../src/search/minlp.rs#L3071) depend on the same computation. Repeating it on a CPU gives a second computation of GPU output but no independent guarantee about the formula. Use directed interval accumulation with a proved error budget or an exact fallback for decisive comparisons. Return a weaker bound when the enclosure is uncertain. Likewise, [proof export](../src/main.rs#L124) currently runs a separate solve, and [proof generation](../src/search/mip.rs#L2266) can fall back to a root bound. Even perfect arithmetic would leave that provenance issue.

## 6. The December 2026 comparison by workload

These public results define meaningful targets. No EdgeSolver run here used a commercial solver binary, an NVIDIA accelerator or the complete public suites below. Different hardware, preprocessing, stopping tolerances and tasks preclude extrapolating a ranking from short local runs.

| Task and public evidence | What matters for EdgeSolver |
|---|---|
| **Production MILP.** On [Mittelmann's December 18 test](https://plato.asu.edu/ftp/milp.html), COPT 9 solved 225/240, Optverse 210 and HiGHS 1.16.1 187 with a two-hour limit on preprocessed instances. [Gurobi 14](https://support.gurobi.com/hc/en-us/articles/20031469571217-Highlights-of-past-Gurobi-releases) shipped in November with parallel dual simplex and PDHG-based MIP heuristics. [Withdrawals](https://plato.asu.edu/bench.html) limit the table's coverage. | A small two-second incumbent comparison cannot predict time to proof. Test full coverage, difficult infeasibility, model perturbations and presolve recovery. Gurobi 13 is already a dated reference. |
| **Exact MILP.** [SCIP 10](https://scipopt.org/doc-10.0.2/html/RN10.php) provides a numerically exact mode for rational data and branch-and-bound certification. | Compare rational claims with independent proof replay. Floating-point search remains useful for candidate generation. |
| **LP with a basis.** [LPopt, December 18](https://plato.asu.edu/ftp/lpopt.html) reports COPT 65/65, MOSEK 53 and HiGHS 51. | Verify basis rank, primal and dual residuals, and objective agreement on the original model. A first-order near-solution alone does not supply a reusable basis. |
| **GPU LP.** [LPfeas](https://plato.asu.edu/ftp/lpfeas.html) reports 64/65 for the COPT GPU column, 63 for HPR-LP, 62 for cuOpt 26.10 and 57 for cuPDLPx. Sixteen inputs are undisclosed. | Use the accessible subset and list omissions. The [GPU bridge](../src/search/gpu.rs#L120) spawns a process, sends data and checks bounds on CPU. Report transfer, scaling, solve, verification and crossover separately. The [crossover path](../src/search/gpu.rs#L379) requires at most 10,000 rows. The README's large-LP and small crossover timings describe different workloads. |
| **General CP.** OR-Tools CP-SAT won Fixed, Free, Parallel and Open in the [2026 MiniZinc Challenge](https://www.minizinc.org/challenge/2026/results/). | The HXM scheduling wins use a specialized graph search. They do not exercise the FlatZinc parser or general [clause-learning engine](../src/search/cdcl.rs). Audit semantic coverage and measure accepted, rejected and incorrectly solved cases separately. |
| **Local smooth NLP.** [AMPL-NLP, November 7](https://plato.asu.edu/ftp/ampl-nlp.html) reports 47/47 for Knitro 16, COPT and Pounce, 42 for Ipopt. | The [structured power-flow test](../tests/phase11.rs#L59) checks Feasible and residuals. A feasible low-residual point can still admit a cost-reducing feasible direction. Report stationarity, complementarity, maximum violation, objective and robustness to initial points. Test diverse sparsity and scaling before generalizing from the [reported 100k-variable case](42-beyond-sota-real-benchmarks-plan.md). |
| **Global MINLP.** [Mittelmann, December 12](https://plato.asu.edu/ftp/minlp.html) reports BARON 166/200 and SCIP 154/200 at two hours, feasibility tolerance 10⁻⁶. | [Spatial search](../src/search/minlp.rs#L3734) has a relative closure test of 10⁻⁴ × (1 + abs(U)). Publish the interval and termination reason. Compare domain coverage and time to global gap on the same 200, separating unsupported expressions from timeouts. |

### How the architecture affects these comparisons

**Dispatch is the product's main strength and a source of discontinuities.** The [HXM dispatcher](../src/search.rs#L377) tries enumeration, recognizers and specialized engines in order. A small semantic or syntactic change can divert a model into a different search. The [MPS wrapper](../src/mps.rs#L432) labels results by the presence of integer variables even when simplex or IPM did the work. Record the actual backend, recognized assumptions, fallback reason and algorithm transitions. Benchmark equivalent formulations with renamed variables, reordered constraints, decomposed expressions and one extra side constraint.

**Shared computation amplifies both improvements and mistakes.** Matrix storage, cuts and warm bases are useful common infrastructure. The [bound exchange](../src/search/bound_bus.rs#L16) uses atomics for scalar state and mutexes for payloads. It checks a relative tolerance. In [CP](../src/search/cdcl.rs#L4645), a closed bus can lead to Optimal. At U = 10⁹, a relative threshold of 10⁻⁶ permits about 1,000 integer objective units. This is a source-level risk, not a measured wrong CP result. An exact integer proof needs to exclude every strictly better attainable value, accounting for objective granularity and safe rounding.

**Sparse structure is more predictive than dimension.** A banded network with regular repeated expressions can make derivative evaluation and sparse factorization unusually cheap. In general NLP, fill-in, indefiniteness, restoration and conditioning dominate. In global optimization, each bilinear envelope weakens as either operand's interval widens. On a rectangle the maximum separation of the upper and lower McCormick envelopes is half the product of the widths, attained at the center. Halving both widths quarters that separation. Prioritize safe bound tightening where this reduces subsequent branching enough to repay the LP work. GPU batching helps only when the common matrix is reused enough to cover IPC and certification.

**Deployment has real advantages with specific limits.** The [core crate](../src/lib.rs) forbids unsafe Rust and its [manifest](../Cargo.toml) needs only Serde and JSON as direct dependencies. The [C ABI](../bindings/c-abi/src/lib.rs#L76) necessarily handles raw pointers and copies several arrays into owned vectors. Direct CSR interchange avoids text parsing, but calling the whole pipeline zero-copy overstates the implementation. The AGPL-3.0-or-later license is also a deployment consideration. Benchmark peak memory and repeated update cost before claiming an advantage for embedded systems. The [LP update helpers](../src/search/lp.rs#L337) clone the LP.

## 7. Priorities and tests that would change the verdict

1. **Make result validity a release condition.** Reject ignored semantics. Check original rows, variable bounds, integrality, all objective stages and finite values before accepting incumbents and after reconstruction. Distinguish unsupported, numerical failure, limit, local stationarity, gap closure, unboundedness and verified proof. Preserve the exact failing inputs above as regressions. If checks disagree, suppress the claim and record the reason.
2. **Separate search from proof.** Keep a fast numerical path. Require an independently justified enclosure or a replayable derivation at consequential pruning decisions. Carry model identity, scaling, objective stage, local assumptions, tolerance and witness with every exchanged bound. Compare small randomly generated problems with exhaustive or rational optima. Change row order and scale, add redundant constraints, interrupt during branching and retry across workers.
3. **Pursue the scheduling advantage first.** Publish machine-order witnesses for all ten large instances across at least five seeds. Invite independent replay. On the 332-case corpus run common 1, 10, 60 and 600 second checkpoints, report both primal and proof performance by shape and compare against OptalCP, CP Optimizer, CP-SAT and Hexaly where available. Then add assignments, setups and resource calendars one at a time to measure where the advantage disappears.
4. **Make routing and MILP earn broader claims.** Hold out instance families before tuning. Test all 100 Set X instances, match distance and fleet rules and record actual elapsed time. Separate known-cutoff proof tests from cold starts. For MILP run the official 240 with a frozen manifest. Publish failures and timeouts, checked solution files, primal and dual trajectories, shifted geometric means with a declared shift and cap, peak RSS and CPU time. Use both equal-wall and equal-core comparisons.
5. **Expand numerical coverage before adding more algorithms.** Start the LP, NLP and MINLP suites above with supported-input counts and residual audits. Run GPU and CPU paths on identical instances with identical acceptance tests. Attribute wins by disabling presolve, cuts, heuristics, basis reuse and GPU dispatch separately. Stop optimizing a component when it improves throughput without improving checked outcomes.

**Decision rule.** A reproducible scheduling advantage justifies a scoped pilot with independent replay. A broad replacement claim needs both zero unresolved incorrect statuses in the evaluation and competitive results on unseen workloads at the same accuracy and resource budget. Until then, an effective integration is to feed independently validated EdgeSolver plans into a trusted solver as candidate incumbents and measure whether the combined approach beats either engine alone.

## 8. Audit scope and reproduction

I rebuilt the release with Rust 1.95.0, ran the locked test suite and vendor check, and used the [pinned Python peers](../scripts/market-requirements.txt) under Python 3.12.14. The 31 MPS and seven routing cases are the available local cache. The 15 classical shops were selected across families and sizes. These inputs have previously been available to the developers. The comparisons are descriptive, with no blinded holdout or statistical independence assumption across seeds. EdgeSolver was run first. A solver deadline is cooperative. Edge elapsed includes process launch, reading and output. Peer timers exclude input preparation. No CPU affinity or machine isolation was enforced.

The [existing seven-suite runner](../scripts/full-7suite-ci.py) calls three suites, selects a sorted job-shop prefix, accepts self-reported violations and checks the MIP lower bound against a peer incumbent only when present. A weak incumbent can conceal an invalid lower bound. The independent checks here improve on that protocol but still use floating point. They do not certify every relaxation, cut, lower bound or proof. [Reproduction details](assessment/README.md) describe the exact commands, caches, checks and retained evidence.
