# MILP bounds from shared resources, cycles and network structure

[Replay guide](prices/README.md) · [Seed 0](prices/forest0.csv) · [Seed 1](prices/forest1.csv) · [Fixed work](prices/matched.csv) · [Previous study](60-milp-inventory-and-assignment.md)

## Result

The mean positive shortfall in EdgeSolver's lower bound relative to HiGHS fell from **0.30752% to 0.000768%** on 52 paired observations with a reference objective. The benchmark reran commit `4024694` alongside the candidate. For each eligible run we compute

```text
100 max(0, HiGHS lower bound − EdgeSolver lower bound) / max(1, |reference objective|)
```

This statistic measures how far EdgeSolver trails. A lead contributes zero. It says nothing about how close either solver is to optimality. The count includes both seeds and excludes models without a reference or without finite bounds for all three builds. In particular, the large gain on `k16x240b` contributes nothing to this mean.

There were 31 models, including the three previously designated structured controls. The general panel contains 28 models with two seeds and a nominal two-second budget. The paired bound comparison against HiGHS gave **37 wins, 14 ties and 5 losses** at relative and absolute tolerances of 1e-6. Against SCIP it gave 30 wins, 13 ties and 13 losses. The objective comparison against HiGHS was 19 wins, 8 ties and 20 losses on the 47 pairs with both incumbents. This development set guided the changes. It cannot establish a general solver ranking.

| Solver | Feasible incumbents / 56 | Optimal reports / 56 | Median gap on 42 common observations |
|---|---:|---:|---:|
| Prior EdgeSolver | 52 | 6 | 4.421% |
| Revised EdgeSolver | 54 | 14 | 3.220% |
| HiGHS 1.16.1 | 47 | 2 | 4.941% |
| SCIP 10.0.2 | 50 | 4 | 19.900% |

The median uses only models with a reference and both objective and bound available for all four solvers on both seeds. The gap here is 100 times the difference between a solver's own incumbent and bound divided by the larger of one and the absolute incumbent.

## Targeted lower bounds

Each cell shows seed 0 then seed 1, or one value if they agree at the displayed precision. Higher is better. The four bold rows also have matching original feasible solutions within numerical tolerance.

| Model | Prior | Revised | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| mas76 | 39410.17 / 39429.91 | 39427.42 / 39431.23 | 39169.22 / 39204.96 | 39083.34 / 39050.19 |
| **mik-250-20-75-4** | −54146.51 | −52301 | −53169.67 / −53287.35 | −53732.17 / −53740.49 |
| **neos-1456979** | 163 | 176 | 166 / 170 | 158.72 / 156 |
| **neos-3627168-kasai** | 957182.41 / 957387.05 | 988585.62 | 968488.41 / 968579.96 | 960570.76 / 962146.73 |
| **k16x240b** | 9873.54 | 11393 | 9975.33 / 9994.82 | 10110.15 / 10111.69 |
| ic97_potential | 3869 / 3870 | 3934.60 | 3886.36 / 3901.18 | 3875.19 / 3888.15 |
| 50v-10 | 3171.78 | 3237.23 / 3236.43 | 3228.09 / 3223.15 | 3213.99 / 3210.65 |

## Why the reductions work

The native solver selects the algorithms from the matrix, bounds, integrality and costs. The benchmark names below identify examples. The executable contains no instance keys, peer calls or stored answers.

### Two regression cases

**mas76.** Fix a binary pattern. Each row gives an interval for the one continuous decision. Intersect the intervals and choose the cheaper endpoint. The [support search](../src/search/mip/recourse.rs) enumerates cardinality-preserving choices within the uncut LP support, including choices that drop an LP variable at one. It passes only validated incumbents into the search. Independent enumeration using the HiGHS root point evaluated 54,264 subsets of 21 columns and recovered **40005.054142**. At the previous 25,380-node regression endpoint this replaces 40515.5783674 and raises the bound from 39436.30 to 39442.11. The unrestricted optimality gap remains open.

**mik-250-20-75-4.** The [resource reduction](../src/search/mip/common_resource.rs) recognizes rows of the form
`Aᵢ x + Bᵢ bᵢ − hᵢ yᵢ − T ≤ dᵢ`. Here x is a shared nonnegative integer vector, b and y are private choices and T is the sum of continuous purchases. Add a nonnegative multiple of each residual to the objective. Choosing the floor of the private relief price divided by h leaves a nonnegative coefficient for y. Minimize the remaining terms over their boxes. When x is nonzero, also charge the least reduced cost of a shared unit, provided all are nonnegative. This proves a lower bound of −8761 on that branch.

For x equal to zero, all required amounts are integral. Rounding T down preserves feasibility and filling the cheapest supplies first cannot increase cost. Compare the two private choices for each row, buying only the necessary relief. Among 197 totals the minimum is **−52301 at T = 31**. The other branch cannot improve it. Failure of the branch comparison returns control to the ordinary solver.

### Two different uses of paths

