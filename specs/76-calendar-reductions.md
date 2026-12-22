# 76 · Calendar search and independently checked lower bounds

[Previous assessment](75-schedules-and-prices.md) · [Reproduction](calendars76/README.md) · [Candidate](calendars76/edge.csv) · [Parent](calendars76/base.csv) · [HiGHS](calendars76/highs.csv) · [SCIP](calendars76/scip.csv)

**Decision.** Keep both scheduling changes. On the original files at seed zero, EdgeSolver proved the academic timetable optimum and improved the comp21-2idx interval from **[2, 619] to [45, 92]** at ten seconds. The latter still spans 47 units. The panel reference of 74 is 18 units better than our incumbent. This is evidence for two structural methods on a development panel. It cannot establish general MILP leadership.

## Plan from first principles

A schedule determines whether a room is occupied, whether a course meets on a day and whether a lecture is isolated. Treating these consequences as independent search dimensions creates many moves that must be repaired immediately. Conversely, deleting the consequences without tracking their price loses the objective. The design problem is to retain exactly the information needed for each decision.

| TRIZ principle | Contradiction | Experiment and decision criterion |
|---|---|---|
| Taking out and local quality | A full reconstruction is reliable and expensive. | Track only the resources and fees touched by a move. Reconstruct and check the original model before returning a point. Reject a single invalid result. |
| Prior action and separation in time | Repeatable choices help under permutation. Different starting choices help escape local minima. | Cache resource incidence, run a stable ordering first and use the original ordering in a second phase. Require ten incumbents and worst cost below 500 at two seconds on the academic shuffles. |
| Merging and dynamization | A single move is cheap but can displace an entire chain of courses. | Compare single moves with alternating exchanges. Vary temperature and conflict price independently. Seek an incumbent at most 121 on comp21 at ten seconds. |
| Changing dimensions and nesting | Periods matter to placement. Multiple periods can force the same payment. | Prove unavoidable costs over daily counts, then pool unused charges from nested sets. Require a lower bound at least 42 and an independent witness on the original rows. |

These thresholds come from [assessment 75](75-schedules-and-prices.md). Seed zero on the twelve existing models is the regression test. Additional seeds and permutations test sensitivity within the same two models. They do not provide family-disjoint validation.

## What changed and why

### Search the events that change cost

The [academic constructor](../src/search/mip/construction/bundles.rs) separates enrollment from placement. After an enrollment change it reuses fixed room incidences and rebuilds the product links affected by enrollment. A count changing from zero to one activates its fee terms. Releasing the last occupant cancels them. Intermediate count changes have no effect on that indicator. An undo restores the same residual capacities, activation counts and charges.

In the [cache experiment](calendars76/cache-order.csv), nine academic layouts gave exactly the parent costs and one gave no incumbent. Caching alone did not improve the decisions. The final method orders columns by incidence count and objective coefficient, using the variable label solely to break ties. It sorts the rows in that coordinate system and maps accepted points back. This protects the tested permutations. Renaming can change ties.

For search, let H count hard excess and let P be the penalty after capping each fee. Use energy E = λH + P. A proposed positive increase Δ is accepted with probability exp(−Δ/T). Capping lets a move cross an expensive temporary conflict. Increasing λ late in each cycle encourages recovery of feasibility. Uncapped weights rank the promising states. The final comparison always uses the actual original objective. This is an annealing heuristic with restarts and asymmetric moves. It gives no equilibrium or optimality guarantee.

The short phase uses four cycles of up to 150,000 proposals per placement with fee cap 2. The second phase uses four of up to 300,000 with cap 3 and a hotter start. Both respect a shared construction deadline. Costs and bounds are checked separately. With a zero offset and nonnegative costs and domains, zero is a lower bound. If every priced coordinate is exactly zero and the original evaluation returns zero violation and zero objective, the [MILP entry point](../src/search/mip.rs) can finish before solving the root relaxation.

### Conserve each course quota during a move

