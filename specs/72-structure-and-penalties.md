# How to keep a mathematical advantage when the input changes

**22 December 2026 · [Prior assessment](71-independent-assessment.md) · [Reproduction and raw results](transfer72/README.md)**

**Decision.** Keep the graph-based recognizers and the deadline fix. Use projected penalty pricing and local repair on supported models, with all incumbents checked against the original equations. Keep general MILP leadership an open question. Two specialist proofs now survive all tested permutations. The largest new primal improvement is sensitive to the presence of one redundant constraint.

## Experiment plan and TRIZ analysis

Start from what must be invariant. A row permutation changes neither the feasible set nor cost. An exact variable bijection preserves every feasible witness and objective. An ordering-sensitive recognition shortcut can still lose an entire proof. A valid lower bound must hold for every feasible assignment. A useful upper bound needs just one such assignment delivered on time. These asymmetries suggest different engineering choices.

| Conflict | TRIZ principle | Hypothesis and test | Outcome |
|---|---|---|---|
| Specialists are fast, while file layouts vary | 2, taking out. 24, intermediary | Separate positional assumptions from the proof. Infer roles in an incidence graph. Require the same optimal objective on 20 joint permutations for each of two families. | Passed all 40. |
| More inference creates more ways to accept a false proof | 10, preliminary action. 23, feedback | Validate every required coefficient before counting designs or intervals. Re-evaluate every lifted decision. Corrupt required links and check rejection. | Six synthetic corruptions rejected. Original-model replay passed. |
| Thorough propagation can consume the remaining budget | 1, segmentation. 11, beforehand cushioning | Make each trial transactional. Stop at a variable boundary and preserve the best completed answer. Measure both time and lost witnesses. | The isolated change lost the trento1 plan. Adding the projected model restored it. |
| Large penalties dominate search but make excess variables easy to eliminate | 22, turn harm into benefit. 28, mechanics substitution | Replace explicit excess decisions in the heuristic by a piecewise-linear energy. Use its slope limits to project dual prices. Evaluate both endpoints independently. | Large gain on trento1. Wider effectiveness remains unproved. |
| Local changes break feasibility | 5, merging. 15, dynamics | Search coupled exchanges starting from the smallest exposed constraint. Screen impossible supports cheaply, then verify coefficients. | A pair improved over single changes alone. |
| Redundant rows are expensive to process but can carry useful structure | 6, universality. 13, inversion | Test binary row supports as starting points. Remove a redundant row and repeat the solve to measure dependence. | The bound persisted. Much of the primal gain disappeared. |

The engineering priority was to repair both false negatives in structural recognition, then diagnose the largest cost and deadline outlier, then retest the full assessment panel. The development runs informed subsequent decisions. The timed solvers received no reference objective or peer output. These experiments measure transfer across representations of known problems.

## 1. Recovering mathematical structure

### Network survivability

In a network conserving each commodity, sum all flow balances on one side of a cut. Internal flows cancel. The surviving cross-section must carry the required directed load after any single failure. With uniform capacity C, a positive load D therefore requires at least 1 + ceil(D/C) installed links across the cut. The larger of the two directional loads sets the requirement. These conditions relax the complete model. Full enumeration establishes a lower bound, and a feasible routing of exactly that cost closes the proof.

The [new reader](../src/search/mip/construction/survivable.rs) recovers paid links from the objective, vertices from endpoint incidence, and groups of four arcs from disjointness inequalities. Capacity rows label primary arcs. Connected components through balance equations identify commodities. Signed incidence determines direction. The reader validates both balance systems and the failure gates for every ordered pair of distinct edges. It writes the witness through original column indices. It declines unsupported or inconsistent cases.

### Weighted intervals

For layer k and height counts hₜ, the least stock needed for a line is h₀ plus the sum of all positive jumps. A downward jump can terminate active intervals. An upward jump must start new ones. The same stock can be used on different lines. Taking the maximum across lines and respecting the weighted cell heights gives a small integer search.

