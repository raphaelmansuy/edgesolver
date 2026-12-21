# MILP bounds from aggregate prices and decomposed relaxations

[Reproduction guide](residual/README.md) · [Seed 0](residual/isolated0.csv) · [Seed 1](residual/isolated1.csv) · [Independent bounds](residual/bounds.json) · [Previous panel](61-milp-structured-bounds.md)

## Two-second results

EdgeSolver returned a stronger lower bound than HiGHS on **all eight targeted comparisons**. No target was solved to proven optimality. On the existing 28-model general panel, EdgeSolver recorded **42 stronger bounds, 14 ties and zero losses** against HiGHS 1.16.1 at the existing relative or absolute tolerance of 1e−6. Against SCIP 10.0.2 the counts were 33, 13 and 10. The panel was used for development and is too small for a solver ranking.

Each pair below gives seed 0 then seed 1. A single number means the results agree at the precision shown. Higher lower bounds are better.

| Model | Baseline ec41535 | Revised | HiGHS | SCIP |
|---|---:|---:|---:|---:|
| gmu-35-40 | −2,406,943.40 | −2,406,887.27 / −2,406,887.00 | −2,406,895.46 / −2,406,894.29 | −2,406,910.37 / −2,406,910.87 |
| pg5_34 | −14,368.19 / −14,368.08 | −14,365.30 / −14,365.57 | −14,366.45 / −14,366.46 | −14,801.95 / −14,948.20 |
| neos-3083819-nubu | 6,302,541 / 6,302,614 | 6,303,428 | 6,301,627 / 6,301,434 | 6,303,415.27 / 6,303,718.16 |
| ran14x18-disj-8 | 3,491.12 / 3,488.01 | 3,675 | 3,469.99 / 3,470.63 | 3,467.23 / 3,466.71 |

The revised incumbents matched the baseline on gmu and nubu. They improved from −14,127.15 to −14,301.83 on pg5 and from 4,093 to 3,810 on ran14 for both seeds. HiGHS found better incumbents on the first three models. Across the general panel, 47 runs had incumbents from both EdgeSolver and HiGHS. EdgeSolver won 20, tied 8 and lost 19.

The mean positive shortfall relative to HiGHS fell from 0.0007376% to 0.00000139% across 52 reference-backed observations, using the [previous definition](61-milp-structured-bounds.md). The residual is almost entirely glass4, where the relative difference falls within the comparison tolerance. The three predesignated controls remain in the raw files. Including them would add two bound losses on tr12-30.

The median primal–dual gap across 42 common observations changed from 3.220% to 3.232%, compared with 4.941% for HiGHS and 19.900% for SCIP. The limit is cooperative. The slowest general-panel calls were 2.08 seconds for the revised CLI, 3.18 for HiGHS and 2.02 for SCIP. CLI times include startup. The peer times cover optimizer calls.

## Why these changes work

### gmu-35-40

Fractional decisions can exchange volume between alternatives while leaving a weighted total almost unchanged. On the baseline tree, many nodes had nearly identical lower bounds. For a family of binary sums defining continuous totals, [branch selection](../src/search/mip.rs) now ranks each total by the absolute root price of one unit of that total. Multiplying the row multiplier by the coefficient of the total cancels row scaling. The most fractional item in the highest-priced available group branches first. Both children inherit the same valid parent bound. The price never prunes a node.

### pg5_34

When the gate is closed, its positive upper-load row forces every item to zero. When open, each item is already bounded by one. This proves every link x ≤ gate. [Pricing](../src/search/mip/activation.rs) uses a fractional knapsack to propose multipliers, then evaluates them on the implied LP with outward rounding. A gate that switches often near the end of pricing is a candidate for a binary split. Price both children independently, starting from the parent multipliers. The minimum over the covering regions is valid even if time expires partway through a split. Both children count against the node limit.

For a feasible solution, round the observed gate frequencies and reoptimize continuous decisions with a warm simplex basis. Check the full primal before accepting it. The [split-only run](residual/pricesplit1.csv) improved the bound but lost incumbent quality. This separate recovery step addressed that tradeoff.

### neos-3083819-nubu

