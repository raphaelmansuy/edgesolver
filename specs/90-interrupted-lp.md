# Experiment 90 · Recovering MILP bounds after an LP interruption

[Replay instructions](transfer90/README.md) · [Release sources](transfer90/paired/lock.txt) · [Paired results](transfer90/paired/results.txt) · [Every loss](transfer90/paired/regressions.txt) · [Experimental reverse runs](transfer90/recheck.txt) · [Fixed pivots](transfer90/pivots.txt)

**Decision** — Keep the checkpoint and repair changes. The previous rentacar failure is fixed on the measured schedule. The remaining regressions and the narrow source of fresh dual gains prevent a general leadership claim.

## Final score

The [final comparison](transfer90/paired/runs.csv) has 57 matched trials across 19 models. Both missing counts as a tie. All 122 reported plans in the combined table passed independent checks. Kortral returned 48 plans versus 45 from its parent, with 57 finite dual bounds from each. The three additional plans all came from rentacar.

| Comparison with parent | Primal wins / ties / losses | Dual wins / ties / losses |
| --- | ---: | ---: |
| Eight fresh models, three seeds | 1 / 22 / 1 | 3 / 21 / 0 |
| Eleven controls, three seeds | 9 / 22 / 2 | 10 / 19 / 4 |
| All seed pairs | 10 / 44 / 3 | 13 / 40 / 4 |
| Model medians | 4 / 15 / 0 | 5 / 13 / 1 |

[Raw regressions](transfer90/paired/regressions.txt) remain on neos-4760493-puerua for the primal at seed zero, and on Test3 and blend2 for the primal at seed one and the dual at seeds one and two. The only weaker model median was Test3's lower bound, down from 2,672,669.024 to 2,672,535.059. The medians on dg012142 improved from 24,255,918 to 22,216,175 primal and 368,184 to 511,604 dual. On loopha13 the bound rose from 3.559 to 5.557. Neither Kortral build found a plan there.

On the fresh models the dual error fell from 0.6211 to 0.5877. Removing shiftreg2-7 leaves exactly the same 0.6569 error for both builds. Primal error stayed at 0.7663. On controls the primal error improvement disappears after removing rentacar. The evidence supports the specific recoveries. It does not show broad improvement in first feasible solutions.

### Fresh models against peers, seed zero

| Solver | Plans / 8 | Finite bounds / 8 | Optimal / 8 | Mean primal error | Mean dual error |
| --- | ---: | ---: | ---: | ---: | ---: |
| Kortral parent | 6 | 8 | 1 | 0.7663 | 0.6211 |
| Kortral | 6 | 8 | 1 | 0.7663 | 0.5877 |
| HiGHS | 4 | 5 | 1 | 0.7510 | 0.7128 |
| SCIP | 4 | 5 | 1 | 0.8750 | 0.8250 |

Coverage strongly affects these errors. Among common fresh plans HiGHS won twice and tied twice. On controls, HiGHS produced a stronger bound in nine of ten common comparisons and SCIP in seven of ten. The next priority is to strengthen the root relaxation while preserving work for a first plan. First isolate Test3 and blend2 under fixed cut and pivot counts. Then measure time to first plan and bound progress on a new family-held-out panel before changing defaults again.

[Timing sensitivity](transfer90/paired/sensitivity.txt) matters. Nine Kortral processes exceeded 2.2 seconds versus ten parent processes. Including driver time makes this 22 versus 21. Scoring all late entries as missing changes the totals to 9 / 46 / 2 primal and 13 / 40 / 4 dual. This is a diagnostic since the driver also spends time on verification. The recorded runs do not establish a hard two-second service guarantee.

## What survives a failed LP

For a minimization problem on a fixed box with row intervals, write
\(m(a,l,u)=\min_{l\le t\le u} at\).
For any row prices \(y\), the Lagrangian gives

\[
L(y)=c_0+\sum_i m(y_i,l^r_i,u^r_i)
          +\sum_j m(c_j-(A^T y)_j,l_j,u_j).
\]

This follows by substituting each feasible row activity in the objective and minimizing each term independently. A failed factorization changes what the solver knows about the current basis. It cannot invalidate an earlier lower bound on the same feasible set. Conversely, a child's bound cannot be applied to its siblings, and a fixed-integer completion is a primal heuristic.