The [calendar constructor](../src/search/mip/construction/calendar.rs) identifies unit equalities, binary slots, day indicators, conflicts, room tiers and isolation penalties from coefficients. It does not read names. On comp21 it takes the 94 required lecture counts as invariants. A move exchanges an occupied period with an available period of the same course. A linked move follows conflicting occupants back toward the vacated period, continuing along an alternating chain. Each exchange preserves its course count. Unavailable slots can stop a chain, leaving temporary conflicts.

In exploratory runs capped at eight million proposals and five seconds, the best costs at linked-move probabilities 0, 0.25, 0.45 and 0.65 were 123, 101, 95 and 93. These were tuning observations on one input and one random stream. They informed the 0.65 setting and are excluded from the audited panel. The search updates spread and isolation hinges incrementally. A cheap estimate guides room overflow. Reconstruction chooses actual eligible overflow variables in price order and checks the complete assignment. The proxy can miss improvements and is never used for pruning.

The CPU work per move follows incident constraints and displaced courses. Full matrix scans occur at reconstruction. GPU offload would have to repay batching, synchronization and divergence costs on variable-length chains. A useful future test would batch independent starts and measure wall time through the last original-space check. This experiment made no GPU change or hardware speedup claim.

### Prove a lower bound without finding a calendar

For course i and day d, let $n_{id}$ be the integer number of lectures. Its sum over days equals the quota and each count lies between zero and the number of available slots. If m distinct days are required, the shortfall costs at least 5 times the positive part of m minus the number of occupied days on comp21. A day containing just one lecture from a curriculum costs at least 2 whenever each possible sole lecture appears negatively in an isolation row and all its possible offsets belong to that group on that day.

Discard room capacities, conflicts and within-day ordering. Every feasible calendar projects to one of the remaining count patterns. Minimizing these compulsory payments over the larger set gives a lower bound. The implementation prices single courses, then small groups. Only completed searches over disjoint groups can add gains above the single-course minima. When an enumeration hits a limit the unproved gain is discarded.

The [first implementation](calendars76/direct.csv) grouped rows with identical day supports. It gave **43** at both budgets. The [independent check](calendars76/counts.py) found **45**. A curriculum can have fewer available courses late in a day. Requiring identical supports threw away credits for those periods.

The fix uses a singleton implication. If there is exactly one selected slot j in S, the same is true in every subset containing j. A private isolation row can contribute to the price of j in any superset containing the row's entire support. Charge the smallest available price across all slots in S and subtract it from each slot's credit. No credit for a given row and slot can be spent twice. Two different negative slots of one row cannot simultaneously trigger payment, because both charged sets contain both slots. This recovered the two units on all ten shuffles.

| Independent block of courses | Daily patterns checked | Minimum cost |
|---|---:|---:|
| 0176, 0209, 0041, 0093 separately | 4 × 126 | 4 × 6 |
| 0485, 0600 | 665 | 4 |
| 0519, 0533, 0536 | 148,225 | 11 |
| 0073, 0185, 0261, 0324 | 36,000 | 6 |
| Total | 185,394 | **45** |

The independent checker uses the names to locate this witness in the original MPS, verifies the relevant row signatures and costs, checks that paid columns are unique, then exhausts the counts in Python. No Rust recognizer, solution or optimizer supplies those minima.

## Measurements

All objectives are minimized. Each entry gives incumbent / lower bound. A dash marks a missing result.

| Model and requested seconds | Parent | EdgeSolver | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| Academic, 2 | 27 / 0 | **2 / 0** | 5,132 / 0 | — / — |
| Academic, 10 | 23 / 0 | **0 / 0** | 5,132 / 0 | — / 0 |
| comp21, 2 | 619 / 2 | **94 / 45** | 278 / 25 | 11,647 / 0 |
| comp21, 10 | 619 / 2 | **92 / 45** | 121 / 42 | 695 / 8.72 |

At ten seconds, the academic run finished in 2.06 seconds. On comp21 the relative gap (incumbent minus bound divided by incumbent) fell from 99.7% to 51.1%. HiGHS had 65.3%. The independent witness proves the lower endpoint only.