The [new reader](../src/search/mip/construction/segments.rs) recovers layers from coefficient magnitudes. Signed difference equations give directed paths, and copy equations connect differences to their nonnegative positive parts. Every layer must follow the same path and account for every rise in its stock inequality. The reconstruction handles sign indicators separately. Extra restrictions can prevent a candidate from lifting. In that case the generic solver remains available. Repeated terms are rejected before any structural row is treated as a set.

### Results at two seconds

| Model | Original optimum | Frozen release, 20 joint permutations | New build | HiGHS | SCIP | New median CLI time |
|---|---:|---:|---:|---:|---:|---:|
| net12 | 214 | 0 | 20 | 0 | 0 | 36 ms |
| radiationm18-12-05 | 17,566 | 0 | 20 | 0 | 0 | 664 ms |

The center columns count reported optima. Across all layouts including the originals, row-only and column-only shuffles, the new build succeeded on **46/46**, the frozen release on **2/46**. These are two independent mathematical problems. Counting the 40 joint shuffles as 40 distinct models would exaggerate generalization. See [candidate](transfer72/edge.csv), [baseline](transfer72/base.csv), [HiGHS](transfer72/highs.csv) and [SCIP](transfer72/scip.csv). The [separate combinatorial checks](milp70/bounds.py) reproduced 214 and 17,566 on the originals. Equality of named matrices transfers these bounds to every permutation.

## 2. A budgeted repair strategy for expensive excess

The trento1 trace showed about 0.58 seconds to obtain a root bound in one baseline run and 6.54 seconds to return from a two-second request. Further instrumentation localized the long stall to the feasibility pump. Each rounding trial could scan the full matrix several times, thousands of times between deadline checks. A failed trial could also leave tightened bounds on other variables. The [pump](../src/search/mip.rs) now checks time within a round, skips propagated fixings and commits a scratch domain only after successful propagation. This is a cooperative deadline. One expensive kernel, startup or output can still run late.

### Eliminate a variable, retain its price

For a nonnegative continuous excess s with cost p > 0 and row Ax − s ≤ b, fixing x gives a minimum excess of max(Ax − b, 0) in the isolated row. For equality also require Ax ≥ b. This is the potential energy of a one-sided element with a capped restoring force. Its slope changes at the threshold. There is no need to model the slope as smooth.

The [penalty module](../src/search/mip/construction/penalty.rs) uses this representation to propose plans and dual prices. For the convention r = c − Aᵀy, the slack residual is p + y. That gives y ≥ −p. An upper inequality also needs y ≤ 0. The method alternates projected primal and dual updates with diagonal scaling based on absolute row and column coefficients. It periodically calls [outward-rounded bound evaluation](../src/search/lp.rs) on the full original matrix. Ignored rows get zero price. Heuristic elimination may omit side restrictions, so only original-space feasibility and full-objective checks can accept a plan.

The repair routine removes one or two columns and branches on the shortest uncovered row. A 64-bit mask can reject an incompatible final replacement quickly. Collisions cause extra work and cannot authorize a replacement. The search checks the actual residuals. A synthetic four-choice test compares prices and solutions to exhaustive enumeration at five penalty levels, including cases where no improving single replacement exists.

### Measured progression on trento1

