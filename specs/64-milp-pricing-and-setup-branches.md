# Priced production runs, balanced assignments and setup branching

[Reproduction and audit](joint/README.md) · [Seed 0](joint/serial0.csv) · [Seed 1](joint/serial1.csv) · [Feasible points](joint/points.json) · [Independent solver checks](joint/independent.json)

## Two-second results

The merged baseline is e601ffe. The table uses one benchmark worker and the same two seeds for each solver. All models minimize. Smaller feasible objectives and larger lower bounds are better. A single number means both seeds agreed at the displayed precision.

| Model and quantity | Previous EdgeSolver | Revised EdgeSolver | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---:|---:|---:|---:|
| binkar10_1 objective | 6,770.64 / 6,746.76 | **6,742.200024** | 6,748.78 / 6,747.31 | 6,749.29 / 6,742.20 |
| mad objective | 0.7494 / 0.4908 | **0.0268** | 0.3170 / 0.2798 | 0.4208 / 0.4204 |
| tr12-30 lower bound | 130,124.42 | **130,416.09** | 130,363.74 / 130,359.10 | 130,301.06 / 130,327.18 |
| tr12-30 objective | 133,226 | **130,601** | 131,321 / 131,475 | 131,495 / 131,340 |

EdgeSolver returned **Feasible** on all three. A longer HiGHS solve matched the binkar objective and bound at 6,742.200024 on this input. The [reference](assessment/reference.csv) differs by 0.0001405. The mad point matches the reference to rounding, with a lower bound of zero. The tr12-30 point is five above the reference of 130,596. Its measured primal-dual gap fell from 2.328% to 0.142%.

The two-second limit is cooperative. One revised binkar call took 2.246 seconds. In [separate one-second runs](joint/short0.csv) [on both seeds](joint/short1.csv), the two primal targets were identical, the tr12-30 bounds were 130,400.90 and 130,404.28, and the longest revised call was 1.018 seconds.

## Why the changes work

### Production runs under shared capacity

The [previous separation work](63-milp-incumbents-and-bounds.md) priced the scarcity of each gate through small knapsack hulls. Reuse these prices to select service paths. On the original balance graph, start a run from a fixed supply or binary gate, serve consecutive orders, then take a terminal arc. Account for the lost credit from stopping an existing supply immediately. Bypasses and expensive paths can be left out because this is a primal heuristic.

For group g let D(g,t) be the cheapest suffix from t when each gate pays its price p. A run from t to u then costs c + p + D(g,u) − D(g,t), which is nonnegative by the shortest-path recurrence. For each period add the maximum price attainable within its knapsack minus the price of the selected gates. Summing cancels the gate prices and telescopes the suffix terms. This makes it possible to prune partial schedules by accumulated excess cost. The implementation keeps a 0.4% window around the priced estimate and only the cheapest history for each vector of next uncovered orders. It checks the resulting vector in both original and reduced coordinates. The restricted search contributes no lower bound.

### Proportional load balancing

If V is total assigned weight, vᵢ the load in bin i and pᵢ its target share, the objective is Σᵢ |vᵢ − pᵢV|. Fix V temporarily. Every bin can now enumerate subsets independently. With Σᵢ pᵢ = 1, total positive deviation must equal total negative deviation. A candidate exceeding the running budget on either side can be discarded immediately.

The [subset search](../src/search/mip/deviation.rs) uses hundredths for weights, integer percentages for shares and at most four tasks per candidate subset. It starts within 1.5 weight ticks on either side and tries the scarcest bin first. A 32-bit mask checks disjointness. It reconstructs the continuous slacks from the original coefficients and rechecks every row before offering the incumbent. Grid rounding, restricted cardinality and early termination can miss a better point. They cannot justify pruning the global tree.

### Splitting the capacity relaxation

The [independent interval LP](joint/interval.py) reached **130,177.20**. Its columns describe whole lots and it enforces shared capacity on mixtures of schedules. Even optimal prices for this relaxation fall short of the two-second peer bounds. More price iterations alone cannot close that difference.

For nonnegative resource prices λ, subtract λ times capacity and solve each product independently. After dropping production limits, the cost difference between two available production dates for a later demand is independent of delivery date. Each demand can therefore use a cheapest open predecessor and a shortest path over consecutive lots suffices. Branch on binary setups where recent priced plans disagree, favoring expensive and early decisions. A closed setup removes all starts there. An open setup pays its fixed cost and resource charge exactly once, with production optional. A cheaper earlier lot may still cross it.

The [frontier](../src/search/mip/lots/frontier.rs) carries the larger of each child's own lower bound and its inherited bound. The global minimum includes leaves without a selected split. If interrupted between children, the saved parent still covers both sides. All bound sums use integer units of 1/4096 after a range check. Floating-point steps only choose the next nonnegative prices. The search charges each priced node against the shared limit, leaves at least one node for the main tree when possible, and spends at most half the remaining time on up to 2,047 nodes. Repairing capacity overloads supplies independently checked incumbents.

Longer runs on the unmodified tr12-30 MPS reached lower bounds of **130,431.24** in HiGHS and **130,423.52** in SCIP. Both support the reported bound numerically. The integer arithmetic in the pricing pass and the separate floating-point solver results do not constitute a machine-checked proof of optimality.

## Full comparison and regressions

[Seed 0](joint/edge640.csv) and [seed 1](joint/edge641.csv) cover all 31 development models, including the three structured instances omitted from the earlier general subset. Counts are revised wins / ties / losses among finite pairs, using the existing absolute and relative tolerance of 1e−6.

| Comparison | Primal | Lower bound |
|---|---:|---:|
| Previous EdgeSolver | 7 / 53 / 0 | 9 / 50 / 3 |
| HiGHS | 34 / 10 / 9 | 48 / 14 / 0 |
| SCIP | 39 / 9 / 8 | 50 / 12 / 0 |

Both EdgeSolver versions found 60 incumbents. Both missed ns1208400 twice. HiGHS found 53 and SCIP 56. Three lower bounds fell behind the previous build on time, gen-ip054 and mas74 on seed 0 and pg5_34 on seed 1. All three tied on both metrics in the [equal-node replay](joint/matched.csv). Every targeted incumbent improved in the six corresponding replays, and both tr12-30 lower bounds improved. Different node types have different costs. This comparison controls the reported node count only.

## Research and remaining work

[Chen et al. on recovering Dantzig–Wolfe bounds](https://optimization-online.org/2023/01/recovering-dantzig-wolfe-bounds-by-cutting-planes/) motivated measuring the value of convexifying individual blocks before spending more time on separation. [Recent knapsack separation work](https://www.sciencedirect.com/science/article/pii/S0167637726000489) informed the choice to reuse gate prices. [GPU local search in cuOpt](https://docs.nvidia.com/cuopt/user-guide/latest/introduction.html) and [parallel Ising trials](https://www.nature.com/articles/s41467-026-71128-1) suggest evaluating many independent candidates together. Here the available work shrinks after each branch or subset selection. The implementation uses bounded CPU arrays, contiguous slices, integer masks and an optimized Rust build. No GPU comparison or compiler-specific speedup was measured.

These are development results on known cases. The next tests should use unseen production and allocation models, including nonconsecutive service paths and bins requiring larger subsets. The remaining primal losses to both peers, the missing ns1208400 incumbent and the open tr12-30 certificate gap limit any general ranking.