The TRIZ principle of separation applies directly. Keep three pieces of state with different lifetimes.

- A recomputed, finite lower bound can survive a restart, a rejected pivot or removal of globally valid cuts. Take the maximum only for evidence valid on the same target domain.
- Keep the full iterate that is useful for continuation. Recompute reduced costs and the bound from the same multipliers before fixing variables. Pricing at the deadline can improve the scalar while making subsequent coordinate ascent worse.
- A broken or unfinished simplex basis contributes no reusable vertex, tableau cuts or feasibility claim. Crossover can retain the incoming point and account for the unsuccessful cleanup.

The LP code unscales prices, applies row signs and uses the original objective and node box. Directed rounding protects reduced-cost intervals. At an open endpoint, a sign crossing can invalidate a price. The checkpoint tries one slightly smaller price vector and reprices it. Dense and sparse simplex sample every 64 iterations, with primal simplex sampling in phase two. IPM samples completed iterates. Restarted PDHG checks current and averaged prices every 40 iterations and again on a partial epoch at the deadline. This preserves evaluated certificates. It does not search every possible multiplier or evaluate every simplex pivot. The GPU bridge applies the same rule to accepted device results, CPU polish and crossover. Device hardware throughput was outside this measurement.

## Isolating the rentacar failure

[The fixed-work harness](transfer90/pivots.sh) runs the same presolved continuous relaxation with three implementations and no wall deadline. Checkpointing with the old update interval recovers evidence on the exact failure path. Shorter update chains change the sequence of pivots.

| Pivot limit | Parent | Checkpoint with old interval | Release |
| ---: | ---: | ---: | ---: |
| 1,792 | 25,737,102 | 25,737,102 | 20,619,606 |
| 2,048 | No result | 27,355,184 | 26,389,244 |
| 4,096 | No result | 27,355,184 | 28,928,380 |

The failed refactor occurred at pivot 2,036. Limiting update chains to 128 on scaled bases with artificial bounds allowed completion at pivot 2,468. At smaller fixed budgets this pivot sequence is weaker. The lower bound is monotone in the certificates within a solve. Changing the pivot sequence or the wall budget does not guarantee dominance over another run.

The second TRIZ principle is reuse. When integers are sparse, the root basis is a resource for a short fixed-integer completion. The solver budgets at most 768 pivots for this attempt. A separately checked original-space move can also reduce a costly continuous variable through a short sequence of compensating moves. The dispatch uses matrix statistics, costs, bounds and integrality. It contains no MIPLIB names or known solutions.

A separate dual construction handles a single positive continuous objective term with an open upper endpoint. For any proposed threshold \(T\), derive outward upper bounds inside the sublevel set, then reprice there. Outside the sublevel set the objective exceeds \(T\). Only \(\min(T,L_T)\) is globally valid. This works even if the trial used to propose the threshold is infeasible. Four bounded trials search for a useful threshold. The conditional box stays local.

## How the comparison was conducted

Eight new MIPLIB models were selected by hash from four matrix size bands after excluding previous panel names. Four have a family name or prefix overlap. Eleven development models guard previous failures. No model name or reference objective enters solver dispatch. The new panel was held out for the first comparison. Later passes are follow-up tests on those same models.

The [first pass](transfer90/trial/results.txt) used rotating solver order. The [second pass](transfer90/middle/results.txt) and [allocation experiment](transfer90/results.txt) reran every candidate row and reused the other observations. Each of those two passes also repeated the targets and losses in reverse order. The [final paired runs](transfer90/paired/paired.csv) remeasured both Kortral builds on all 19 models and all three seeds, alternating order by model and seed. The 42 external observations were reused throughout. There are 156 + 57 + 44 + 57 + 56 + 114 = 484 solver calls across these schedules. Proof discovery, development probes and unit tests are separate.

The nominal limit was two seconds per call on macOS arm64, with the default Rust release CLI and a four-thread cap on HiGHS 1.16.1 and SCIP 10.0.2. Kortral seconds include process launch and parsing. Library seconds measure the optimize call. Driver wall time includes reading, checking and storing decisions. These are wall-limited comparisons with different overheads. The three seeds share a matrix and cannot be treated as independent model samples. Higher dual and lower primal are better. A missing value counts as a loss against any available value. Raw pair comparisons use relative tolerance 1e-6 and absolute tolerance 1e-6. The mean clipped error is absolute distance to the reference divided by the larger of one and absolute reference, capped at one with one for a missing result.

