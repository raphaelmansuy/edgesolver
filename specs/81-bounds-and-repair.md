# 81 · What survives a change of LP method?

[Previous report](80-projection-and-transfer.md) · [Reproduction](transfer81/README.md) · [Three builds](transfer81/paired.txt) · [Peers](transfer81/summary.txt) · [Independent calculations](transfer81/proofs.txt) · [Feasibility experiment](transfer81/diagnosis.csv)

**Decision. Keep two general bound improvements. Prioritize coordinated integer repair next.** The previous report found four new optima in development and no increase in feasible coverage on eight additional families. HiGHS won all six comparable dual bounds there. This experiment changes how EdgeSolver uses LP information across problem classes. No production code reads names, reference costs, solver results or benchmark files.

## Plan and outcomes

1. Freeze eight further families and keep them out of development. Test whether an LP result loses information when EdgeSolver changes algorithms. Reproduce the failure with fixed work, then compare the parent, a retention build and the final release.
2. Strengthen the generic relaxation where independent box minimizers cannot coexist. Test the proof on signed small models by enumeration and replay two large witnesses from original data.
3. Measure transfer, expose losses, retest in reverse order and investigate the remaining failure with an independent LP oracle. Treat this last step as exploration after the freeze. Any future algorithm informed by these eight needs a different test set.

### TRIZ and first principles

| Tension | Technique | Implementation or falsifiable prediction |
|---|---|---|
| A well-centered point can price rows accurately while a vertex gives better branching information. | Separate functions | Keep the vertex and basis for search. Carry the best scalar lower bound across the handoff. |
| An interrupted algorithm can have a useful dual before finding a feasible primal. | Use an existing resource | Credit its finite certificate and work even when another algorithm supplies the final status. |
| Independent minimization is cheap but may spend the same capacity many times. | Segmentation and inversion | Prove pairs of preferred endpoints mutually exclusive. Bound the saving available in each disjoint clique. |
| Rounding locally attractive variables breaks collective balance. | Local quality and feedback | First free fractional variables together. Then also release integral variables incident to violated rows. Measure how often each restriction still excludes every solution. |

## 1. Retain certificates across LP methods

For minimization, write the rows as a ≤ Ax ≤ b and the variable box as l ≤ x ≤ u. For any y, with r = c − Aᵀy, weak duality gives

    D(y) = c₀ + Σᵢ min(aᵢ yᵢ, bᵢ yᵢ) + Σⱼ min(lⱼ rⱼ, uⱼ rⱼ) ≤ optimum.

A zero multiplier contributes zero even at an infinite endpoint. An adverse residual sign in an unbounded direction gives no finite box certificate. A good primal point and a small numerical residual therefore do not guarantee a useful lower bound. If two certificates apply to the same feasible set, their maximum remains valid. A bound also survives restriction to a smaller box.

The [dispatcher](../src/search/mip.rs) now keeps [a local history](../src/search/mip/relaxation.rs) through simplex, interior point, crossover and first-order fallback. It removes an identical second interior-point attempt. The final method owns status, solution, basis and multipliers. The historical bound cannot establish reduced-cost fixing with the final multipliers. That operation prices its own y separately. Counts add reported work across returned solutions, excluding failed attempts that return no result. The invariant is local to a dispatch. Wall-time monotonicity across separate searches remains unguaranteed.

On sct2, the interior-point algorithm took 27 iterations and certified −231.117649155454. After 2,342 crossover iterations the vertex cost was −231.116963819377, yet the conservative certificate had fallen to −493.1471148. The reduced LP had 139 infinite box endpoints. The new dispatch recovers the vertex and retains the stronger certificate. Independent HiGHS solved the same relaxation at −231.116963819467. On thor50dday, stopping after exactly 15 interior-point iterations certified 4,000.688341 against a relaxation optimum of 4,174.489796. [Exact rational replay](transfer81/proof81.py) evaluates both multiplier vectors directly, with no scaling adjustment. This checks the reduced LPs. It leaves correctness of presolve as a separate question.

## 2. Price incompatible choices together

For a binary variable, the outward lower endpoint q of its reduced-cost interval satisfies qx ≤ rx for x in {0,1}. Its preferred value is one for q < 0 and zero for q > 0. Taking that value saves |q| relative to the opposite endpoint. A row can be written d·x ≤ h by choosing its upper side or negating its lower side. Minimize every term over the box. For a pair whose preferred endpoints each increase that minimum, add both increases. If even the downward-rounded result exceeds h, the two preferences cannot be realized together.

