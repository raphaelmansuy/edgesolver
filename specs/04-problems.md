# 04 · Structured problems

[Why these problems](01-assessment.md) · [General engine](03-engine.md) · [Validation plan](05-validation.md)

## P1 Facility location

Given costs d and a set S of exactly p distinct sites, minimize the sum across clients i of min(d[i,j] for j in S). The [generic model](../examples/median.hxm) uses a Boolean vector, one equality and masked minima. A finite sentinel larger than all costs is sufficient. For the graph benchmark follow [Beasley's instructions](https://people.brunel.ac.uk/~mastjjb/jeb/orlib/pmedinfo.html). Read n, m, p and m undirected triples in order. Overwrite earlier parallel edges even if cheaper. Run Floyd–Warshall, reject disconnected graphs and retain one-based external labels.

The [cache-aware variant](10-cache-performance.md) sorts client rows and skips entries beyond the second site. It also offers an optional Metal closure backend. The explicit `pmedian` kernel computes nearest distance a, winning open slot s and second distance b per client. Ties count as a valid second choice. For insertion with cost t, add min(a,t)−a to a common delta and min(b,t)−min(a,t) only to removal s. All other removals keep the winner. With p=1, b is infinity and the inserted site serves everyone. Choose the strict best exchange and refresh caches after the swap. This shares work as in [FastPAM](https://arxiv.org/abs/2008.05171). Per sweep work is O(np + (n−p)(n+p)) and dense graph preprocessing costs O(n³) time and O(n²) space. A local minimum may require a multi-swap to escape.

## P2 Clustering

For nonempty clusters C minimize the sum of squared Euclidean residuals to their means. The [continuous HXM formulation](../examples/centers.hxm) optimizes centers within the data box and assigns nearest centers implicitly. The `kmeans` kernel instead maintains a label per observation. At a fixed assignment the mean minimizes squared error by completing the square. Splitting a cluster cannot increase optimal error, so requiring nonempty clusters preserves the best value for k ≤ n, even with duplicate observations.

Moving x from A to B changes error by

    |B|/(|B|+1) * ||x−mean(B)||² − |A|/(|A|−1) * ||x−mean(A)||².

This follows by expanding squared residuals before and after the two mean shifts. Never empty A. Maintain counts and coordinate sums. A sweep costs O(nkd) for d columns. Alternate balanced random assignments with distance-squared seeding. Reserve the chosen seed rows even when coordinates coincide. Accept improving relocations and recompute final residuals directly. [Hartigan analysis](https://proceedings.mlr.press/v9/telgarsky10a.html) motivates this choice. Labels are exchangeable. Compare partitions via cost and validity, never raw label numbers. No species, normalization or class predictions enter the Iris objective.

## P3 Tour, packing and geometry

The [tour](../examples/tour.hxm) tests nested decisions and the closing arc. The [packing model](../examples/packing.hxm) tests file order, conditional parameter defaults, feasibility and maximizing. The [circle](../examples/circle.hxm) tests continuous minimax search with an analytic radius from a diameter. The generic evaluator executes these fixtures. Other graph shapes trigger the methods below. The dedicated commands remain available. Matching a mathematical objective does not imply identical solution trajectories.

## P4 Capacity bounds

[Recognition and DP](../src/search/kernels.rs) require one maximizing sum, one at-most capacity sum and the same Boolean decisions exactly once in each sum. Costs and weights must be nonnegative integers no larger than 10⁹, with both sums representable exactly. The [differential test](../tests/compat.rs) compares reduced solving to enumeration on 100 generated cases plus a capacity sweep.

Sort positive weights by decreasing value density with exact cross products. Take all zero-weight benefits and build a feasible greedy lower bound L. If every item fits, that already proves optimality. Otherwise price capacity at the first fractionally packed item's ratio a/b. For capacity C, define

    dᵢ = b vᵢ − a wᵢ
    U = a C + Σ max(0,dᵢ)
    b value(x) = a weight(x) + Σ dᵢ xᵢ ≤ U

The [target-specific implementation](10-cache-performance.md) first tries up to four high-value targets with narrower loss allowances. Its final pass uses U−b(L+1) for strict improvements. If U−bL < b, integrality closes the gap. Excluding an item with dᵢ > U−bL loses too much to match L. Including an item with dᵢ < −(U−bL) has the same effect. Use signed 128-bit arithmetic for these tests. Subtract fixed-in weights. For each remaining item in sequence update the best value at each capacity in descending order, retaining a reconstruction bit for strict improvements. Descending order prevents taking an item twice. This solves the residual problem exactly in O(fC′) work for f unfixed items and residual capacity C′. Above 80M cells, above 2M residual capacity or on interruption before DP completion, return the feasible greedy solution without proof. Recognizer failure permits generic descent. On the 10k case the full DP would have required about 24.7 billion cells. The reduced problem reaches 4092641, one above the greedy incumbent.

## P5 Packing and routes

[Bin packing](../src/search/packing.rs) recognizes repeated weights on membership bits. Build a symmetric incompatibility matrix. For at most 126 items with total mass exactly n/3 capacities, try compatible full triples encoded as bit masks. Branch on the remaining item with fewest compatible triples, with bounded backtracking. Failure says nothing about solutions of other shapes. Try decreasing-weight best fit and shuffled orders as alternatives. Full model constraints decide feasibility. The checker independently uses ceil(total mass / capacity) as a lower bound.

[Local route search](../src/search/routes_local.rs) first tries a symmetric integer CVRP neighborhood with [incremental scoring](10-cache-performance.md). The [routing fallback](../src/search/routing.rs) represents a partition by a giant permutation and ordered cuts. For a proposed order, a feasible contiguous segment is an arc from prefix i to prefix j. Accumulate load and directed path length while extending the segment, then add both depot edges. Each label stores the lexicographically best pair of truck count and total distance to that prefix. Every split ends with one such arc, so the recurrence minimizes that pair for the fixed order and inferred metric. This O(n²) split borrows the formulation discussed by [Vidal](https://arxiv.org/abs/1508.02759). The linear-time acceleration in that paper is outside this implementation.

Explore swaps, reversals, relocations and occasional perturbations. Reconstruct routes by predecessors and pad inactive suffixes with missing indices. If cuts outnumber available vehicles, merge the excess tail and let full constraints reject overloads. The metric inferred from demand, depot and arc tables guides search only. It cannot certify feasibility or optimality. With no matching metric, sample cuts directly. Additional route cost terms can make the proxy misleading.

## P6 Scheduling

[Native sequences and sparse repair](16-wide.md) supersede the machine width and static scan cutoffs in the earlier scheduling experiments. Both scheduling paths accept native sequences. Only the verified makespan specialization uses the exact proof engines.

[Critical path search](../src/search/shop.rs) checks complete machine orders and job chains before using a workload certificate. See [bounds and limitations](10-cache-performance.md). The [job-shop fallback](../src/search/scheduling.rs) recognizes fixed durations and precedence arcs between endpoints. Each schedule starts with predecessor-free tasks. Compute earliest finishes, identify a machine conflict set at the first finish and dispatch according to perturbed priorities. Update releases and machine availability, then materialize the order lists and endpoints. The [Giffler–Thompson construction](https://doi.org/10.1287/opre.8.4.487) motivates this search. Extra calendars, alternative resources and variable durations break its assumptions. It supplies candidates only.

[Wide job shops](18-bottleneck.md) use a portfolio of forward, backward, split and bottleneck-guided orders. Rank congested machines by processing time and the work before and after their operations. Reserve selected job paths for one restart and preserve unrestricted starts.

[Large fixed-route shops](19-industrial.md) above 8,192 tasks use event-based dispatch, then batched queue edits or conflict repair within job delay windows. The trial horizon never participates in proof calculations. At 250,000 operations the ordinary batch path switches to [forward and reverse exchanges](20-exchanges.md#dependency-aware-exchanges) with an explicit test for unresolved job predecessors. Eligible long routes still use the delay search.

[Certified job-shop bounds](21-relaxation.md) drop constraints to isolate one machine or retain a few complete jobs. For medium square shops, one worker tests trial makespans with all machines present. Search alternates critical-path moves with short rotations on several nearly critical queues. Every accepted order must pass a full acyclic schedule evaluation.

[Square-shop bounds](22-congestion.md) use a balanced tree to detect machine overloads and required predecessors. Test which tasks can start or finish a congested interval, then refute ranges of possible task start times. Both tests use all job chains. Only complete contradictions can exclude a range.

[Flow shop](../src/search/flow.rs) walks the objective backwards to verify a grid where each completion is the maximum of machine and job availability plus processing duration. Compute prefix finish times and suffix critical paths. For one proposed job, calculate all insertions in O(nm) by joining its finish at each machine to the corresponding suffix. Compare against full rescheduling in the unit test. The initial decreasing-work insertion order and cached recurrence follow [Taillard 1990](https://mistic.iict-heig-vd.ch/taillard/articles.dir/Taillard1990.pdf). Remove and reinsert one to five jobs, randomize ties, and occasionally accept an uphill candidate using a temperature of 0.15 times mean duration. This coefficient is a heuristic.

## P7 Cut and assignment gains

[Weighted cut](../src/search/cut.rs) maintains each vertex's gain from flipping sides. An uncut incident edge contributes +w and a cut edge −w. Flipping one vertex negates its gain and changes each neighbor contribution by ±2w. Ignore self-loops and retain parallel edges. Scan the gain vector for an eligible move, temporarily forbid reversing it and allow an exception for a new incumbent.

[Quadratic assignment](../src/search/assignment.rs) recognizes a complete row-major double sum of a fixed matrix times a permuted one. Swapping two positions affects two rows and two columns. Evaluate each intersection once, including both diagonal and directed cross terms. This costs O(n) per swap, followed by a full graph rebuild on each new permutation. Random tenure on displaced assignments and an incumbent override are inspired by [Taillard 1991](https://mistic.iict-heig-vd.ch/taillard/articles.dir/Taillard1991.pdf). The [recorded gaps](08-evidence.md) illustrate the difference between cheaper moves and enough search to reach a good assignment.
