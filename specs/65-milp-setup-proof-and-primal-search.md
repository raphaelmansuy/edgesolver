# Closing tr12-30 and recovering the six missing incumbents

[Reproduce the experiments](covers/README.md) · [Seed 0](covers/recheck0.csv) · [Seed 1](covers/recheck1.csv) · [Feasible vectors](covers/points.json) · [Independent proof](covers/prove_lots.py)

## What changed

The [previous panel](64-milp-pricing-and-setup-branches.md) contained nine primal losses to HiGHS and eight to SCIP. They came from six models. Comparing the new objectives to **the same stored competitor results on the same model and seed** gives 7 wins and 2 ties against HiGHS and 6 wins and 2 ties against SCIP. Both the serial runs and the concurrent panel pass this test. Each tie comes from neos-2978193-inde. On tr12-30 the feasible cost fell by 5 and the lower bound rose by 179.907715. They meet at **130,596**.

The following are fresh serial measurements with a nominal two seconds per solve. Values are minimization objectives in seed order 0 / 1. Single values agree at the precision shown. A dash means no incumbent.

| Model | b2163f0 | Revised | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| eil33-2 | 1,071.236395 | 934.007916 | 1,921.32 / 1,591.83 | 1,023.51 |
| pk1 | 18 | 13 | 17 | 19 / 17 |
| glass4 | 2,800,031,200 | 1,500,012,700 | 2,150,017,000 / 2,083,350,733 | 3,962,534,175 / 2,300,020,200 |
| ic97_potential | 4,184 | 3,971 | — / 4,072 | 4,108 |
| neos-2978193-inde | −2.087980326 | −2.388061686 | −2.388061686 | −2.388061686 |
| supportcase18 | 55 / 53 | 48 | 50 / 51 | 64 |
| tr12-30 | 130,601 | 130,596 | 131,321 / 131,475 | 131,495 / 131,340 |

EdgeSolver reported Optimal on supportcase18 and tr12-30. On tr12-30 it took 0.242 and 0.246 seconds including one charged frontier node. The internal dynamic program processes many labels per node. The other five results are feasible points. The search still has room to improve, particularly on glass4, pk1 and ic97_potential.

## Why a setup schedule can prove a lower bound

The [calendar search](../src/search/mip/lots/frontier/calendar.rs) applies inside the existing integer-data lot recognizer. It requires a single shared resource each period, unit resource consumption per produced unit, zero variable production cost, positive time-invariant holding cost per product, 2 to 12 products and 2 to 63 periods. Setup cost and resource load may vary by date. Extra restrictions such as production upper bounds can safely be relaxed for the lower bound. Primal recovery checks them.

Fix all open setups. For each product assign each demand to the **last** open setup at or before delivery. This nominal assignment minimizes holding cost without capacity restrictions. A setup covers the interval up to the next setup, including any zero demands. A schedule can skip zero demands before its first setup. This also represents setups with no nominal production.

Write qᵢₜ for nominal production, gᵢₜ for an open setup's load and Lₜ for total nominal production plus setup load. If Lₜ exceeds capacity Cₜ, a feasible assignment must move at least Eₜ = max(0, Lₜ − Cₜ) units of nominal demand to **earlier** open setups. Indeed each demand can be decomposed into flows from those setups. Unused final production can be ignored for this estimate. Other demand moved into t can only reduce available space. For each product the charge per moved unit is at least

    rᵢₜ = hᵢ × min(2, t − previous_open_dateᵢ).

A first setup has no transferable units. Fill Eₜ from the cheapest rates, with at most qᵢₜ units at each rate. This fractional minimum Fₜ is valid even with split continuous production. Reject if there is insufficient supply. The demand sets at different nominal dates are disjoint, so adding these charges cannot count any unit twice. Keep the exact first two prefix capacity tests. Relax congestion at receiving dates afterwards. Every feasible cost is at least nominal cost plus Σ Fₜ.

**Making the bound cheap to evaluate.** Give nominal load a nonnegative price λₜ from the existing root pricing pass. Cap every price after the first at the minimum holding rate. For each product, compute the cheapest priced suffix D(t). Start at Σ Dᵢ(0) − Σ λₜ Cₜ. Choosing an interval [t,u) adds its priced cost plus D(u) − D(t), nonnegative by construction. After choosing all lots starting at t, add

    Fₜ − λₜ (Lₜ − Cₜ).

This is nonnegative by the price cap, or by feasibility when t = 0. The suffix differences telescope and the prices cancel. The partial score is therefore a lower bound at every recursion depth. Integer arithmetic in units of 1/4096 avoids floating-point pruning decisions.

