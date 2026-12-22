# Paths, expensive excess and unit covers

[Reproduction and verification](paths73/README.md) · [Previous assessment](72-structure-and-penalties.md) · [Candidate](paths73/final.csv) · [Baseline](paths73/base.csv) · [HiGHS](paths73/highs.csv) · [SCIP](paths73/scip.csv)

## Three changes and their limits

The previous solver could lose its trento1 incumbent after deleting an implied inequality. It also missed a path on tbfp-network and left both an incumbent and a bound gap on seymour. The three models expose different reasons to separate finding a candidate from justifying a bound. All three new routines enter through [the existing proposal dispatcher](../src/search/mip/construction.rs). Their time allowance is at most 60% of remaining time, capped at six seconds. The solver still checks proposals against the original model. None of these routines uses instance names, published objectives, file positions as hints or peer solvers at runtime.

### trento1 — replace the redundant support with a search

On the face where the number of selections is fixed, minimizing the fractional mass ∑ xⱼ(1−xⱼ) is equivalent to maximizing ∑ xⱼ². The [new heuristic](../src/search/mip/construction/penalty.rs) temporarily treats a soft cardinality limit as an equality. It rewards selections that persist in an exponential moving average while row prices resist excess and unmet demand. The increasing attraction is a continuation heuristic. Too much too early can lock in a bad choice. This is the TRIZ principle of separation in time. First let fractional selections trade coverage, then increase the incentive to commit.

The production path scores rounded snapshots, fills unmet demand, attempts one- and two-set exchanges, restores continuous excess and checks the full model. Only the independent convex pricing pass supplies a bound. A model may need slack in its cardinality row. The heuristic cannot remove any such solution from the feasible set.

| Build | Original, 2 s | Row removed, 2 s | Original, 10 s | Row removed, 10 s |
|---|---:|---:|---:|---:|
| Frozen parent | 5,507,309 | 165,666,799 | 5,507,309 | 55,330,468 |
| [First projection](paths73/projection.csv) | 15,213,294 | 15,213,294 | 15,213,294 | 15,213,294 |
| [Revised weights and ramp](paths73/cooled.csv) | 5,387,959 | 5,387,959 | 5,387,959 | 5,387,959 |
| HiGHS | 1,997,570,049 | 1,997,570,049 | 5,487,330 | 5,487,330 |

The first attempt satisfied the invariance test but regressed on the unmodified model. We reduced the weight on cardinality from 32 to 16, the normalized cost factor from 0.5 to 0.25 and the ramp from 0.00010 to 0.00008 per iteration. This was tuning on the target. The constants need testing on other families. The new objective is still 3.82% above the reference of 5,189,487. Further work should attack the remaining side penalties and improve the relaxation. A separate rational evaluation gives 5,182,758.848055604, above the solver's own reported bound.

### tbfp-network — separate path mechanics from visit accounting

A unit flow on a directed acyclic graph is a convex combination of source-to-sink paths. In an integral solution, every group must be visited exactly once. In the relaxation the weighted visit counts need only average to one. This distinction makes the relaxation tractable. The [network routine](../src/search/mip/construction/group_path.rs) decomposes 72,747 binary decisions into a 31-row path master and a shortest-path pricing problem on a DAG.

For group prices p and backward distances d, each arc from u to v obeys d(u) − d(v) + p(group(v)) ≤ cost(u,v), taking the sink charge as zero. The master proposes prices. The solver recomputes a conservative bound from the original matrix and column bounds. Artificial columns, a truncated master or beam pruning never certify optimality. The integral search tracks visited groups in a bit mask and compares paths by reduced cost. Reversing the graph changes which partial paths survive. A per-group quota diversifies the wider searches.

| Variant | Primal, 2 s | Bound, 2 s | Primal, 10 s | Bound, 10 s |
|---|---:|---:|---:|---:|
| Frozen parent | — | 0 | — | 19.124685 |
| [Generate a fresh path per pivot](paths73/dag.csv) | 27.225694 | 21.612538 | 27.979167 | 22.678278 |
| [Reuse displaced columns and extend budget](paths73/projection.csv) | 26.288194 | 23.261535 | 26.288194 | 23.261535 |
| [Wider, diversified and reverse search](paths73/edge.csv) | 25.166667 | 23.261535 | 25.166667 | 23.261535 |
| HiGHS | 65.102778 | 0 | 65.102778 | 23.261535 |
| SCIP | — | — | — | — |