| Ten reordered files at two seconds | Points | Best | Median | Worst |
|---|---:|---:|---:|---:|
| [Academic parent](calendars76/base-order.csv) | 10 | 76 | 1,194 | 3,898 |
| [Academic cache only](calendars76/cache-order.csv) | 9 | 76 | 698 | 3,698 |
| [Academic final](calendars76/edge-order.csv) | 10 | 2 | 2 | 2 |
| comp21 parent | 10 | 428 | 555.5 | 651 |
| comp21 with identical supports | 10 | 100 | 106.5 | 113 |
| comp21 final | 10 | 97 | 104.5 | 113 |

The cache median excludes its missing result. Two final academic shuffle calls lasted 2.88 seconds. The cost threshold held on the other eight as well. No seed-zero original candidate call exceeded its requested time by more than 10%. The [extra seeds](calendars76/seeds.csv) are an important qualification. At ten seconds seeds 0, 1 and 2 gave academic costs **0, 1, 5** and comp21 costs **92, 102, 94** with bound 45. At two seconds the academic costs were **2, 1, 213**. Input-order stability does not eliminate seed sensitivity.

| Seed-zero comparison across 12 models | Better | Tied | Worse | Only EdgeSolver returned metric |
|---|---:|---:|---:|---:|
| Two-second primal vs parent | 2 | 10 | 0 | 0 |
| Two-second bound vs parent | 2 | 10 | 0 | 0 |
| Ten-second primal vs parent | 2 | 10 | 0 | 0 |
| Ten-second bound vs parent | 1 | 11 | 0 | 0 |
| Ten-second primal vs HiGHS | 8 | 0 | 2 | 2 |
| Ten-second bound vs HiGHS | 6 | 1 | 4 | 1 |
| Ten-second primal vs SCIP | 7 | 1 | 1 | 3 |
| Ten-second bound vs SCIP | 6 | 1 | 4 | 1 |

The extra two-second bound improvement was a small trento1 timing difference. The pricing algorithm is unchanged. At ten seconds EdgeSolver reported four optima, the parent three, HiGHS one and SCIP zero. [Independent replay](calendars76/verify76.py) checked all 173 returned assignments from 190 calls against the original models using SCIP and a separate HiGHS-reader/NumPy calculation. The archive replay matched the collection pass. The checks cover the four optima, the new lower bound and earlier lecture and trento1 witnesses. Remaining time-limited bounds received consistency checks against known feasible values.

The release suite passed 337 tests with three ignored. Formatting, Clippy with warnings denied and Ruff passed. The new Rust tests compare lower bounds with exhaustive enumeration on small binary programs, reject ambiguous indicators and reused charges, check expiry before joint search, and verify exact rollback of shared signals.

The panel was reused during development. Runs shared a host, used two workers and requested four threads from each peer. EdgeSolver timings include parsing and CLI overhead. Peer timings exclude model loading. The observations do not estimate a population win rate. No inference about universal dominance follows.

## Next decisions

1. **Address the repeatable losses first.** On beasleyC3, EdgeSolver returned 836 / 641 against 754 / 754 for HiGHS. On uct-subprob it reached 361 / 242 against 346 / 274. Measure the cost of each capacity violation and the best bound after each separation round. Test cover lifting on a fixed relaxation and coordinated assignment exchanges separately. Require improvements in both metrics over three seeds before changing the defaults.
2. **Close the remaining proof gaps.** Extend counted-day witnesses to adjacent periods only on blocks where singletons leave a large gap. For lectures, test fractional packing of overlapping conflict certificates against the current 19 / 24 bound and objective. Independently check the coefficient budget of each paid term. Retain trento1, tbfp-network and mzzv11 as dual controls.
3. **Separate robustness from tuning.** Freeze binaries and a new family-disjoint panel before viewing results. Include renaming, strict external deadlines, matched thread budgets and time-to-first-feasible. Compare area under the gap curve and report missing points separately. Reject any invalid certificate, reproducible loss on the controls or speed claim that omits reconstruction time.