The [implementation](../src/search/mip/conflict_price.rs) uses bitset intersections to partition a subset of preferences into disjoint cliques. At most one saving per clique can be collected. Keep the largest saving available and charge the opposite endpoint for the others **inside the lower-bound calculation only**. This computes a lower estimator for the group even when the actual best member differs. No search variable is fixed. At zero prices it strengthens the plain objective box. At root prices it strengthens the Lagrangian. One can take the maximum of these bounds, but adding them would double-count savings.

The adjacency matrix is limited to 8 MiB. A scan considers at most 8,192 prioritized endpoints, rows of width up to 64 and a pair-work limit of two million. A missed edge weakens the estimate. The bound never requires that the graph be complete. For continuous slack, the proof uses its most favorable contribution. The tests cover signed literals, finite and infinite slack, expiry and 512 generated seven-bit systems with arbitrary valid row prices, checking every feasible assignment whenever a clique bound is produced.

[Independent checks](transfer81/proofs.txt) substituted both preferred endpoints into the original MPS rows using a separate parser and exact rationals. On sorrell3, 47 disjoint cliques covered 1,021 variables and required 14,864 verified edges. The three remaining variables stayed independent. On satellites2-60-fs, 30 cliques covered 520 variables with 5,290 verified edges. The resulting bounds are −50 and −31. Ordering affects the greedy partition. The three joint permutations of sorrell3 returned −50, −50 and −52.

## 3. What the measurements establish

The three benchmark batches include 597 calls and 453 saved feasible assignments across all solvers and builds. Each returned point passed original-space SCIP feasibility and separate matrix and objective checks. The general dual check compares reported values against known feasible objectives. It can expose contradictions but cannot prove arbitrary tree bounds. The two rational LP checks and two clique proofs above provide stronger independent evidence for specific mechanisms. The full release suite passed 354 tests with three ignored.

[Rotating trials](transfer81/paired.csv) use a nominal two seconds per model, seed zero and two workers. The final build adds conflict pricing and carries a previous bound through dense box tightening. Mean errors use absolute distance to the catalog reference divided by max(1, |reference|), clipped to one with missing results charged one.

| 56 models | Feasible | Optimal | Finite dual | Mean primal error | Mean dual error |
|---|---:|---:|---:|---:|---:|
| Parent b88cd1f | 45 | 14 | 56 | 0.3849 | 0.2903 |
| Retention | 44 | 14 | 56 | 0.4007 | 0.2844 |
| Final | 44 | 14 | 56 | 0.3836 | 0.2775 |

The final build won 12 dual comparisons, tied 42 and lost two against the parent. Primal results were two wins, 39 ties and three losses where both found a point. Only the parent found a point on leo2. Eleven models lacked points from both. Just 15 of 56 calls per build finished within two seconds including process overhead. These results measure nominal limits. They cannot support a hard-deadline claim.

| Model and nominal seconds | Parent lower | Retention lower | Final lower | Interpretation |
|---|---:|---:|---:|---|
| sct2, 10 | −483.636 | −231.118 | −231.118 | Crossover preserved the earlier bound. |
| thor50dday, 2 | 0 | 4,039 | 3,495 | Progress before interruption depends on timing. All three reached 4,175 at ten seconds. |
| dano3_3, 2 | 288.50 | 362.19 | 362.19 | Retention improved the bound on a previous family. |
| sorrell3, 2 | −510 | −510 | −50 | Conflict proof |
| satellites2-60-fs, 2 | −100 | −100 | −31 | Conflict proof |
| momentum1, 2 | 74,264.66 | 74,135.93 | 73,985.74 | Loss |
| exp-1-500-5-5, 2 | 62,788.11 | 62,701.38 | 62,687.69 | Loss on a fresh family |

The [initial comparison](transfer81/summary.txt) also matters. Candidate execution overlapped release test compilation. That run had seven dual wins, 40 ties and nine losses to the parent, with a worse mean clipped error of 0.2975 versus 0.2896. In particular fiball fell to 5 from 137.07. All three builds recovered 137.07 in the rotating run after compilation. These trials show sensitivity to load. Neither trial establishes a stable average speed advantage.

