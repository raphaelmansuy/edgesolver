# Experiment 89 · Deterministic MILP work allocation

**Decision** — The three original regressions improved on the primary schedule. Broader generalization remains unproven. The new build delivered the same total number of fresh plans as the parent, and worse mean dual error. Keep the performance claim limited to the tested structures.

[Reproduce](transfer89/README.md) · [Locked source](transfer89/lock.txt) · [Measurements](transfer89/runs.csv) · [Scores](transfer89/results.txt) · [Losses](transfer89/regressions.txt) · [Layouts](transfer89/layout.txt) · [Reverse order](transfer89/recheck.txt) · [Rational checks](transfer89/proof.txt)

## Design and implementation

For minimization, the incumbent gives an upper bound and the global relaxation gives a lower bound. An incumbent can also change pruning and the next restart. Spending extra time obtaining one witness can reduce the quality of the other. The design applies three TRIZ principles to that conflict.

1. **Segmentation.** [Work allocations](../src/search/mip/work.rs) come from the model dimensions and number of stored coefficients. The feasibility jump, root first-order solve, exchange searches, closure expansion, price sweeps, conditional propagation and cover searches each have a native unit of work. Success in one phase does not raise another phase's quota. Root first-order and jump counts retain the parent defaults. The two exchange strategies start at the same incumbent with separate visit caps. Their shared safety clock can still interrupt the second one.
2. **Separation in time.** [Cover pricing](../src/search/mip/construction/penalty.rs) takes a snapshot of the averaged relaxation at 16 epochs or the smaller allocated limit. Later dual progress cannot change that snapshot. Every eighth repair attempt can start from a common randomized threshold on that vector, preserving the order of fractional support. The projected start still has priority. Periodic two-column repairs let the search leave a local minimum. On the flow path the [tree](../src/search/mip.rs) stores the cancellation and continuous refit privately until the tree returns. The final point is still checked before publication.
3. **Taking out dependencies.** [Packing](../src/search/mip/prerequisites.rs) tries a profitable binary column and its transitive prerequisites as one transaction. A failed trial restores every capacity and selection, including on work exhaustion. A [separate dual computation](../src/search/mip/gate_bound.rs) exploits mutually exclusive continuous directions. No model names, benchmark references or peer solutions enter these decisions.

### Why the flow bound holds

Suppose a binary switch enforces nonnegative flows $v \le M b$ and $w \le N(1-b)$. For $v>0$, necessarily $w=0$. Orient any incident row to give $a v + d w + \sum_j q_j x_j \le h$ with $a>0$. Then an unconditional upper limit is

$$
U_v \leftarrow \min\left(U_v,\max\left(0, \frac{h-\sum_j \min(q_j l_j,q_j U_j)}{a}\right)\right).
$$

The zero covers the other branch. Every update starts from valid intervals, so induction permits any prefix of the propagation passes. A disjoint pair contributes at least $\min(0,c_v U_v,c_w U_w)$. A matching prevents repeated objective charges. All unmatched costs and the offset are included. The solver rounds residuals and divisions upward and the objective downward. It keeps this scalar separate from LP reduced costs and from domain fixing. The independent rational checker reconstructs pairs from rows and uses equality balances.

### What is deterministic

Fixed input dimensions determine work **limits**. The pricing guide is stable once its snapshot completes. With seed, input layout and complete quotas fixed, the targeted methods have deterministic traversal orders. Wall-clock cancellation remains active, including a fallback to the partial average if pricing stops before the snapshot. Parallel tree exploration, LP completion, early exits and elapsed time remain variable. Trace with `KORTRAL_TRACE_MIP=1`. For example the original packing model tried 16,516 closure edges out of 593,864. Cover pricing completed 8,704 iterations with a 4,096-iteration snapshot and a 223-attempt repair limit. Flow propagation completed 14 passes across 2,456 pairs.

## Regression gate

Medians over seeds 0, 1 and 2 at two nominal seconds. The historical column is experiment 87 from the [earlier reverse pass](transfer88/recheck.txt). The immediate parent is experiment 88, rerun in this comparison.

| Target | Historical | Parent | Candidate | Other candidate metric |
|---|---:|---:|---:|---:|
| ab69-40-100 primal ↓ | −8,357,529,002 | −8,223,428,802 | **−9,500,831,141** | Dual unchanged at −13,479,694,141 |
| biella1 primal ↓ | 3,428,116.35 | 3,378,295.55 | **3,343,638.89** | Dual rose from 3,059,450.44 to 3,059,691.00 |
| maxgasflow dual ↑ | −62,517,158.23 | −62,589,918.23 | **−53,404,233.90** | Primal unchanged at −33,354,545.55 |

