# 82 · Recovering feasible integer points without losing the proof

[Previous report](81-bounds-and-repair.md) · [Reproduction](transfer82/README.md) · [Main comparison](transfer82/summary.txt) · [Ablation](transfer82/paired.txt) · [Exact checks](transfer82/proofs.txt) · [Serial repeats](transfer82/retests.txt) · [Hard deadlines](transfer82/strict.txt)

**Feasible coverage rose from 47 to 53 of 64, with a new independently verified optimum on decomp2.** On seven untouched families the solver gained one point and lost five dual comparisons. This iteration passes the primal coverage test and fails the previous report's median dual error criterion. The changes are wired on this experimental branch. I would hold broad release pending a better allocation of work between repair and proof.

## Experiment design

Experiment 81 solved eight continuous relaxations independently. Rounding their integer decisions made all eight infeasible even after reoptimizing the continuous variables. Freeing fractional variables together recovered three points. Expanding along violated constraints recovered four. The hypothesis here was that a cheap reversible search could capture much of that benefit inside the native solver's regular budget.

1. Freeze another eight families using the history at d6d7f01. Use the last eight as development and the previous 48 as regression controls.
2. Share row propagation with the main solver. Add reversible decisions and continuous completion. Measure that stage before adding a search for a point attaining the objective floor.
3. Compare against the parent, HiGHS and SCIP. Check candidate assignments, compare additional seeds and permutations, and retest every observed parent loss.
4. Investigate the parent timeout on app1-2. Reserve this instance for diagnosis and report the other seven separately. Benchmark the dense-column change against exhaustive scoring on a generated problem with a known answer.

The [frozen panel](transfer82/panel.csv) contains the six remaining unused family prefixes under the old size ceiling and two from the next size band. Names, reference values, saved witnesses and external solvers are absent from the production algorithms.

## First principles and TRIZ

| Conflict | Approach | Consequence |
|---|---|---|
| Rounding is cheap. A single discrete displacement can violate many equalities. | Local quality and feedback | Propagate consequences on the incident rows and reverse them together if contradicted. |
| An LP can correct a continuous variable accurately. Repeating that solve after each decision is expensive. | Separation in time | Use intervals during the dive. Solve remaining continuous recourse only at a leaf. |
| A feasible incumbent can stop repair far above a proven lower bound. | Inversion | Start with the choices required to attain the bound. Search the degrees of freedom that remain. |
| A dense variable has thousands of candidate steps. Each full rescore visits thousands of rows. | Change of representation | Integrate changes in slope instead of evaluating every position separately. |

### Reversible propagation

For a row a·x ≤ b, let mⱼ be the smaller contribution of its two domain endpoints. A necessary condition for xₖ is

    aₖ xₖ ≤ b − Σⱼ≠ₖ mⱼ.

A negative coefficient reverses the resulting inequality. Integer bounds round inward. The [shared implementation](../src/search/mip.rs) tracks infinite contributions explicitly. The lower row side follows the same argument. For an equality system E, a displacement d between two feasible points must obey Ed = 0. This is the same compatibility condition that constrains displacements of a mechanical system. Acting on one coordinate changes the residual of every incident equation. A complete correction can require a chain of coupled changes.

The [repair search](../src/search/mip/trail.rs) logs each previous interval and enqueues affected rows once. Trying integer k leaves two disjoint alternatives below and above k. A contradiction restores the earlier intervals in reverse order. Cost order and small same-sign demand equalities give complementary priorities. Fractional LP support and seeded perturbations break ties. The mixed pass biases rounding upward to leave capacity available. This is heuristic and depends on variable orientation.

Rows wider than 512 entries are deferred during incremental propagation to avoid repeatedly scanning a dense objective equation. Every candidate must still satisfy the complete model. Presolve removes fixed columns before the remaining continuous solve. Restricted-domain results supply primal points only. A failed repair can discard the local attempt, never a global node. The heuristic stops after 128 failed alternatives per dive, with time checks and a maximum allocation of 300 ms for the principal repair. These checks cannot preempt a running presolve.

### Reaching a certified objective floor

For a minimization problem over a box, choose the lower endpoint for a positive cost and the upper endpoint for a negative cost. The cost above that floor is a sum of nonnegative terms. Matching the floor requires every term to vanish. When the root bound matches this floor on a pure integer model, a separate bounded pass fixes priced endpoints and searches among the zero-cost columns. The normal primal and gap checks decide optimality.

On decomp2 the original model has 16 columns of cost −10 with upper bound one, 3,315 nonnegative unit-cost columns and zero-cost auxiliaries. The floor is −160. [Independent replay](transfer82/proof82.py) read the original model through HiGHS, evaluated every original row using integer arithmetic and proved the objective floor with rational arithmetic. All seven candidate runs reached it, including three joint row and column permutations. The original two-second parent incumbent was −67. In the [rotating comparison](transfer82/paired.csv) reversible search alone still returned −67. Adding the objective pass closed the gap.

### A dense column and a one-dimensional convex problem

The parent exceeded the 32-second external cutoff on app1-2 with a two-second internal limit. A pre-sweep run reproduced the stall. All 801 samples from a one-second CPU profile were inside feasibility jump. A variable occurred in 13,295 rows. For a proposed displacement t the weighted local objective is

    φ(t) = α cⱼ t + Σᵢ wᵢ dist(sᵢ + aᵢⱼ t, [lᵢ,uᵢ]).

