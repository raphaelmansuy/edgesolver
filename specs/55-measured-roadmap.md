# EdgeSolver after the first roadmap experiments

**December 20, 2026** · [Reproduction and data](roadmap/README.md) · [Previous assessment](53-first-principles-assessment.md) · [Ten research priorities](54-result-integrity-and-frontier.md#3-a-research-program-derived-from-the-bottlenecks)

**The MILP gap narrowed. HiGHS still has the stronger general solver in this sample.** EdgeSolver reached three verified reference objectives and found more feasible assignments than HiGHS in both runs. HiGHS returned the better objective on 17 of 26 shared solutions at seed zero and 19 of 27 at seed one. The most consistent broader improvement came from skipping redundant route comparisons. Performance leadership remains unestablished.

## 1. What moved the MILP gap

Each run used the same 31 MIPLIB models with a two-second solve budget. The median measures 100 × max(0, primal − lower bound) / max(1, |primal|). For each seed the table uses only the 26 models with an accepted assignment and finite bound from **all four** solvers. These common sets can differ between seeds. The next table includes coverage across all 31.

| Run | Previous EdgeSolver | Revised EdgeSolver | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| [Seed 0](roadmap/integrated.csv) | 14.67% | **9.45%** | 3.07% | 18.08% |
| [Seed 1](roadmap/replicate.csv) | 15.39% | **8.48%** | 4.36% | 19.35% |

| Seed | Accepted before / after / HiGHS / SCIP | After vs before objective W/T/L | After vs HiGHS objective W/T/L | After vs HiGHS lower bound W/T/L |
|---|---|---|---|---|
| 0 | 28 / 28 / 26 / 28 | 6 / 20 / 2 | 6 / 3 / 17 | 8 / 8 / 15 |
| 1 | 29 / 30 / 27 / 28 | 8 / 20 / 1 | 5 / 3 / 19 | 8 / 8 / 15 |

An objective comparison requires two valid assignments. Missing scores count separately. The maximum measured EdgeSolver violation across the two runs was 10⁻⁷. At seed zero EdgeSolver missed `ic97_potential`, `neos-1456979` and `ns1208400`. At seed one only `ns1208400` remained missing. Relative to the previous executable, the seed-zero objective deteriorated on `neos-3024952-loue` and `qap10`, and the seed-one objective deteriorated on `pg5_34`. Against SCIP the objective scores were 14/2/11 and 12/2/14. The lower-bound comparisons with the previous executable were 5/21/5 and 6/15/10. Large gains on a few models coexist with a substantial general search deficit.

### Three structural reductions

The [MILP dispatcher](../src/search/mip.rs) inspects the original constraints. The same public solver serves MPS, LP and extracted linear models. A rejected structure returns to general search. Both exact paths share original-model replay before returning optimal status. Their limits cap memory and work. No dispatch depends on an instance name or a reference solution.

| Model and mechanism | Previous → revised, seed 0 | Independent check |
|---|---|---|
| [Fixed-charge flow](../src/search/mip/terminal_tree.rs) on `p200x1188c` | 15,747 → **15,078** in 12.5 ms for the revised CLI | HiGHS attained 15,078. Both seeds matched the [reference](assessment/reference.csv). |
| [Binary packing](../src/search/mip/packing.rs) on `markshare_4_0` | 12 → **1** | The published benchmark objective is 1. HiGHS reached 7 and SCIP reached 5 at seed zero. |
| [Production planning](../src/search/mip/lots.rs) on `tr12-30` | 138,447 → **133,226**. Lower bound 93,009.19 → **130,124.42** | The reference is 130,596. HiGHS returned 131,321 and a bound of 130,363.74. SCIP returned 131,495. |

**Network design.** When each activated arc can carry total demand, shipping has no marginal cost and activation costs are nonnegative, any feasible flow connects the terminals. Conversely a connecting directed tree carries the required flow. The cost for terminal set S at vertex v follows from the cheapest split at a branching point followed by shortest-path closure. The solver reconstructs arc loads from the chosen splits. It accepts a single source or a single sink, with at most ten opposite terminals.

**Packing.** Eliminating each eligible unit slack gives an objective constant and additive gains. Splitting at most 32 binary choices in half turns a search over all assignments into compatibility queries over at most eight resources. A subtree is redundant if its maximum gain cannot improve the incumbent or its componentwise minimum use exceeds capacity. The final assignment restores the slack variables. Integer arithmetic avoids tolerance-dependent comparisons.

**Production.** Pricing shared capacity at nonnegative multipliers gives a lower bound. In the relaxed problem a demand uses its cheapest open predecessor. Relative unit costs of earlier suppliers are independent of the delivery date. An interval dynamic program can therefore optimize each item. Prices use a denominator of 4,096 and 128-bit sums. A separate repair moves excess production earlier, paying setup and holding costs. Only a replayed feasible schedule competes for the incumbent. The [intermediate run](roadmap/mip.csv) achieved the same bound with a much worse incumbent of 142,566 before repair. The two final runs both reached 133,226. The shared gap remains open.

[Exhaustive Rust tests](../src/search/mip/oracles.rs) check 20 packing models, 24 directed networks in both orientations and 80 small production problems. They compare objectives or valid lower bounds to direct enumeration. A [parallel replay test](../tests/phase20_three_pillars.rs) uses an equivalent finite row side to exercise general branch-and-cut as well as direct packing.

### What limits general search

The optional `EDGESOLVER_TRACE_MIP=1` trace records fractional variables, LP iterations, cut counts, nonzeros, bounds and elapsed separation plus reoptimization time. In [one 50v-10 run](roadmap/50v-10.trace), the first 14 cuts added 926 coefficients and consumed 173 ms with no accepted bound improvement. A later subproblem gained 101.18 in 3.5 ms from 15 cuts. Subproblem bounds apply locally. The next useful comparison would randomly allocate identical root states to short strong branching, reliability branching and different cut budgets. Log improvement per millisecond, first incumbent, basis fill and failed pivots separately. This run does not isolate the effect of the tighter fractional branching threshold or establish which policy generalizes.

## 2. Search and numerical work

| Workload | Change and evidence | Interpretation |
|---|---|---|
| [Distance CVRP](roadmap/route.csv) | [Cache](../src/search/routes_local.rs) the last complete unsuccessful directed sweep and compare exact route paths after edits. Reuse insertion scratch storage. On all 100 Set X cases, 88/11/1 against the previous executable. Mean distance fell 2.41%. | Paired 95% bootstrap interval for the mean change was −3.37% to −1.63%. Against PyVRP 0.14.1 the score was 73/1/26, with a mean change of −0.13% and interval −0.56% to +0.51%. Median elapsed was 1.212 s against 1.017 s. EdgeSolver reached 4.804 s on the slowest run. |
| [Fleet first](roadmap/fleet.csv) | Same cache, lexicographic scoring. 91/9/0 against the previous executable. 62/0/22 against PyVRP on the 84 shared feasible cases. | PyVRP's fixed-vehicle penalty encoding reached a penalty ceiling. Its 16 infeasible results remain outside the paired comparison. |
| [Exact CVRP](roadmap/exact.csv) | [Subset routing](../src/search/vrp_cg.rs) computes shortest depot tours for feasible subsets and partitions by the first remaining customer up to 13 customers. The input cutoff is ignored here. All 20 cases with four to seven customers matched exhaustive enumeration and CP-SAT. | Median in-process time fell from 116.67 to 3.58 µs. CP-SAT took 2.97 ms. Enumeration scales exponentially. Larger symmetric instances still depend on valid cutoffs and numerical pricing. |
| [Job shop](roadmap/shop.csv) | [Sampled critical paths](../src/search/shop.rs) weight tight machine arcs by prefix and suffix path counts every 64 steps. The 242 cases scored 49/151/42 against the previous executable and 216/26/0 against one-worker CP-SAT. | The mean change against baseline was −0.087%. The family bootstrap interval spans −0.191% to +0.049%. Enable the experiment with `EDGESOLVER_CRITICAL_PATHS=1`. Default scheduling is unchanged. |
| [Constraint programming](roadmap/domains.csv) | [Difference projection](../src/search/cdcl.rs) propagates both endpoints using widened integer arithmetic. A feasible lower or upper vector optimizes any one coordinate in the corresponding direction. All 48 generated FlatZinc cases agreed with enumeration and CP-SAT, including 20 infeasible cases. | [In-process chain tests](roadmap/differences.csv) exposed an order-dependent fallback. Alternating sweep direction brought the reversed 128-variable chain from 24.17 ms to 1.92 µs. The CLI median for tiny models was still 4.67 ms against CP-SAT's 0.29 ms solve call. |
| [LP](roadmap/lp.csv) | [Shared sparse LDL](../src/search/sparse_ldl.rs) skips extra ordering work at zero fill. [LP](../src/search/ipm.rs) and [NLP](../src/search/ipopt_nlp.rs) reuse a correction workspace and accept refinement only on reduced residual. EdgeSolver returned 31 feasible relaxations and 29 optimal statuses. All 29 HiGHS solutions agreed. | CLI median rose from 16.48 to 20.02 ms. HiGHS took 3.91 ms in process. [Direct CPU solves](roadmap/sparse.csv) at 4,096 variables rose from 13.66 to 14.03 ms. This is an accuracy safeguard with measurable overhead. |
| [NLP and MINLP](roadmap/domains.csv) | Ten equality-constrained quadratic models passed feasibility, objective and projected-gradient checks against the analytical solution and SciPy SLSQP. [Root OBBT](../src/search/minlp.rs) ranks up to 48 probes by potential envelope error. All 16 bilinear cases matched enumeration and SCIP. | CLI medians were 4.95 and 6.48 ms. SLSQP and SCIP took 0.68 and 2.91 ms in process. These examples check optima and the ordering unit test checks late-index selection. The experiments do not isolate probe savings or demonstrate better global search. |
| [Metal](roadmap/gpu.csv) | [One serial encoder per batch](../accelerators/metal/src/rpdhg.rs) replaces three encoders per iteration. All 24 device runs matched the analytical values and HiGHS within tolerance at 160 iterations. CPU checks reject nonfinite batch multipliers. | Repeated launch medians rose from 60.20 to 61.77 ms at 512 variables and 67.43 to 68.92 ms at 4,096. The native CPU interior-point solver was faster on both. No general GPU acceleration claim is warranted. |

## 3. What the evidence establishes

The [replay guide](roadmap/README.md) gives the commands, versions, hashes, budgets and acceptance rules. The two MILP runs used different concurrent job counts on a shared machine. Timing differences affect work completed. The sample contributed to development, and the seeds reuse the same instances. The bootstrap resamples whole routing instances and scheduling families with 2,000 draws. Its intervals describe this dataset. They exclude machine variation, development selection and objective-encoding bias.

The [proof check](roadmap/proof.json) compared the encoded model with a separate MPS read and verified the exact VIPR interval [1,201,500, 1,201,500] for `flugpl`. The other two MILP optima agree with published values. Independent primal replay checks feasibility. Comparing bounds with attainable objectives catches contradictions but cannot prove every lower bound, infeasibility decision or search tree.

The locked release suite passed 252 tests. All three normally ignored campaigns also passed when run separately. The [27 Augerat cases](roadmap/augerat.csv) supplied best-known cutoffs and three seconds per case. Seven computed lower bounds reached the supplied cutoff and the average remaining gap was 1.11%. The [scale runs](roadmap/scale.txt) included one million flexible job-shop operations, 30,000 stops, automatic differentiation and a sparse grid factorization. These are internal checks with no independent large-instance comparison in this campaign. The vendor quality command passed. Formatting, strict core and C ABI Clippy, native Python CSR and IIS smoke tests, the Metal release build and the locked WGPU check passed. Only the Apple GPU was exercised.

## 4. Remaining work before a leadership claim

1. Measure general MILP primal and dual gap integrals and presolve provenance over held-out families. Replay transformations and verify more complete certificates. Compare across CPU counts and independent seeds.
2. Extend the job-shop matrix to all 332 cases and all four horizons through 600 seconds. Record touched operations and proof progress. Compare equal end-to-end routing budgets, retained route witnesses, cold and supplied cutoffs, pricing-state counts and alternative cuts.
3. Test sparse ordering reuse, refinement triggers and memory peaks on Netlib, CUTEst and PGLib-OPF. Add Ipopt, broader MiniZinc and Chuffed comparisons, MINLPLib, interval-boundary tests and commercial solvers where available.
4. Measure device-resident batches, transfer and recovery costs on additional hardware. Compare CUDA and vendor GPU optimizers. Test reproducible compiler profiles and sustained memory use. Local measurements cover neither CUDA execution nor commercial solvers.

These experiments implement parts of all ten workstreams. They leave the full [research program](54-result-integrity-and-frontier.md#3-a-research-program-derived-from-the-bottlenecks) open.
