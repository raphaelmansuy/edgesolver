# Experiment 93 — integer cuts, feasible circulations and short deadlines

## What changed

The [previous panel](92-first-feasible.md) exposed a lower-bound loss on neos-820879, from 25,007 to 24,995. A separate repeat of the parent yielded 24,991. The variation matters because the tree can stop at different nodes. This experiment asks whether a stronger root can clear 25,007 before depending on tree depth, whether the solver can find a feasible circulation, and whether the five previous two-second misses can be removed.

### Scaling and integer rounding

Scaling helps the numerical solve but changes the integer lattice. The previous sparse dual simplex skipped tableau cuts on a scaled basis. Applying TRIZ separation by function, the [new separator](../src/search/sparse_simplex/integer.rs) uses that basis only to suggest row multipliers. All actual inequalities come from unscaled rows of the active binary formulation.

For a positive weight choose a finite upper side. For a negative weight choose a finite lower side. Skip a candidate if a selected side or coefficient fails the integer or magnitude check. Quantize with denominator D = 262,144. The weighted sum is a valid integer inequality with signed coefficients. Substitute 1 − x for columns whose relaxation values exceed one half. Divide both sides by D and round each coefficient and the right hand side toward negative infinity, then undo the substitutions. This is valid because every transformed variable is a nonnegative integer. Floating-point errors in the proposed weights may weaken the result. They cannot make an invalid combination pass these checks. This argument concerns the cut derivation. The LP solver, presolve and tree still use floating point.

The work limit is 96 candidate basic rows in both orientations. On wide binary systems the [root policy](../src/search/mip.rs) keeps the warm basis through small positive gains and allocates up to three fifths of remaining time to the root if there is no checked plan. In a traced development solve the sequence of rounded bounds was 24,875 → 24,944 → 24,990 → 25,015 → 25,023 → 25,025. The third round alone cleared the historical threshold.

### Feasible flow and pair packing

* A single flipped arc can break two conservation equations. The [cycle cover repair](../src/search/mip/construction/cycle_cover.rs) identifies balanced vertices, exclusive outflow groups and covering rows. It selects sources from the groups, resamples unsatisfied coverage and solves a minimum-cost matching on the active vertices. Swapping two destinations preserves inflow and outflow. The search scores only incident rows, first minimizing violation, then cost. Every accepted assignment must pass the complete model check. The restricted assignment cost is never used as a global lower bound. Matching alone produced no valid plan in development. With exchanges the first integrated plan cost 27,162 and subsequent exchanges and restarts reduced this to 26,803.
* For integer pair constraints x + y ≤ a, x + z ≤ b and y + z ≤ c, the sum bounds twice the three-variable total. [Triangle enumeration](../src/search/mip/triangles.rs) floors the individual sides and halves their sum with downward rounding. Each odd sum removes a half-unit. The recognizer requires a pure integer pair packing matrix and caps graph work. Thin unit-coefficient models can use the existing sparse simplex up to its 10,000-row limit. On manna81 this removes the need to discover local inequalities one tree node at a time. The independent proof rounds contributions over disconnected priced components of the original model.
* Changing the relaxation stopping point can change which capacities receive positive allocations. A [mixed-integer dive](../src/search/mip/trail.rs) on large matrices now retries alternative thresholds after a successful first dive. All attempts share the same deadline. Continuous completion and full checks determine which point survives. In development the deadline changes alone worsened uccase8 from 16,052 to 20,770. Retrying thresholds reduced the cost to 11,477.

### Time accounting

A limit on iteration count cannot control the time spent building a factorization. A column with k nonzeros contributes k(k−1)/2 pairs before deduplication in the normal equations. The [interior-point solver](../src/search/ipm.rs) now estimates the work before scaling and ordering. A conservative allowance of 300 ns per pair selects a fallback if the remaining time is short. This is a machine-dependent scheduling heuristic.

The [first-order solver](../src/search/lp.rs) checks time during scaling and norm estimation. It polls after one to 32 iterations based on matrix size, retaining safe bounds from the live and averaged prices. Sparse simplex polls every eight pivots. An expired relaxation no longer triggers a chain of fallback methods in the node solver. Interrupted nodes remain unresolved with their valid lower bounds. Where a checked plan already exists, the root can use up to 15/16 of remaining time for pricing.

The [CLI](../src/main.rs) charges input and parsing and reserves up to one fifth of the nominal limit for finishing work. The allowance is 32 ms plus one microsecond per column and one sixth of a microsecond per stored entry, subject to that cap. These are cooperative checks. Process startup, input, external scheduling, long kernels and output can still overrun a requested wall limit. The library takes an already parsed model. Proof export and IIS paths were unchanged.

## Two builds and a full retest

The first candidate met 39 of 40 two-second deadlines and all 42 shorter deadlines. It missed aflow40b by 3.84 ms. Strong branching checked the time before choosing its batch, then could start another factorization for each direction of several variables. The final version rechecks before each probe, stops launching parallel batches in the last 15 ms, and polls dense simplex every eight pivots. It leaves the frontier unresolved when interrupted.