Each state retains the next decision date and a three-way previous-setup distance per product, plus first-period slack for the second prefix test. Equal states have identical continuations in the relaxation. Keep their cheapest prefix. The two passes limit width to 1,500 and 400,000. A pass includes the cheapest discarded score, the pruning cutoff and the cheapest terminal in its minimum. An interrupted pass contributes no unfinished frontier. Reconstruct and repair a schedule separately. Only exact equality with a validated integer incumbent permits early optimal termination.

**Independent check.** The [Python verifier](covers/prove_lots.py) reconstructs the balances, setup links, costs and capacity coefficients from the hashed decimal MPS. It checks the feasible point, then enumerates all potentially cheaper relaxed states with arbitrary-precision integers, a different state encoding, independently priced suffixes in thousandths and no width limit. [Eight labels survive period 27 and none survive period 28](covers/lot-proof.json), counting from one. Nonnegative future increments exclude a cheaper solution. This is an independent implementation of the same inequality. It needs neither an optimal value from MIPLIB nor a solver tree.

## Primal search by structure

The solver selects these moves using coefficients, bounds and incidence. Instance names and reference values appear only in the measurement and verification code. All proposed vectors pass through original-model validation.

* **Exact covers.** Hash disjoint pairs of columns by the rows they cover and look up the complementary mask. This reaches four-column covers that a narrow prefix search can discard early.
* **Signed residuals.** Many binary flips have identical maximum error. Maintain a vector of up to 16 integer residuals and use squared energy to distinguish directions on that plateau. Anneal flips and exchanges and reconstruct signed slacks for the true objective.
* **Disjunctive packing.** Pair coordinates by matching group incidence and try placements on a finite grid in varied orders. Reconstruct the disjunction choices and check the resulting layout.
* **Periodic schedules.** Propagate a phase shift through arcs that would violate a tight duration. Only boundary arcs change. The first version kept every move feasible and still lost on ic97_potential in the concurrent panel. The final search preserves equalities and paid intervals, allows penalized excursions on free intervals, then restores strict propagation. This reached 3,971 against a fresh HiGHS 4,072.
* **Switched capacities.** One recognizer serves two constructions. For packing, remove one bin and minimize squared overload by moves and swaps. For quota-constrained assignments, collapse identical cost columns, optimize integer counts using minimum-cost transport, then realize the counts as a binary matrix with the required margins. Reusing flow across neighboring count vectors avoids a complete assignment solve for each trial.

## Scope of the measurements

[Full panel, seed 0](covers/final650.csv) · [Seed 1](covers/final651.csv) · [Target node replay](covers/matched.csv) · [Additional node replay](covers/extra.csv)

Three benchmark workers ran 31 models with two seeds. Counts are wins / ties / losses for the revised solver. Comparisons require both values to be finite and use relative and absolute tolerances of 1e−6.

| Opponent | Primal | Dual | Opponent feasible points |
|---|---:|---:|---:|
| b2163f0 | 15 / 45 / 0 | 9 / 50 / 3 | 60 / 62 |
| HiGHS | 41 / 12 / 0 | 48 / 14 / 0 | 53 / 62 |
| SCIP | 45 / 11 / 0 | 50 / 12 / 0 | 56 / 62 |

EdgeSolver returned 60 feasible points. All three solvers lacked points on both ns1208400 runs. Deadlines are cooperative. The largest panel times were 2.107 s for revised EdgeSolver, 2.115 s for the baseline, 3.246 s for HiGHS and 2.021 s for SCIP. The revised serial maximum was 2.265 s on eil33-2. The three timed dual declines against b2163f0 were mas74 seed 0, gen-ip002 seed 1 and mas76 seed 1. All three tied on both endpoints at equal node budgets. Across the 14 targeted node replays the revised solver improved every primal and tied 12 bounds while improving two. Equal node limits do not account for different heuristic or dynamic programming work per node.

These are development instances selected after inspecting the previous results. They measure progress on this panel. Generalization and time to proof on unseen models remain open. The external oracle and witness checks are described in the [reproduction notes](covers/README.md).

## Research and hardware choices

The [2026 Land–Doig competition report](https://zib.de/news/zib-team-wins-2026-land-doig-mip-competition), [CHAP](https://arxiv.org/abs/2605.05086) and [NVIDIA's cuOpt overview](https://developer.nvidia.com/blog/learn-how-nvidia-cuopt-accelerates-mixed-integer-optimization-using-primal-heuristics/) informed the focus on fast feasible solutions. The useful physical analogy here is a local energy landscape. A smooth overload or residual energy supplies a direction when the discrete objective is flat. Acceptance into the solver still depends on the original constraints and objective.

On the Apple M4 Max the implementation uses packed 128-bit calendar keys, fixed-size residual arrays, incremental arc updates and reused transport state. Small irregular searches have little work per synchronization. A GPU experiment would need enough independent trajectories to amortize launch and transfer costs. All measurements here use CPU release builds. No GPU speedup or compiler vectorization was assumed.
