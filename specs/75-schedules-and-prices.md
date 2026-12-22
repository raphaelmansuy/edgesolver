# Recovering the missing schedules and strengthening cover bounds

[Starting assessment](74-decision-reduction.md) · [Reproduction instructions](projection75/README.md) · [Candidate](projection75/edge.csv) · [Parent](projection75/base.csv) · [HiGHS](projection75/highs.csv) · [SCIP](projection75/scip.csv)

## Decision

All twelve development models returned checked feasible points at both requested budgets. The two new schedules account for the entire increase in coverage. The number of proven optima remains three. The most important remaining problem is the quality of the bounds and schedules on models where the reference solution is still far away.

| Ten-second result on the original panel | Parent 44ae10b | Candidate | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Incumbents | 10 | 12 | 10 | 9 |
| Finite dual bounds | 12 | 12 | 11 | 11 |
| Reported optima | 3 | 3 | 0 | 0 |
| Incumbents within 5% of reference | 6 | 7 | 3 | 0 |
| Bounds within 5% of reference | 7 | 7 | 4 | 4 |

At two seconds the incumbent counts were 10, 12, 9 and 7 respectively. The archived comparison counts each original once. It excludes the deleted row control, permutations and repeated runs. This is a development panel selected in earlier work. The experiments address its failures directly. They do not establish performance on unseen families.

## First principles and the TRIZ experiments

The starting questions were which choices must remain free, which interactions must be preserved and which computations must be repeated for a valid proof.

| Contradiction | TRIZ principle | Experiment | Failure criterion |
|---|---|---|---|
| Low-cost pricing needs a sparse working set, but a bound must cover every column | Separation in time | Short epochs over active columns with full matrix repricing | A bound above an independent rational witness or a lost incumbent |
| Thousands of ordering bits enforce a few scheduling decisions | Taking out and local quality | Minimize over private bits once for each local assignment | A reconstructed point fails any original row |
| The cheapest local choices conflict globally | Segmentation | Exhibit disjoint groups of unavoidable conflicts | Shared charges, or any zero-extra-cost combination in a claimed group |
| Simultaneous enrollment and timetable repair makes each change expensive | Preliminary action and feedback | Fix a feasible enrollment, project its products, then selectively reopen paid violations | No verified original-space point under the two-second setting |

The physical analogy behind the experiments is a system with fast local variables and slower collective coordinates. Minimizing over a private variable is exact when no other factor uses it. Freezing an interacting variable in a heuristic is reversible and carries no proof. This distinction determines which results can enter the lower bound. The new paths use the original matrix, with no filename tests or stored solutions.

### 1. Stabilize trento1 pricing

For a cover with excess variable s and cost p, eliminating s produces a hinge penalty p max(0, Ax − b). The multiplier for the corresponding upper inequality is bounded below by −p. For any admissible prices y, the sum of row endpoint contributions and the minima of each reduced-cost term (c − Aᵀy)ⱼ xⱼ over its original interval gives a lower bound. A column with zero activity today can have negative reduced cost tomorrow. Omitting that column from the bound can make the result invalid.

[The implementation](../src/search/mip/construction/penalty.rs) updates active columns for 256 iterations, then scans the full matrix. It keeps positive variables and a shrinking margin around zero reduced cost. Averaging prices over an epoch reduces oscillatory entry and exit. Larger initial primal steps switch to balanced steps after four epochs. An early prototype dropped too many columns and weakened the bound. Every accepted bound now uses all original columns. The time allowance also changed. On long requests pricing can use the part of the construction budget exceeding three seconds. On short requests it retains a quarter of that budget.

| [Fixed iterations](projection75/work.csv) | Parent bound | Candidate bound |
|---:|---:|---:|
| 1,024 | 5,170,253.69 | 5,178,514.91 |
| 4,096 | 5,179,935.32 | 5,180,661.49 |
| 16,384 | 5,181,721.13 | 5,181,906.91 |

The new kernel improved each checkpoint. Work per iteration differs. The final ten-second panel bound improved from 5,181,689.64 to 5,182,735.73. Removing the redundant row gave 5,182,665.97. Both original and deletion retained an incumbent of 5,387,959. Independent rational evaluation of earlier row prices proves a bound of 5,182,758.848055604. The remaining gap to the HiGHS bound was 23.12 on the original. SCIP reached 5,183,041.14. Further LP iteration alone has limited value if integer cuts are needed.

### 2. Project private switches in lectsched-5-obj

The [new method](../src/search/mip/construction/guards.rs) tightens singleton domains and groups the coordinates of affine time expressions. A switch used in two inequalities is eliminated jointly across both rows. For each fixed setting of the interacting coordinates, tabulate the cheapest feasible setting of its private switches. Any hard incompatibility remains forbidden in the final point. A finite penalty during local search lets a displaced task temporarily cross a conflict. Tabu tenure discourages reversing the same move immediately.

The original 21,805 columns reduce to 80 groups with 3,090 choices. The prototype built 4,114,452 pairs of choices, then retained only nonzero interactions for incremental moves. A dense array of 32-bit costs requires about 15.7 MiB before sparse indexing. This CPU path avoids evaluating the full MILP at every move. No hardware acceleration claim follows from this storage estimate.

The sum of independent minima is 15. Try to attain it by retaining only the cheapest choices and requiring zero-cost interactions. Removing an unsupported choice records which groups justify that removal. An empty domain proves that at least one extra integer unit must be paid within those groups. Remove the entire set before seeking another conflict, preventing double counting.

