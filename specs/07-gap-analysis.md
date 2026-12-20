# 07 · Hexaly Modeler 15.0 gap analysis

[Contract](02-hxm.md) · [Search](03-engine.md) · [Regression procedure](05-validation.md) · [Results](08-evidence.md)

## What “unchanged” means

We tested the [public examples](https://www.hexaly.com/templates) as complete programs. Each run reads the original archive member, verifies the [source and data SHA-256 values](vendor-manifest.json), writes the bytes to a temporary directory, invokes ZZ Solver, and requests the author's output function when present. No import removal, parser preprocessor, rewritten I/O, converted instances or hard-coded model names occur in the Rust execution path. Class-specific solution checks run separately in [Python](../scripts/vendor.py).

The 0.1 executable ran **1 of 15** first instances, the self-contained toy. The other fourteen stopped at their first double quote, including an output-only string in optimal_bucket. This first failure concealed further gaps. Removing the string alone would still leave unsupported returns, compound assignments, resource methods, object values and collection semantics. Version 0.2 ran **15 of 15**, with **33 verified executions**, counting secondary instances and budget variants. This is a selected regression corpus. It is not a statistical estimate of success on all Hexaly templates. The documentation URLs use the publisher's moving last alias and identified version 15.0 when reviewed. Only the tested source and instance bytes are pinned.

## Audit by language layer

| 15.0 surface and primary reference | Deficiency in 0.1 | 0.2 implementation and boundary | Observable evidence |
|---|---|---|---|
| [Functions](https://www.hexaly.com/docs/last/modelerreference/functions.html) | Fixed phases, no general helpers | Named functions, recursion limit, lexical caller isolation, local slots, return, default output entry. Custom main and display rejected. | CVRP distance helper, job-shop output, local scope regression |
| [Statements](https://www.hexaly.com/docs/last/modelerreference/statements.html) | Limited loops and conditions | Data-driven if/else, while and do/while, break, continue, nil guard, throw, with on streams, compact filtered binders and compound updates. No catch, rethrow or pragma processing. | TSPLIB scanning, packing output skips, loop tests |
| [Expressions](https://www.hexaly.com/docs/last/modelerreference/expressions.html) | Scalar formulas, restricted indices | Data strings, chained methods, conditional branches, numeric tables, sequence indexing, set and interval lookup. Numeric types share one representation. | Both TSPLIB readers, matrix mutation and undefined-root tests |
| [I/O module](https://www.hexaly.com/docs/last/modelerreference/standardlibrary/iomodule.html) | Numeric-only input | Line and token input, explicit text conversions, solution stream, variadic print and println. Caller-selected files only. No general file access or append. | All 14 templates with output render their solution files |
| [Operators](https://www.hexaly.com/docs/last/modelerreference/standardlibrary/builtinfunctions.html) | No variable prefix or multi-route domain | Structural full permutations, partial lists and one equal-domain partition. Set cover, disjointness, union, intersection and owner selection. See H4 for allowed operand combinations. | TSP, QAP, both bin models, CVRP, car sequencing |
| [Lambdas](https://www.hexaly.com/docs/last/mathematicaloperators/delegates.html) | Static reductions and basic set sums | One-argument reductions and two-parameter recursive arrays on static ranges. Dynamic list-count reductions are masked up to the maximum feasible size. Runtime-sized recursive arrays and general closures remain gaps. | K-means, flow shop, routing |
| [Numeric arrays and interpolation](https://www.hexaly.com/docs/last/mathematicaloperators/piecewiseoperator.html) | Nested literal data only for many cases | Dense snapshots, scalar product, compact syntax for expanded steps, discontinuous piecewise knots, invalid-domain propagation. No general dynamic sort. | Offline jump, range, shape and indexing tests |
| [Scheduling operators](https://www.hexaly.com/docs/last/modelerreference/standardlibrary/builtinfunctions.html) | No interval decisions | Mandatory endpoints, precedence, presence, count, duration and selected interval aggregates. Optional endpoint access requires a presence guard. Resource and calendar models require further work. | FT06, LA01, absence and touching-endpoint tests |
| [Initialization](https://www.hexaly.com/docs/last/features/initialsolution.html) | Lower bounds or random starts | Scalar, set and complete permutation hints, including permutation clear/add. No general partial route or interval initialization. | Car sequencing and first-probe tests |
| [Parameters](https://www.hexaly.com/docs/last/modelerreference/builtinvariablesandfunctions.html) | Three scalar controls | Single-objective threshold added. Seed, iterations and time have local semantics. The [performance update](10-cache-performance.md) adds hxNbThreads for eligible models. Phase arrays and callbacks remain unsupported. | Threshold termination, unsupported parameter tests |
| [Solution access](https://www.hexaly.com/docs/last/features/solution.html) | JSON only | Revalidate domain and full graph before rendering .value. Inactive undefined branches can be harmless. Local statuses and JSON differ from vendor status codes. | Rejected forged permutation, replacement-file test, all solution checkers |

## Example-to-implementation trace

| Archive stem | Binding or semantic risk | How an error becomes observable |
|---|---|---|
| toy, knapsack | Linear coefficients, immediate file checks, maximization, filtered output | Sum selected weights and rewards, compare small instances with independent DP |
| tsp | Colon-delimited header, nested lookup, directed closing edge | Reprice all arcs of a permutation |
| qap | Shared dynamic lookup in a double reduction | Rebuild the full directed quadratic cost, including diagonal |
| maxcut | One-based keys, inequality and signed weights | Reconstruct both sides and every crossing edge |
| bin_packing, bin_packing_conflicts | find, empty forbidden arrays, dynamic set selection | Verify exact cover, weights, all forbidden pairs and volume bound |
| car_sequencing | Explicit permutation initialization and repeated class labels | Recompute class multiplicities and every sliding window |
| facility_location | At-most budget and masked minima | Independently select nearest open site for every client |
| kmeans | Empty cluster guard, member lambda and repeated local expressions | Recompute means, partition and squared residuals from coordinates |
| cvrp | Variable prefixes, empty-truck branches, two objectives | Check depot returns, demand, integer rounding and unique service |
| jobshop | Machine-indexed interval arrays, order lists and output path spelling | Check all durations, precedences, disjunctions and latest end |
| flowshop | Shared previous completion in recursive arrays | Reconstruct every machine completion from the exported order |
| smallest_circle, optimal_bucket | Nonlinear functions and text formatting | Reconstruct maximum distance, surface and volume |

See [the actual inputs and results](compatibility.csv). Example descriptions are available for [flow shop](https://www.hexaly.com/templates/flow-shop-problem), [packing](https://www.hexaly.com/templates/bin-packing-problem-bpp) and [quadratic assignment](https://www.hexaly.com/templates/quadratic-assignment-problem-qap).

[Spec 15](15-frontier.md#a-real-failure-at-the-hxm-boundary) documents an additional unchanged template that fails on a missing indexed entry in a nil comparison, before flexible job-shop scheduling.

## Remaining work

1. **Data language.** Maps currently cover indexed data and sequential values. Arbitrary object keys, key/value iteration, references, aliases, classes, module loading, library-wide string and collection methods, exceptions and general overload resolution need a richer value model. A first acceptance case should mutate a map from a helper and check that callers see exactly the documented changes.
2. **Solver expressions.** Extend distinct, sort, general set/list combinations, dynamic recurrences, synchronized optional tasks, and arbitrary collection-valued conditionals. Model tests should include empty domains, absent tasks and dynamic indices both inside and outside a selected branch. Current partitioned route search rejects unrelated decision families alongside routes. A mixed fleet-and-location fixture would expose this limitation.
3. **Host behavior.** Custom solve loops, solver objects, gradient and external functions, native modules, multi-phase configuration, general initial solutions, statistics and model serialization are outside the current execution model. The CLI deliberately restricts filesystem operations. There is no binary, SDK, search trajectory or output formatting parity guarantee.
4. **Conformance evidence.** No licensed Hexaly runtime was available for differential testing. A follow-up harness should enumerate small assignments, compare valid roots and presence behavior across both runtimes, and exercise failure branches separately. Compare feasible objectives and original constraints whenever many assignments tie. Freeze a holdout set before tuning new kernels.
