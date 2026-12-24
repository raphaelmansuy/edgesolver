# Experiment 88 · First feasibility and preservation of dual bounds

**Verdict.** Kortral found previously missing plans and recovered several named regressions. General MILP leadership remains unsupported. The main improvements come from two narrow effects. An accurate relaxation admits a discrete lift on one family of flow models. Repricing multiplies the strength of a very weak bound on one large model. Neither average gain survives excluding its strongest contributor on the new panel. The no-regressions criterion fails.

[Reproduction](transfer88/README.md) · [Initial runs](transfer88/runs.csv) · [Final retest](transfer88/final.txt) · [Raw losses](transfer88/regressions.txt) · [Reverse order](transfer88/recheck.txt) · [Independent bounds](transfer88/proof-final.txt)

## Plan and decisions

For a minimization model, a feasible assignment gives an upper bound U. A valid inequality on every possible assignment gives a lower bound L. Reducing U can make the solver prune or restart earlier. It can therefore change which dual prices are available at the deadline. This is a real conflict between two search objectives. The design separates the evidence needed to report a solution from the evidence used to choose tree nodes.

| First-principles observation | TRIZ principle | Implemented decision |
|---|---|---|
| A pair of continuous variables can represent one signed quantity | Inversion | Recover the original variables before rounding the discrete switch. Cancel the common part, then refit continuous variables with switches fixed. |
| A better point can redirect the search away from a stronger bound | Separation in time | Preserve the best-improvement exchange trajectory for branching. Store a superior eager exchange separately and merge it after the tree returns. |
| Useful dual information can outlive the rows or basis that produced it | Extraction | Keep an independent scalar root bound across early exits. Never use that scalar with unrelated reduced costs. Allow repricing when either matrix dimension reaches 5,000. |
| A profitable binary exchange may cross an infeasible intermediate state | Local quality | On small uniform-benefit signed unit systems, maintain changes in total violation under single flips. Add a variable, then trade membership until feasibility returns. Only a fully checked point is offered. |

[Search integration](../src/search/mip.rs) · [Continuous completion](../src/search/mip/trail.rs) · [Exchange policies](../src/search/mip/exchange.rs) · [Regression tests](../src/search/mip/oracles.rs)

### Why the first feasible plan changed

Consider v ≤ M b and w ≤ N (1 − b), with v,w nonnegative and b binary. If other rows depend on the difference d = v − w, replacing (v,w) with (max(d,0),max(−d,0)) preserves them. The new sign determines b. If other constraints depend on the sum, shared variables or a separate side condition, the proposal can fail. The code checks the full original model and its reduced projection. It then tries a short continuous reoptimization and retains the better feasible point.

Presolve merged many opposing columns on maxgasflow. Cancellation in reduced space detected 1,582 pairs and left a row violation of 5,000. On the original model it detected 2,456 pairs and lowered the trial residual below 10⁻⁹. The released candidate found a plan on all three two-second trials where the parent found none. A separate Boolean projection of signed counting rows produced no new feasible plans in development and was removed.