| Development step | Two-second plan | Two-second bound | Ten-second plan | Ten-second bound |
|---|---:|---:|---:|---:|
| [Frozen release](transfer72/panel-base.csv) | 5,749,161,137 | 659,741 | 945,602,641 | 5,105,987 |
| [Deadline and rollback](transfer72/panel-deadline.csv) | — | 659,741 | — | 5,174,662 |
| [Projected pricing and greedy repair](transfer72/panel-p1.csv) | 105,507,159 | 5,162,653 | 105,496,459 | 5,179,164 |
| [Scaling, support starts and single exchanges](transfer72/panel-p2.csv) | 5,707,141 | 5,177,770 | 5,707,141 | 5,181,456 |
| [Paired exchanges](transfer72/panel-p3.csv) | 5,507,309 | 5,176,380 | 5,507,309 | 5,181,310 |
| [Mask filtering](transfer72/panel-p4.csv) | 5,507,309 | 5,176,380 | 5,507,309 | 5,181,333 |
| [Shared repair implementation](transfer72/panel-p5.csv) | 5,507,309 | 5,173,762 | 5,507,309 | 5,180,982 |
| [Same final binary, full campaign](transfer72/panel-edge.csv) | 5,507,309 | 5,176,998 | 5,507,309 | 5,181,325 |
| [HiGHS](transfer72/panel-highs.csv) | 3,286,470,665 | 0 | 5,487,330 | 5,182,759 |
| [SCIP](transfer72/panel-scip.csv) | — | 0 | 2,648,790,518 | 5,183,041 |

Numbers are rounded to units. Time and load varied, and some changes were bundled. The measurements give no clear speed advantage to the mask or the refactor. The full campaign reduced the ten-second plan cost by 99.42% relative to the matched baseline. The plan remains 6.12% above the 5,189,487 reference and 0.36% above HiGHS. The ten-second bound is 0.157% below the reference. Replaying [independent rational prices](assessment71/box.py) gave 5,182,758.848055604, a stronger floor than every reported EdgeSolver bound on this instance. This certifies those numerical inequalities under the independent reader's decimal interpretation. The solver received no external prices, cutoff or solution.

### A control that changes the interpretation

The solver tries the support of a binary-only row as a starting set. In trento1 one such row has 166 positive terms and lower bound −166. Every term is nonnegative. Deleting it leaves the feasible set unchanged. The [control](transfer72/control.py) checks this implication and verifies that the independent reader sees precisely the expected model after deletion.

| Ten-second plan | As supplied | Redundant row removed |
|---|---:|---:|
| Frozen release | 945,602,641 | 1,047,361,073 |
| New build | 5,507,309 | 135,576,214 |
| HiGHS | 5,487,330 | 5,487,330 |
| SCIP | 2,648,790,518 | 2,778,623,428 |

The new build retained the same 5,181,325 bound. The plan was about 24.6 times as expensive after deletion. The solver never reads an instance identifier, reference solution or saved price in this pathway. It still benefits enormously from information in the formulation. This distinguishes transfer across permutations from transfer across reformulations. The next primal experiment should construct multiple starting sets using fractional coverage and conflict information alone, with this row deliberately absent.

## 3. Whole-panel impact

The [assessment panel](assessment71/panel.csv) is now development data. Both builds and peers ran on all 12 models at two budgets. Smaller distances are better. Each distance is the absolute difference from the reference divided by max(1, absolute reference), capped at one and assigned one for missing results. This makes the trento1 gain visible but hides the difference between bad plans once they exceed the cap.

| Seconds | Solver | Feasible | Reported optimal | Finite bound | Mean primal distance | Mean dual distance |
|---:|---|---:|---:|---:|---:|---:|
| 2 | Frozen release | 6 | 0 | 12 | .7720 | .5904 |
| 2 | New build | 6 | 0 | 12 | .6959 | .5188 |
| 2 | HiGHS | 10 | 0 | 11 | .7082 | .5272 |
| 2 | SCIP | 8 | 0 | 8 | .6575 | .6810 |
| 10 | Frozen release | 6 | 0 | 12 | .7747 | .3912 |
| 10 | New build | 6 | 0 | 12 | .6965 | .3995 |
| 10 | HiGHS | 10 | 1 | 11 | .5217 | .3190 |
| 10 | SCIP | 9 | 0 | 11 | .6509 | .3384 |