In the initial comparison EdgeSolver, HiGHS and SCIP respectively found 44, 33 and 27 points on 56 models. This aggregate includes 48 previously used models. On the eight fresh families, counts were **2, 3 and 4** and optimal counts were **0, 0 and 2**. HiGHS beat EdgeSolver on five common dual bounds and tied two, with one missing HiGHS bound. SCIP won four, tied two and lost one, also missing one. HiGHS won every comparable dual on the nine development models at ten seconds. Strong results on earlier families do not establish general leadership.

### Regressions and decision risk

[Serial repeats](transfer81/repeat.csv) cover all 16 models with a two-second seed-zero loss to the parent in either comparison. Each build ran twice, once first and once second. On momentum1 all four bounds matched at 74,333.56. On exp-1-500-5-5 the final build tied once and lost once. On leo2 the candidate alone found a point in both repeats, reversing the rotating result. On cost266-UUE the parent twice returned 30,499,561.46. The candidate returned 30,509,985.20 once and missed once. On blp-ic98 the incumbent winner changed with the order. The evidence warrants tracking these risks. Two repetitions cannot establish a causal timing explanation.

The new bound is also a poor predictor of the first feasible point. On sct2 the ten-second rotating run improved the lower bound by 252.52 while worsening the incumbent from −180.27 to −170.87. Under three row and column permutations the candidate's two-second incumbents ranged from −212.79 to −193.31, all better than the original-order result. Variability of this size calls for work-based traces and permutation controls alongside wall time.

## 4. Why stronger LPs alone did not transfer

The [post-freeze experiment](transfer81/diagnose81.py) independently solved each fresh continuous relaxation with HiGHS. All eight LPs reached optimality. Their solutions contained 134 to 1,397 fractional integer variables. Rounding to the nearest integer violated 27 to 672 rows. Even with every continuous variable free to readjust, **all eight fixed-integer models were infeasible**.

In mechanical equilibrium, a local displacement must respect every coupled constraint. The relevant mathematical object here is the null space of the equality matrix E. Moving from a feasible fractional point by d requires Ed = 0. A discrete move that restores one row can disturb every adjacent row. The experiment separated three increasingly permissive ways of restoring balance.

| Allowed moves after solving the LP | Feasible | Restricted model infeasible | No answer |
|---|---:|---:|---:|
| Continuous variables alone | 0 | 8 | 0 |
| Also change integers fractional at the LP point | 3 | 5 | 0 |
| Also release all integers in rows violated by rounding | 4 | 3 | 1 |

The latter two runs each received an extra two seconds per restricted MILP after the LP solve. SCIP and a separate matrix evaluator checked the resulting points. The wider set produced 69 on nursesched-sprint02 against reference 58. On exp-1-500-5-5, moving 134 fractional integers sufficed for 65,916 against 65,887. On germanrr the wider rule released all 10,359 previously fixed integers and timed out. On peg-solitaire-a3 and decomp2 the continuous optimum already equaled the catalog optimum, yet even the expanded restrictions were infeasible. A zero objective gap for the relaxation leaves a genuine search problem.

These are oracle experiments. They received more time, used a different engine and informed the next design. They do not count as EdgeSolver incumbents or competitive wins.

## Next experiment and rejection criteria

1. **Separate proof progress from time to first feasible point.** Record the first accepted point and the best bound after fixed pivot and matrix-product counts. Time parsing, presolve, LP work, repair and teardown separately. Include process-level deadlines. Reject a speed claim that depends on work after the limit.
2. **Make restrictions reversible.** Start a bounded repair with fractional integers free. When a restricted LP is infeasible, use a checked Farkas ray to rank fixed endpoints by how much relaxing them could reduce the contradiction. Release a small batch, then reoptimize. A restricted-domain contradiction can guide release but can never prune the unrestricted model. For an integer-only dead end, use propagation explanations or restart with a different LP basis.
3. **Spend work on coupled moves.** Reuse sparse row incidence for incremental residual updates. Generate short integer moves preserving tight equalities and compare them with unrestricted neighborhood expansion at equal work. Track bytes touched and verified recoveries per second before considering GPU batching. No GPU speed claim follows from the current CPU measurements.
4. **Test transfer again.** Use families unseen by this experiment. Rotate all builds, include shifted signs and permutations, compare against both peers, and keep primal misses in the denominator. Promote repair only if fresh-family feasible coverage increases without losing a validated optimum, degrading median dual error or increasing deadline misses.