## Lessons from the discarded variants

1. The first build improved the short interrupted runs but lost 4,176,699 on the lower bound of ab69-40-100 on every seed. Restoring the first tie alone failed. At a partial PDHG epoch, keeping the improved scalar while continuing refinement from the last full checkpoint recovered the original bound of −13,479,694,141 on every seed.
2. The second build lost five primal and two dual comparisons on the 33 controls. In reverse order the rentacar plan was unchanged but its bound fell from 29.77 million to 29.18 million. This is why preserving evidence within a run cannot ensure equivalent output at each timed stop.
3. An experimental change raised the root time share from one quarter to one third on wide open models with only integer-priced columns. In the [original run](transfer90/regressions.txt) ger50_17_trans lost a plan on seed one. In [reverse order](transfer90/recheck.txt) it found a plan costing 12,930 versus the parent's 9,501. This structure does not qualify for continuous-cost repair. The final build removes the experimental time share. The same experiment showed timing sensitivity on tanglegram4, which did not qualify for that increase. Both observed primal losses there disappeared on reversal. No reversals replace original measurements.

## Independent evidence

The independent proofs cover **51 of 57** Kortral bounds. Test3 and blend2 are the six exceptions. Both have independent LP witnesses weaker than Kortral's MILP claims, so the peer results and reference comparisons on those models remain consistency checks. No bound from an external solver was supplied to Kortral.

- The point checker recomputes objective, row activity, column bounds and integrality from the HiGHS import and checks the decisions again in SCIP on the original model. The reported lower bounds must also be consistent with the catalog and all feasible plans. This screens for contradictions.
- [Rational prices](transfer90/paired/proof.txt) cover the three primary targets. For rentacar, another optimizer generated an 18-leaf binary split tree. Independent exact arithmetic prices every leaf using the original binary64 input. Even the weakest leaf gives 30,231,092.03738. This certifies the reported lower bounds without proving optimality. It is an offline result and was never fed to Kortral. The [MIPLIB reference](https://miplib.zib.de/instance_details_rentacar.html) is 30,356,760.98379315. Kortral and SCIP plans near 30,356,760.98415 agree at the stated tolerance.
- [Additional checks](transfer90/paired/additional.txt) use free-column prices, a rounded integer objective with a verified fixed contribution and edge-disjoint parity contradictions. For tanglegram4 each paid binary can resolve one relation between two other bits. A cycle whose required XORs sum to one modulo two needs a payment. The checker found 8,377 disjoint sets of such payments. Converting this independent check into a general solver separator and comparing its work cost is a promising next experiment.
- The [gt2 certificate](transfer90/capacity.txt) independently proves 21,166 from 21 possible count pairs for the largest truck class and an optimistic allowance of 1,242 for free capacity. It uses integer enumeration and exact arithmetic.
- The release suite ran with one test thread. All 391 enabled tests passed. Three existing benchmark campaigns were ignored. Clippy with warnings denied, Rust formatting, Python lint and patch checks passed. The optional GPU path compiled, and the shared point-selection and bound-retention logic was tested on CPU. No device throughput conclusion follows.

## Final rentacar comparison

All three Kortral incumbents matched the SCIP solution within tolerance. The parent returned no plan on any seed in the alternating-order comparison. The new solver still has an online proof gap. On seed zero the Kortral process used 2.244 seconds. The other two used 2.017 and 1.999 seconds.

| Solver | Plans | Median objective | Median lower bound | Median relative gap |
| --- | ---: | ---: | ---: | ---: |
| Kortral parent | 0/3 | — | −7,163,364,283 | — |
| Kortral paired | 3/3 | 30,356,760.984 | 29,476,622 | 2.90% |
| HiGHS | 3/3 | 30,356,760.984 | 29,673,896 | 2.25% |
| SCIP | 3/3 | 30,356,760.984 | 30,356,760.984 | 0% |

The Kortral lower bounds were 29,181,689, 29,476,622 and 29,724,437. HiGHS had the stronger bound twice. The gap to the separate offline proof is 0.414% of the incumbent. Reporting that number as a two-second solver result would mix two different budgets.