**neos-1456979.** Assignment, flow and strict order force disjoint depot paths. The [pricing routine](../src/search/mip/ordered_routes/windows.rs) relaxes the paths to time-feasible walks without immediate reversals. It uses the earliest opening, latest closing and cheapest transit among parallel copies. A missing gate must still imply a positive time step from the variable bounds. At a fixed time and vertex, two best distinct next stops suffice because the predecessor forbids only one.

The master LP proposes customer prices. Repricing all walks with scaled integers gives a valid bound even before convergence. Each customer price occurs once. If the cheapest reduced walk is negative, charge that minimum once per customer to cover the maximum possible path count. At convergence the prices total 175.2 and the cheapest reduced walk costs zero. Integral arc costs give **176**. [Primal recovery](../src/search/mip/ordered_routes/cover.rs) searches cheap elementary paths for a disjoint cover, restores arc copies and propagates order and time. Every original row is checked. Independent forward expansion retained all predecessors across 18,049 states and confirmed the price certificate.

**ic97_potential.** For periodic differences, the duration along a signed path and the direct duration must agree modulo the period. From the lower endpoints, let A and B be the positive and negative sums of deviations. If the residue misses the allowed interval, either A − B ≥ u or B − A ≥ d for the distances u and d to the next two admissible intervals. Thus A/u + B/d ≥ 1. When widths exclude a direction, use the other inequality directly. The [projected LP](../src/search/mip/periodic.rs) checks that the objective equals the weighted durations. Independent separation of 354 inequalities and optimization with HiGHS gives 3934.6.

### Inventory cycles and network design

**neos-3627168-kasai.** Fix shared openings and drop coupling constraints. On each cycle, entering stock s and exiting stock v require a purchase of v + demand − s. With private setups fixed, every chain of zero purchases at a vertex must touch a lower or upper stock bound. Otherwise the chain can translate both ways. [Enumerate those levels](../src/search/mip/cyclic.rs) using cumulative demand in both directions. A prefix minimum over entering stock prices every positive purchase in linear time per layer and initial stock. Quantities use half units and prices round downward on a binary grid. Reconstructed decisions must satisfy the omitted constraints and match the bound. A separate integer min-plus calculation using decimal costs tested 16,384 opening masks and 16 cycles. It returned **988585.62**.

**k16x240b.** Fix opened arcs. Without capacities there is a minimum-cost flow supported on a forest, since one can perturb along any undirected cycle of positive flows. Each tree arc carries at most total supply, so the checked capacities suffice. Nonnegative fees permit removal of unused activations. [Partition the vertices](../src/search/mip/terminal_tree.rs) attached to an external root into branches, or connect one branch through a child. Net demand fixes the direction and volume across the connecting arc. Balanced components can stand alone. An independent calculation rooted at a different vertex reproduced **11393**.

**50v-10.** For each crossing of a cut in the flow graph, inbound flow and installed capacity both upper-bound the incoming net flow. Mixed integer rounding leaves each continuous term at unit coefficient. Taking the cheaper of the flow and rounded equipment terms on each crossing separates all substitutions simultaneously. [Grow connected sets](../src/search/mip/capacity.rs) along positive flow, keeping every crossing in each inequality. To control reoptimization costs, remove a cut only with its basic logical column. Expanding the basis determinant along that unit column preserves nonsingularity. A separate HiGHS implementation used 1,920 cuts and reached 3238.35, above both reported bounds.

## Limits and regression checks

In the full timed panel the new build lost one incumbent comparison on `binkar10_1` and four bound comparisons on `eil33-2`, `ran14x18-disj-8` twice and `neos-3083819-nubu`. The [27 fixed limits](prices/matched.csv) include both targeted seeds, every loss from either integrated build and all six historical endpoints. At those limits ten paired objectives improved and sixteen tied, with one additional incumbent. Twenty bounds improved and seven tied. Equal node limits allow different LP iteration counts, presolve work and elapsed time.

In the [serial seed 0](prices/repeat0.csv) and [seed 1](prices/repeat1.csv) reruns, only the first seed of `ran14x18-disj-8` still had a weaker bound. The revised build processed 71 nodes to the previous 75. At [both node limits](prices/endpoints.csv) the builds agreed on the incumbent, bound and LP iteration count. These checks isolate search work. They do not guarantee equal throughput.

The residual HiGHS bound losses above tolerance were on `gmu-35-40` and `pg5_34` for both seeds and `neos-3083819-nubu` for seed 1. The shortfall statistic also counts smaller numerical differences, including `glass4`. The raw files retain the timing variation. In the final general panel the largest measured times were 2.10 seconds for EdgeSolver and 3.08 seconds for HiGHS. The time limit is cooperative. EdgeSolver includes CLI startup while the peers time their optimizer calls.

All 120 [enumerated models](prices/exact.csv) agreed with both native builds and SCIP. The strict oracle flagged HiGHS cases 38, 52 and 62. These are tolerance-sensitive discrepancies. Independent MPS replay checked bounds, integrality, rows and objectives of returned incumbents. [Numerical checks](prices/relax.json) and [problem-specific certificates](prices/witness.json) cover the seven targeted models. The separate [VIPR replay](prices/proof.json) concerns only `flugpl`. No claim of a formal proof for the entire panel follows from these tests.