The distance from a point to an interval is convex. Its derivative jumps by wᵢ |aᵢⱼ| at each finite endpoint, twice at an equality. The [sweep](../src/search/mip/jump.rs) sorts events and locates a sign change. It includes the neighboring integers, feasible interval ends and box boundaries. The usual acceptance test scores the shortlist. A column sampled repeatedly within a step is evaluated once. High-degree models check the deadline every step.

For degree d the expensive scoring path changes from quadratic to O(d log d). [Five-repetition medians](transfer82/sweep.csv) for the generated absolute-deviation test at degree 13,295 were 174.25 ms for enumeration and 0.151 ms for the sweep. Both found the analytic minimum of 44,189,256. That speed ratio concerns one column only. The complete solver returned a bound of −266 on app1-2 in 2.137 CLI seconds without an incumbent. It still exceeded two seconds.

## Measurements

Nominal two seconds, seed zero, original order. All figures below come from the [candidate](transfer82/edge.csv) and [parent and peers](transfer82/peers.csv). Mean errors use |value − reference| / max(1, |reference|) clipped to one, charging one for missing results.

| 64 models | Feasible | Optimal | Finite dual | Mean primal error | Mean dual error |
|---|---:|---:|---:|---:|---:|
| Parent | 47 | 14 | 63 | 0.4539 | 0.3287 |
| EdgeSolver | 53 | 15 | 64 | 0.3885 | 0.3347 |
| HiGHS | 35 | 1 | 52 | 0.7122 | 0.5068 |
| SCIP | 32 | 2 | 45 | 0.7723 | 0.6162 |

The historical panel contains many families used in earlier development. It overstates transfer. The parent and candidate ran in separate batches, and timing changes can affect results. Of 47 comparable incumbents the candidate won six, tied 36 and lost five. Six additional points were candidate-only. Of 63 comparable bounds the candidate won three, tied 43 and lost 17. Only 16 of 64 candidate calls finished inside two seconds of wall time including overhead.

| Model | Parent incumbent | Candidate | Independent result |
|---|---:|---:|---|
| mcsched | — | 236,665 | Same cost with integers fixed |
| exp-1-500-5-5 | 102,630 | 85,559.999671 | 85,560 after exact integer fixing |
| decomp2 | −67 | −160 | Exact optimum |
| nursesched-sprint02 | — | 96 | Exact integer check |
| uccase9 | — | 28,571.344793 | Same cost after continuous optimization |
| rococoB10-011000 | — | 59,549 | Exact integer check |
| traininstance2 | — | 81,520 | Same cost with integers fixed |
| sing44 | — | 352,516,842.46 | Same cost with integers fixed |

The reported exp-1-500-5-5 point has a maximum violation near 1e−7. Across its seven runs the largest increase after fixing exact integers was about 0.00132. Use the [reoptimized costs](transfer82/proofs.txt) for strict comparisons. The new sing44 point is very expensive. Finding a point and approaching the optimum remain separate goals.

### Generalization and regressions

| Cohort | Parent feasible | EdgeSolver | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Prior eight development families | 2 | 5 | 3 | 4 |
| All eight newly selected families | 3 | 4 | 5 | 6 |
| Seven untouched families | 3 | 4 | 5 | 6 |

On the untouched seven, the additional point was rococoB10-011000. Its cost exceeded twice the catalog reference, so the clipped primal error stayed at 0.7375. Median clipped dual error worsened from 0.6735 to 0.6917. Two bounds tied the parent and five were weaker. At ten seconds on the development panel the candidate still lacked points on roll3000, peg-solitaire-a3 and germanrr. Only one of the three permutations of nursesched-sprint02 produced an incumbent.

The [four-stage comparison](transfer82/paired.txt) found 3, 4, 5 and 5 development points respectively with parent, repair, objective pass and final build. The parent itself varied on mcsched. On nursesched-sprint02 a later stage found points even though the objective pass did not close its gap. Timing can affect feasibility, so the stage counts alone cannot attribute every gain to the added code.

[Serial AB and BA retests](transfer82/retests.txt) covered all 21 models showing a primary loss on either metric. The candidate median dual was worse on ten, tied on six and better on five. Examples of median deterioration include momentum1 from 74,180.22 to 68,111.26 and fast0507 from 66 to 52. On drayage-25-23 the median primal cost rose from 332,629.13 to 377,138.62. These losses remain unresolved.

[Hard-deadline checks](transfer82/strict.txt) selected the six primary coverage gains plus decomp2. With three seeds per model, 1.65 internal seconds and a two-second process cutoff, the candidate returned 19 of 21 points including three optima. The parent returned four points and no optima. The candidate missed sing44 twice. This is a repeatability check on selected improvements. It cannot estimate the success rate on arbitrary unseen models.

### Verification and decision

The four campaigns contain 534 calls and 328 saved feasible assignments. Every assignment passed original-space SCIP checks and a separate HiGHS matrix evaluation. Input hashes, permutation signatures, reference comparisons, saved archives and the earlier experiment's proof probe were replayed. A bound below a known feasible cost is a consistency check. Only decomp2 receives a new independent optimality proof here. The release suite passed 360 tests, with three ignored. Tests include 128 signed seven-bit systems checked by enumeration, 128 weighted breakpoint comparisons, rollback after a cascading contradiction, general integers, deadline expiry and deferred rows.

**Next decision.** Keep the primal mechanisms available for further trials. Before promoting the default schedule, compare fixed-work root traces with repair disabled, limited to the first successful pass, and charged to the existing dive budget. Measure first verified incumbent, bound at equal matrix work, and end-to-end deadline misses. For remaining infeasible restrictions, rank reversible releases by conflict involvement, then test whether a Farkas-guided release improves on that baseline. Use fresh families for the next selection. The seven measured here now belong to development history.