At ten seconds the new build improved one shared incumbent, tied five and missed the same six as the baseline. It won one shared bound, tied seven and lost four. Against HiGHS it lost all five shared plans and ten shared bounds. Against SCIP it won four shared plans, tied one and lost one, and lost nine shared bounds. A better ten-second mean primal score here is almost entirely the effect of one model. The prior report's goals of reducing missing plans and mean ten-second dual distance remain unmet.

### Regression checks

I reran every observed loss and trento1 twice with the previous and current binaries launched side by side, reversing launch order. The [32 additional runs](transfer72/repeat.csv) use the same seed. They test sensitivity to elapsed time and system load.

| Case | Main comparison | Paired repeats |
|---|---|---|
| beasleyC3, 2 s | Bound 636 → 635 | Tie, then candidate ahead by 1 |
| uct-subprob, 2 s | Plan 351 → 359, bound 242 → 238.84 | Both metrics tied twice |
| rococoC11-011100, 10 s | Bound 12,480 → 12,348 | Candidate ahead by 138 and 133 |
| seymour, 10 s | Bound 405 → 402 | Tied twice |
| istanbul-no-cutoff, 10 s | Bound 45.62 → 43.82 | Tie, then candidate ahead by 2.13 |
| tbfp-network, 10 s | Bound 18.78 → 16.56 | Tie, then candidate behind by 0.39 |
| trento1, 2 and 10 s | Better plan and bound | Both improved at both horizons twice |

On trento1, elapsed time at two seconds went from 6.78 to 1.27 seconds in the main campaign. Both repeats returned in 1.25–1.32 seconds, compared with 6.70–7.76 for the older binary. A development run of the same candidate took 2.45 seconds. The time limit is still soft. None of the other changes is established as a systematic improvement or regression by two repeats. Keep tbfp-network on watch.

## 4. Evidence and next decisions

The [replay](transfer72/verify.py) checked 211 assignments from 292 calls. The [repeat verifier](transfer72/repeat.py) checked another 20 from 32 and the deletion control checked seven from eight. **All 238 returned assignments from 332 recorded calls passed.** Checks use the original variable names, HiGHS input with separate NumPy evaluation, and SCIP's original-model feasibility and objective checks. Bounds outside the independent arguments above received contradiction screens. External replication and general portable proofs remain open.

The final release test run passed 325 tests with three ignored. One timed routing test failed during the first release run and passed on rerun. Another missed its deadline in debug on both the frozen and current source, and passed in release. The [test record](transfer72/README.md#development-checks) includes the measured bounds. Formatting checks, Clippy with warnings denied and Python lint passed.

The experiment used one Apple M4 Max, one solver seed and two concurrent jobs per main batch. CLI timing includes process launch, import and output. HiGHS and SCIP timings cover the optimization call. Neither effective CPU use nor machine load was matched. The [reproduction guide](transfer72/README.md) records these limitations. There were no GPU or compiler changes. Sparse graph reconstruction and branch-heavy exchanges offer little contiguous parallel work. A reasonable GPU experiment would separately measure batched projected price updates with a resident matrix, charging synchronization and CPU validation to the same deadline.

| Next experiment | Acceptance criterion |
|---|---|
| Remove binary support hints before constructing starts. Compare fractional rounding, hard-row repair and restricted exact search. | Keep trento1 within 10% of the reference across deletion, permutation and renamed inputs. Reproduce gains on an unrelated generator. |
| Track best original-space prices across relaxation, presolve and crossover. Compare to the five independent box certificates. | Reduce average ten-second bound distance by at least 10% relative on a new family-held panel. Report the tail and every contradiction. |
| Publish checked incumbents before the hard deadline and instrument the longest uninterruptible operations. | Measure the last valid objective before expiry, peak memory and the 99th percentile overrun. Count missed answers. |
| External scheduling trial with multiple formulations and independent operators | Establish an advantage in verified one-second schedule quality across held-out families before making a leadership claim. |

The strongest demonstrated change is recovery of two mathematical proofs across all tested permutations. The strongest negative result is that a redundant row can still determine most of the gain in feasible cost. Both should guide the next release.