A separate exact-fraction calculation gives 23.261535492993596. The HiGHS ten-second bound exceeds the final EdgeSolver value by less than 10⁻⁹. This closes the observed LP-bound difference to comparison tolerance. The incumbent still exceeds the public reference of 24.16319444 by 4.15%. The beam discards states and supplies no optimality proof.

### seymour — use unmet demands twice

For unit set cover, target one fewer set than the last feasible cover. Maintain the marginal damage or gain of each set incrementally. A demand repeatedly left uncovered gains weight during exchanges. The search can cross infeasible states while retaining the best feasible cover. The [same incidence structure](../src/search/mip/construction/unit_cover.rs) also exposes valid inequalities. If three demands have no common set, at least two distinct sets in their union must be selected. The separator uses fractional activity to choose candidates, then checks the intersection directly.

The independent verifier checked 323 additional row supports by finding original demands entirely contained in each support and proving that their common intersection was empty. The rational bound was 410.0355406127. Unit integer costs and zero offset justify rounding up to 411. The first integrated version reached 424. Deferring weight updates until a feasible cover exists and stopping at a proven cardinality also fixed a one-set edge case. The final two-second run reached the reference value 423. The bound leaves 12 units unproved.

## Panel results

The [twelve assessment 71 models](assessment71/panel.csv) are now development data. Results count each original once. The deleted control and nine joint shuffles are excluded. These are seed-zero trials on Apple silicon with two benchmark workers, HiGHS 1.16.1 and SCIP 10.0.2 limited to four threads each. EdgeSolver uses its release CLI. Its measured wall time includes startup, parsing and output. Peer timings cover the solve after model loading. The limits are cooperative. No final panel call exceeded its nominal budget by more than 10%. The first development panel overlapped a build and tests. The final panel ran after those completed.

| Solver | 2 s incumbents | 10 s incumbents | 10 s finite bounds | 10 s reported optima |
|---|---:|---:|---:|---:|
| Frozen EdgeSolver | 6 | 6 | 12 | 0 |
| Final EdgeSolver | 7 | 7 | 12 | 0 |
| HiGHS | 10 | 10 | 11 | 1 |
| SCIP | 8 | 9 | 11 | 0 |

| Ten-second comparison | Better | Tied | Worse | EdgeSolver only | Peer only | Neither |
|---|---:|---:|---:|---:|---:|---:|
| Primal vs parent | 2 | 4 | 0 | 1 | 0 | 5 |
| Bound vs parent | 5 | 6 | 1 | 0 | 0 | 0 |
| Primal vs HiGHS | 3 | 0 | 3 | 1 | 4 | 1 |
| Bound vs HiGHS | 1 | 2 | 8 | 1 | 0 | 0 |
| Primal vs SCIP | 4 | 1 | 1 | 1 | 3 | 2 |
| Bound vs SCIP | 2 | 2 | 7 | 1 | 0 | 0 |

On [joint row and column shuffles](paths73/shuffled.csv), the six trento1 runs with and without the redundant row ranged from 5,387,959 to 5,387,992. Three tbfp-network runs ranged from 25.25347 to 25.29514. Different tied choices and floating-point order can still change the search. The graph and cover witnesses justify the reported candidate bounds even under these permutations.

The remaining gap is substantial. No incumbent was found on fastxgemm-n2r6s0t2, rococoC11-011100, istanbul-no-cutoff, lectsched-5-obj or academictimetablesmall at either budget. At ten seconds, both peers beat the trento1 bound. Neither peer beat the candidate primal there. The next experiments should measure time to first feasible solution on those five models, separate relaxation quality from search throughput, then validate each change on withheld families.

The only ten-second bound loss versus the parent in the final panel was istanbul-no-cutoff at 44.23368 versus 46.35169. The [alternating serial repeat](paths73/repeat.csv) returned 47.42520306 and 15 nodes in all four runs. That loss did not reproduce in isolation. Conversely, the small panel gains on unchanged search paths are insufficient evidence of speedups. The main evidence for the changes comes from the three targeted models.

## Verification scope

Across 155 archived calls, 107 returned points. All 107 passed original-model checks in SCIP and a separate recomputation from HiGHS matrices with NumPy. [Replay](paths73/replay_paths.py) checked hashes, reference consistency, solver coverage and every targeted candidate bound against a rational witness. The rational arithmetic uses the reader's round-trip decimal coefficients. For the other nine models the checks can detect contradictions but do not supply independent mathematical proofs of lower bounds. The archive replay produced the same summary after packing. The locked release suite passed 328 tests with three ignored. Clippy with warnings denied, formatting and Ruff checks passed.