Each target metric improved on all three paired seeds. All nine plans arrived within 2.2 seconds of driver time. On transportmoment the lower bound rose from −126.75 billion to −53.40 billion with the same plan. The two flow models share the same switch structure and represent one family of evidence.

Shuffling row declarations and column blocks separately yielded four target wins, a tie on the packing column permutation and one loss. On the biella1 column permutation the parent reached 3,345,492.23 versus 3,376,036.08. On the packing row permutation both builds weakened their lower bound to −38.35 billion. Fixed quotas alone cannot ensure invariance to the ordering of an equivalent model.

## Blind comparison

The locked [12-model panel](transfer89/panel.csv) has three models in each of four size bands. Nine pass the prior family screen. All solvers used seed zero and a nominal two seconds. Errors are capped relative distance from the catalog reference with a missing result scored as 100%. Reported optima exclude HiGHS native gap stops above 1e−6.

| Build | Plans | Reported optima | Finite duals | Mean primal error | Mean dual error |
|---|---:|---:|---:|---:|---:|
| Kortral 88 | 9 | 1 | 12 | 54.22% | 36.49% |
| Kortral 89 | 9 | 1 | 12 | 54.22% | 36.56% |
| HiGHS 1.16.1 | 7 | 1 | 8 | 50.00% | 48.71% |
| SCIP 10.0.2 | 8 | 4 | 10 | 54.22% | 47.33% |

Kortral had more finite bounds. On mutually finite comparisons it won, tied and lost 2/1/5 against HiGHS and 2/2/6 against SCIP. On rentacar both peers reached about 30.36 million while the two Kortral builds returned plans costing 2.85 billion. On vpphard only Kortral found a plan, with cost 133 versus a reference of 5. A capped score hides both magnitudes. At a 2.2-second driver cutoff Kortral 89, HiGHS and SCIP each delivered five plans and the parent six. Driver time includes parsing, verification and serialization. This is a coverage test at a nominal limit, without direct measurement of time to first discovery.

Across three seeds the two Kortral builds each produced 27 plans in 36 fresh calls. Mean primal error was 54.22% for both. Dual error worsened from 36.60% to 41.03%, with five wins, 24 ties and seven losses. Excluding rentacar leaves 38.82% versus 38.86%. Restricting to the nine models without detected overlap leaves 33.91% versus 39.81%. Seventeen calls per build exceeded 2.2 seconds of driver time. The development controls also had three primal losses at seed zero on nsrand-ipx, ger50_17_trans and dolom1. These results fail a broad no-regressions gate.

## Reverse pass, verification and next decision

Repeating all nine target pairs in the opposite execution order confirmed all nine improvements. The three candidate primal values for each of the two primal regressions and the three candidate flow bounds matched the primary schedule exactly. The reverse pass also repeated the 11 other model-seed pairs that incurred losses. The same metric still lost on dg012142 at seed two and rentacar at seed one. The original losses on the three other development controls disappeared or reversed. This selection deliberately overrepresents difficult runs.

The rentacar traces show incomplete relaxations ending at different iteration counts. The same candidate produced an initial lower bound of about 6.38 million after 1,407 LP iterations in a diagnostic run and a negative one after 2,432 in another. These were diagnostic traces at different time limits during compilation. They do not establish a speed difference. Having a fixed iteration ceiling does not preserve the best evidence seen during an unfinished LP. The next experiment should checkpoint certified lower bounds inside each LP method, maintain the maximum for the same relaxation, and test how frequently that changes the returned bound. Use another unseen panel and measure first-plan work and time separately.

* All 156 returned plans in 210 primary, permuted and reverse calls passed both original-model checks. Replaying the archives reproduced all three reports.
* Exact rational reconstruction covers all nine target dual claims and the transportmoment claim. The independent flow lower bound of −53,404,233.9003616 is slightly stronger than the outward-rounded value reported by Kortral. Separate LP witnesses cover the three seeds on eight fresh models, for 24 of 36 fresh claims. The LP witnesses were weaker than the reported bounds on blend2, cap6000 and Test3. No usable witness was obtained on stp3d. Consistency with feasible objectives does not prove those remaining bounds.
* The final iterator cleanup is recorded in [lint.patch](transfer89/lint.patch). The [final release retest](transfer89/smoke.txt) repeated all nine targeted values and independently checked nine further plans. The full comparison remains attached to the original measured binary.
* Release tests passed 385 cases with three ignored. Strict release Clippy across all targets, Rust formatting, Python lint and the final source hash checks passed.