The first frozen build missed transportmoment. A standalone diagnostic on the continuous relaxation found a usable point at iteration 48, beyond a limit of 45. For models where every integer is a zero-cost binary controlling complementary bounds, the follow-up allows 64 barrier iterations and reserves two fifths of remaining time for the root. The full solver used 49 iterations in the diagnostic. The follow-up achieved −3,045,827,115.41 versus the [catalog reference](https://miplib.zib.de/instance_details_transportmoment.html) of −3,063,103,721.717. Its lower bound remained around −126.75 billion. A point within 0.57% of the reference still leaves a wide proof gap.

## What was measured

The parent was the exact experiment 87 release binary. The [panel](transfer88/panel.csv) was selected before measurements. The screen found nine new names. One has strong structural overlap with a development case. The experiment uses two nominal seconds, one machine, three seeds for Kortral and one for peers. References include best-known values. For a reported value z, error is min(1, |z − reference| / max(1, |reference|)). Missing values score one. Lower is better. This statistic saturates on severe losses, so consult the per-seed values too.

### New models at seed zero

| Solver | Feasible plans / 9 | Reported optima | Capped primal error | Capped dual error |
|---|---:|---:|---:|---:|
| Experiment 87 | 7 | 0 | 46.89% | 36.86% |
| Locked experiment 88 | 7 | 0 | 47.21% | 28.71% |
| HiGHS 1.16.1 | 8 | 2 | 51.12% | 33.34% |
| SCIP 10.0.2 | 7 | 1 | 57.73% | 55.02% |
| Follow-up after inspection | 8 | 0 | 35.86% | 28.81% |

The [blind comparison](transfer88/results.txt) is the defensible peer test. HiGHS beat the locked build on seven of nine dual bounds, tied one and lost one. A single severe loss on dolom1 can reverse a ranking by mean error. The follow-up used information from this panel. It is development evidence.

### Nine models across three seeds

| Build | Feasible plans / 27 | Primal error | Dual error |
|---|---:|---:|---:|
| Parent | 21 | 47.10% | 36.91% |
| Locked | 21 | 47.24% | 28.84% |
| Final follow-up | 24 | 36.11% | 28.79% |

Without transportmoment, final primal error is 40.56% versus 40.48% for the parent. Without msc98-ip, dual error is 30.22% versus 30.19%. On msc98-ip the lower bound rose from 1.86 million to 16.40 million. Neither Kortral build found a point. The final build returned 22 plans within 110% of driver time versus 19 for the parent. A fixed budget checks feasibility at a deadline. It does not measure the exact instant of first discovery.

## Regression accounting

* On ab69-40-100, final lower bounds reached −13.48 billion versus parent values between −3,361 billion and −935 billion. Primal objectives still regressed on two seeds.
* Core2536-691 improved from roughly 669–674 to 685–686 on the dual side. One seed lost eleven primal objective units. Air04 gained a stronger bound but still lacks a plan.
* The signed walk improved 2club200v15p5scn from −53, −32 and −41 to −69 on each seed, one unit from the reference. At 0.5 and 1 second it returned −61. Its two-second dual weakened by one unit on two seeds.
* Nsrand-ipx improved on two seeds and regressed on one. Ger50_17_trans improved on all three without losing its previously certified lower bound. Arki001 and ci-s4 still lack first plans.
* The [local replay](transfer88/kernel.txt) retained 11 wins and 61 ties versus the older best-improvement algorithm. In the [historical control](transfer88/history.txt) it retained the opm2-z10-s4 win and restored the old reblock115 result, giving one win and 62 ties. The portfolio can spend additional move evaluations and the replay has no clock limit.

The separate [reverse-order control](transfer88/recheck.txt) repeated all five models with losses on at least two seeds. Median primal quality remained worse on ab69-40-100 and biella1. The median maxgasflow dual stayed weaker, while plan coverage improved from one of three to three of three. The median 2club200v15p5scn dual improved in this control. Dolom1 had a tied median dual and a better median primal. These retests show sensitivity to available search time. All individual losses are retained in [the ledger](transfer88/regressions.txt).

## Verification and release decision

Across 132 primary calls, 69 follow-up calls and 30 reverse-order calls, all 172 returned plans passed the two independent readers. Replays check hashes, assignment bounds, integrality, original rows and objective reconstruction. The fixed-work historical replay is separate. Release tests passed 382 cases with three ignored benchmarks. Strict Clippy and formatting passed.

The [rational verifier](transfer88/prove.py) independently checks 40 reported dual values from the primary and follow-up schedules across six models. It reconstructs the Lagrangian using exact fractions of the imported binary64 values and independently generated prices. For 2club200v15p5scn, three binary splits and rounding on the integer objective give −119. Other certified lower bounds include 19,520,966.15 on msc98-ip, −11,558,979,156 on ab69-40-100 and 688.476034 on core2536-691. These certificates validate lower bounds only. Other dual results were checked for consistency with catalog and feasible values, without a full proof.

**Release decision.** Keep the changes under evaluation. The repeated primal losses on ab69-40-100 and biella1 and weaker maxgasflow dual rule out a regression-free claim. The next controlled experiment should log deterministic work at the first feasible plan and at each bound improvement. Preserve an equal work allocation for the parent branching path when scheduling a second exchange search. Require maintained plan coverage, no persistent losses on the controls, and gains after removing the largest contributing family on a newly frozen panel.