A long capacity row can have very few different weights. This suggested scanning divisors over distinct weights, as motivated by work on [knapsack separation](https://www.sciencedirect.com/science/article/pii/S0167637726000489) and [few-weight covers](https://www.sciencedirect.com/science/article/pii/S1572528625000350). The implemented [separator](../src/search/mip/repeated_weights.rs) uses integer MIR. Multiplication by 2¹⁶ followed by downward coefficient rounding and upward RHS rounding weakens a nonnegative integer packing row safely.

Write aⱼ = d qⱼ + sⱼ and b = d Q + r with remainders in [0,d). Let T = Q − Σqⱼxⱼ ≥ 0. Then Σ max(0,sⱼ−r)xⱼ ≤ (d−r)T. If at most T units contribute, each costs at most d−r. Otherwise at least (T+1)r is removed from a remainder sum bounded by dT+r. This gives the cut without floating-point division in the coefficients. Floating-point scores only select among valid cuts.

The [first integrated panel](residual/residual0.csv) kept dense cuts in the search tree and worsened the incumbent to 6,340,071. The final build solves a separate root LP with the same warm basis extension code as the main cut loop. Only its lower bound and iteration count carry over. In a trace, three rounds raised the bound from 6,290,576 to 6,301,364, 6,303,168 and 6,303,428.

### ran14x18-disj-8

The [transportation relaxation](../src/search/mip/flow_mir/stars.rs) retains bipartite balances and unique binary capacity gates. It drops side constraints. For fixed gates, changing the signs on one shore gives a network matrix with integral supplies and capacities, so an integral flow optimum exists in this relaxation. Each positive shipment pays its unit cost and one fixed charge. Zero shipments can omit the gate because charges are nonnegative.

Duplicate each arc at its endpoints and split its cost equally. Add an amount-dependent price at one end and subtract the same price at the other. Prices cancel for consistent shipments. Independent endpoint minima therefore sum to a lower bound. A multiple-choice knapsack DP computes each minimum in fixed point. Only price updates use floating point. The implementation keeps two short arrays of costs and records choices in bytes. Agreed shipments seed a greedy repair that must pass the original model, including all omitted constraints. The [first dual-only trial](residual/stars1.csv) illustrates why recovery matters.

## Independent checks and remaining differences

[Bound replay](residual/check_bounds.py) uses the original MPS through a separate reader. Independent best-first LP trees reached −2,406,864.54 on gmu with 3,001 LP solves and −14,363.60 on pg5 with 49. A longer HiGHS MIP run reached 6,305,405 on nubu. On ran14 a 90-second HiGHS check reached 3,572.40. A separate price vector and Python integer DP gave 3,767,130 / 1,024 before rounding, proving 3,679 for the integral transportation relaxation. All four checks exceed the reported bounds. The LP and MIP checks are numerical. Only the transportation replay uses integer arithmetic throughout its bound calculation.

The full panel showed three worse incumbent comparisons and four worse bound comparisons against the baseline. They involved 50v-10, binkar10_1, eil33-2, mas74 and mas76. The [initial fixed-work replay](residual/unreserved.csv) tied on both measures in those six model-seed cases. It also exposed a loss of 0.026 on pg5 when the main tree consumed the entire node limit. The final allocation leaves up to 20 pairs of nodes for pricing, using at most one quarter of the limit as a reservation. Actual work alone is charged.

The [final seed 0](residual/budget0.csv) and [seed 1](residual/budget1.csv) reruns cover all four targets after that change. The full panel above predates the reservation. These reruns again beat HiGHS on all eight bounds. The smallest leads were 7.28 on gmu, 1.15 on pg5, 593 on nubu and 204.37 on ran14. On ran14 at the historical 71 and 75 node limits, the baseline produced 3,492.48 and 3,493.72. EdgeSolver reached 3,675 at both limits, improving the incumbent from 3,924 to 3,810.

The seed 0 cold launches of the final CLI took 3.15 seconds on gmu and 3.23 seconds on nubu. In a [serial rerun](residual/warm0.csv), they took 1.95 and 2.03 seconds, respectively. Both retained the advantage over HiGHS. The [final fixed-work replay](residual/matched.csv) had 10 stronger bounds and six ties, with six better incumbents and ten ties. There were no losses on either measure. Equal node limits do not imply equal CPU work.

The [120-case oracle](residual/exact.csv) uses enumeration and exact one-dimensional recourse. Both native builds and SCIP agreed with all 120 optima. The same strict checks flagged HiGHS cases 38, 52 and 62. The [VIPR check](residual/proof.json) independently verifies flugpl only. A next priority is primal quality on gmu, pg5 and nubu, followed by the remaining SCIP bound losses and a held-out panel with longer budgets.
