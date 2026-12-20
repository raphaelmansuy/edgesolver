# 01 · From LocalSolver to Hexaly

[Design record](README.md) · [Modeler contract](02-hxm.md) · [Verification](05-validation.md)

## Reading the 2014 proposal

Page numbers below count from the first PDF page of [Benoist, Darlay, Estellon, Gardi & Megel, EUROPT 2014](https://fredgardi.com/downloads/LocalSolver_EUROPT_2014.pdf). The title and body use different slide counters.

| Pages | What the authors show | Engineering consequence |
|---|---|---|
| 3–4 | Version 4.5 addresses discrete and continuous models, discusses bounds and proof | Separate a feasible incumbent, a best published value and a proof. A local optimum cannot justify closing a gap. |
| 6–8 | Circle radius follows from two coordinates. K-means assigns each row implicitly to its closest center. | Put choices in the state, derive everything else. Equivalent formulations may have radically different update costs. |
| 9, 11–12 | Exactly P open sites. Single toggles break cardinality. Repair and chains can restore structure. | Recognize a literal sum equality and swap an open and a closed site atomically. This graph of subsets is connected because every swap can remove one discrepancy with a target subset. Other constraints can destroy connectivity. |
| 13 | Two sums feed inequalities and a shared maximum. An edit need not visit the other branch. | Test shared nodes, repeated operands and undo. A global sum with a full rescan still costs linear time. The slide's constant-time intuition depends on the invariant. |
| 14 | Operator adaptation, annealing, restarts and parallel exploration | Start with reproducible restarts and improving moves. Measure actual escape failures before tuning temperature or a learned controller. |
| 16–18 | Timed car sequencing, artificial functions and clustering | The comparison names older versions (including 4.0). It gives no replicated seed distribution. Glass at 50 clusters shows a 96.01% reported gap even though Iris at three shows 0.11%. Quality is instance dependent. |
| 20 | A program of combining numerical, combinatorial and inference methods | Give independent algorithms a common vocabulary for results. Require a separate justification for each proof mechanism. |

The p-median slide omits instance parsing, a starting subset, tie handling and the exchange policy. These are experimental variables. The circle objective can be minimized before taking a square root because the transform is monotone on its domain. For clustering, eliminating centers instead of memberships permits a point transfer with two changed sets of sufficient statistics. [04](04-problems.md) derives both location and clustering moves.

## What has changed

The [product overview](https://www.hexaly.com/) positions the current system around enriched mathematical programming. Its [modeling principles](https://www.hexaly.com/docs/last/modelingprinciples/index.html) describe multiple interacting methods. The [15.0 announcement of 21 July 2026](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) distinguishes deviations from literature solutions and gaps against internal bounds. Its CVRP figures even use different time budgets for the two measures. Scheduling bound improvements and gradient callbacks further illustrate how much lies outside a local-search kernel. These are vendor statements, with no independent speed comparison here.

In [Gardi's 2026 CMU seminar](https://www.hexaly.com/wp-content/uploads/2026/04/EWO-Seminar-Carnegie-Mellon-Fred-Gardi-Hexaly-1.pdf), pp. 26–30, a tour becomes one ordered collection, and partitioning several routes encodes unique customer service. A permutation eliminates subtours structurally. An arbitrary length requires explicit membership and indexing semantics. Version 0.2 implements active prefixes and a partitioned route domain in [H4](02-hxm.md#h4-collections). [Darlay's decomposition note](https://www.hexaly.com/wp-content/uploads/2024/12/Automatic_model_decomposition_in_Hexaly.pdf) explains a second use of that structure. Feasible routes can become columns covering customers. Proving a relaxation bound requires accounting for missing columns through pricing. A heuristic pool of good routes alone cannot do that.

## Design alternatives and research checks

| Alternative | What evidence supports it | Decision and experiment that could reverse it |
|---|---|---|
| Translate everything to binary linear constraints | Mature exact engines can supply bounds. Dynamic table lookups, minima and permutations need encodings and often many extra variables. | Preserve expressions. Revisit a linear backend when models dominated by inequalities routinely fail to find feasibility. |
| Interpret source on every probe | Simple semantic reference, expensive repeated expansion | Expand once. Use full topological evaluation as a differential oracle. |
| Forward invalidation vs demand-driven evaluation | [Knutar Lewander, Flener & Pearson, JAIR 2025](https://doi.org/10.1613/jair.1.17482), §§4.5–4.6, exhibit opposite cost regimes for dynamic lookup and static sums. | Start with forward propagation. Compare identical move traces and count touched edges before changing strategy. Dynamic matrices are a likely stress case. |
| Specialized exchange vs generic graph | [Schubert & Rousseeuw](https://arxiv.org/abs/2008.05171) share computation across possible removals. [SODA 2026](https://doi.org/10.1137/1.9781611978971.212) develops a specific swap selection rule with approximation analysis. | Implement shared exchange arithmetic. The theorem for a different rule does not transfer. Cross-check all candidate deltas. |
| Optimize continuous centers vs discrete labels | [Telgarsky & Vattani](https://proceedings.mlr.press/v9/telgarsky10a.html) analyze relocation with updated means. [2026 recombinator study](https://www.mdpi.com/2073-431x/15/6/394) investigates more expensive initialization. | Compare simple restarts on fixed data first. Try recombination if starts frequently disagree. |
| Learn proposals or adapt penalties | [Local-MIP, 2025](https://doi.org/10.1016/j.artint.2025.104405) targets mixed-integer search. A [2026 p-median study](https://www.sciencedirect.com/science/article/abs/pii/S0198971526000694) separates suggested exchanges from deterministic evaluation. | Keep acceptance and validation independent of proposal generation. Test plateau escape on constrained models before adding complexity. |
| Parallel portfolio | [CHAP, May 2026 preprint](https://arxiv.org/abs/2605.05086) shares candidates between heterogeneous heuristics. [cuGenOpt, March 2026 preprint](https://arxiv.org/abs/2603.19163) emphasizes parallel operator selection. | Defer hardware-specific designs. First compare independent CPU runs with equal total probes, including overhead. |

The direct deliverable is a local, open-source model runner. Cloud services, broad language integration, arbitrary scripting, automatic decomposition, continuous optimality proofs and commercial-scale throughput remain outside v0.2. See the [15.0 gap analysis](07-gap-analysis.md). Version 0.2 tests perturbation and reinsertion for flow shops. The next evaluation should hold out additional instances and measure quality at fixed time.