[Independent enumeration](projection75/lecture.py) verified four disjoint sets by checking 2,432, 690, 93 and 1 combinations of local minimizers. Every combination pays extra or is infeasible. This proves **19**. EdgeSolver returned **24**, matching the reference. Five objective units remain unproved. HiGHS and SCIP each returned a bound of 15 without a point. The three [permutations](projection75/shuffle.csv) returned 24 with bounds of 19, 18 and 17. The order of conflict discovery matters.

### 3. Decompose academictimetablesmall

The [two-stage constructor](../src/search/mip/construction/bundles.rs) recognizes occupancy indicators linked to selectors and alternative slots. First combine linked exact-one choices and repair capacity overloads. In the tested model this gives 85 enrollment tasks. With enrollment fixed, the 11,200 occupancy links supply resource usage for 49 event groups. Multi-slot meetings are placed together. Room, teacher and student conflicts share a residual capacity representation. The same displacement routine handles both levels.

An initial placement prototype reached 3,498 in one two-second experiment. Forbidding all expensive penalties and preassigning days off too early produced no point in another. The final method starts from a feasible assignment, targets a paid violation and protects high-cost choices already avoided. It allows some equal-cost penalties to move. Bound propagation restores auxiliary variables, and the original model checks every accepted assignment. This is a primal heuristic only.

The candidate reached **33 at two seconds and 24 at ten**. HiGHS reached 5,132 at ten seconds. SCIP returned no point. The reference is zero, so absolute cost is the useful metric. Permuted runs reached 2,086, 284 and 502. Finding a point transferred across the tested layouts. Quality varied substantially.

## Robustness and comparison with peers

[Ten pairs per allowance](projection75/repeat.csv) used randomized build order within each pair, one solve at a time. The candidate improved all 20 bounds and returned 5,387,959 every time. Two short parent calls returned much worse incumbents under load. The other 18 matched the candidate. The price changes resolve the earlier measured trento1 regression on these trials. We cannot identify the cause of the previous build-to-build difference from these observations.

| Requested seconds | Parent median bound | Candidate median bound | Median paired gain |
|---:|---:|---:|---:|
| 2 | 5,179,463.67 | 5,181,004.55 | 1,540.87 |
| 10 | 5,181,770.84 | 5,182,743.39 | 972.55 |

| Ten-second comparison | Better | Tied | Worse | Only candidate returned metric |
|---|---:|---:|---:|---:|
| Primal vs parent | 0 | 10 | 0 | 2 |
| Bound vs parent | 2 | 10 | 0 | 0 |
| Primal vs HiGHS | 7 | 0 | 3 | 2 |
| Bound vs HiGHS | 6 | 1 | 4 | 1 |
| Primal vs SCIP | 7 | 1 | 1 | 3 |
| Bound vs SCIP | 5 | 1 | 5 | 1 |

At two seconds the parent reached 514 on comp21-2idx and the candidate reached 619, a loss of 105. [Four more calls per build](projection75/short.csv) all returned 619. That loss did not reproduce consistently. At ten seconds both builds reached 619 against 121 for HiGHS. The bound of 2 against 42 is a larger practical problem than the small remaining LP difference on trento1.

The comparison used one seed and cooperative limits. The candidate CLI includes input and output, while peer timers start after model loading. The host was shared with other work. Two permuted lecture calls lasted about 2.40 seconds for a two-second request. No original candidate panel call exceeded its request by more than 10%. HiGHS reported one optimum in assessment 74 and none here. That variation is a reason to retain both sets of results and avoid ranking solvers by a single timed panel.

[Independent replay](projection75/verify75.py) checked 145 assignments from 164 calls with SCIP and a separate HiGHS-reader/NumPy matrix evaluation. It rechecked the three earlier optima, the new scheduling bounds and the trento1 lower bounds. Other time-limited dual values received consistency checks against feasible objectives. The Rust release suite passed 334 tests with three ignored. Formatting, Clippy with warnings denied and Ruff passed.

## What to do next

1. **Recover quality under reordered input.** Give the academic assignment phase a deterministic structural ordering and a portfolio of small perturbations. Cache the calendar and conflict incidences across repairs. Compare the current approach, caching alone, and caching with reordered choices on ten fresh permutations. Require a verified incumbent on every layout and reduce the worst two-second objective below 500 before expanding the neighborhood. Zero remains the target.
2. **Spend proof effort on the largest gaps.** For comp21-2idx, measure whether a small number of linked assignment changes can relieve several soft penalties at once. Test a relaxation over complete resource calendars and price its columns independently. Target a ten-second bound of 42 and primal of 121, then retest beasleyC3 and uct-subprob. Retain mzzv11 as a SCIP bound regression control. Neither metric may be traded against an invalid point.
3. **Close the five lecture units.** Generate overlapping conflict certificates and assign nonnegative weights so the total charge to any unary or pairwise term is at most one. A fractional packing can dominate the current greedy disjoint packing. Independently check every charged subproblem and round only after summing the verified bound. Compare certificate size and gain per millisecond.
4. **Validate generality and system cost.** Freeze a new family-disjoint panel and the binaries before inspecting outcomes. Report multiple seeds, original and permuted inputs, matched thread budgets, wall and solver times, missed deadlines and gap integrals. Profile the dense compatibility-table build separately from sparse local moves. Test batched GPU table evaluation only if measured transfer, launch, compaction and reconstruction costs leave an end-to-end benefit over the CPU implementation. Reject any release with a false proof, a missing incumbent on the existing panel or an unexplained repeatable regression.