The first pass also showed an objective of 258.14 million on dg012142 against 22.22 million for the parent. A trace showed a materially different primal guide from the unfinished basis. A small mixed root with sufficient primal time can now use up to 120 first-order iterations, capped at 30 ms, for another guide. The solver keeps the earlier independently valid bound. The final objective was 21.69 million, with a lower bound of 544,482 against 529,127 for the parent. Both builds still have a large gap.

The eight [new instances](transfer93/panel.csv) were selected before tuning using four nonzero-count bands. Two had no detected family overlap with earlier panels. The first evaluation was blind to the candidate's outcomes. The retest reused the same models after seeing those outcomes. No production change branches on a filename, a known answer or a model hash.

| Two-second calls at seed zero | Final Kortral | Previous Kortral | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| Feasible plans on eight fresh models | 6 | 6 | 3 | 3 |
| Optimal within scoring tolerance on eight | 1 | 1 | 1 | 0 |
| Finite lower bounds on eight | 8 | 8 | 6 | 2 |
| Feasible plans on all 26 | 22 | 21 | 12 | 15 |
| Optimal within scoring tolerance on all 26 | 5 | 3 | 3 | 5 |
| Finite lower bounds on all 26 | 26 | 26 | 18 | 17 |

The common harness requests two seconds for each solver. Kortral time includes executable startup through process exit. The peers use their internal limits and the recorded time covers the optimization API call. Both peers exceeded two seconds on 21 of 26 seed-zero calls. Their longest times were 13.400 seconds for HiGHS and 5.231 seconds for SCIP. These comparisons measure outcomes under nominal limits. They do not establish equal compute, population-wide leadership or a speed ratio. HiGHS gap stops on manna81 and blend2 are recorded separately under the tighter scoring tolerance. Five related nurse models make the overall panel especially sensitive to scheduling performance.

### Where the gains stop

* **neos-820879** returned 26,803 on all three two-second seeds, with 25,052 to 25,062 as the certified lower bound. The online relative gap is 6.50–6.53%. HiGHS returned 39,392 and 25,194 at seed zero. SCIP reported neither within its limit. An independent offline proof supports 25,138. This proof was never given to the solver. The reference objective is 25,468.
* **manna81** closed at −13,164 on all three seeds and both permutations. A separate integer check verified every coordinate and row. The seed-zero CLI took 0.126 seconds. The old build found the same objective but reported −13,293 as the lower bound.
* **uccase8** improved from 16,051.89 / 0 to 11,476.86 / 11,039.74 at seed zero. Its lower bound still fell to zero after row permutation. The objective stayed within four units under both reorderings. On neos-820879 the reordered objectives were 26,546 and 27,070, with both lower bounds above 25,007.
* Across the 40 two-second [paired calls](transfer93/paired.txt), four objectives improved, three new plans appeared and no incumbent got worse. Seventeen bounds improved. The one weaker bound was loopha13 at 5.465285 versus 5.475918. Neither build found a plan. On 42 shorter comparisons the candidate added eight plans but lost six objective comparisons on hidden09 and uccase8 and two dual comparisons on bmoipr2. The largest short-budget bound loss came at 250 ms on bmoipr2, from −46.66 million to −81.74 million.
* Generalization was limited. The final build tied the parent on all six available fresh objectives and improved two bounds. HiGHS solved drayage-100-12 at 94,941.59 while Kortral returned 283,200.40. On aflow40b Kortral found a better plan than SCIP but a weaker bound than both peers. On lectsched-1 Kortral closed at zero while neither peer returned a plan. No solver produced a plan on satellites2-25 or physiciansched6-1. triptim2 remains without an Kortral incumbent.

## Verification and next work

The [final run](transfer93/final.txt) met 40/40 two-second and 42/42 shorter limits. [Permutations](transfer93/layout.txt) met 6/6. The respective maxima at 0.25, 0.5, 1 and 2 seconds across the final runs were 0.212598, 0.459805, 0.956534 and 1.971945 seconds. The parent missed 41 of these 88 deadlines. The new sampling policy does not give a hard real-time guarantee.

The [recorded replay](transfer93/README.md) checked 230 assignments in 310 calls across the parent, peers and both candidate builds. [Exact integer checks](transfer93/exact.txt) additionally covered 40 assignments on the two main cut targets. [Offline proofs](transfer93/bounds.txt) covered all 170 candidate lower bounds, including 88 from the final build. On the fresh instances, separate interval propagation supported 91,134.08 on drayage-100-12 and 8,100 on physiciansched6-1. Independent flow inequalities and a 46-leaf disjunction proved 1,045 on aflow40b. The latter two arguments suggest useful future online cuts. They are offline checks in this experiment.

The highest-value next experiments are preserving intermediate guides across interrupted root solves, applying conditional time-window propagation to the online relaxation, and promoting flow inequalities only after measuring their cost on a new panel. The current evidence supports a specific regression repair and one newly closed target. Most of the panel remains unsolved.
