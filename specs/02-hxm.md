# 02 · Modeler source contract for Kortral 0.2

[15.0 gap analysis](07-gap-analysis.md) · [Evaluation semantics](03-engine.md) · [Independent tests](../tests/compat.rs) · [Checked originals](compatibility.csv)

The compatibility unit is a source file plus globals, instance bytes and the output contract. The 15.0 [language reference](https://www.hexaly.com/docs/last/modelerreference/index.html) defines the target. [Parser](../src/hxm/parser.rs), [expander](../src/hxm/mod.rs), [expressions](../src/hxm/expressions.rs) and [stream operations](../src/hxm/runtime.rs) define this implementation.

## H1 Modules and data

Invoke `kortral file.hxm inFileName=data.txt solFileName=new.sol k=3 hxSeed=7`. Bare numeric values become numbers. Other values become strings. The three file globals always carry text. A job-shop script may use `outFileName` in place of `solFileName`. Missing globals can be compared to nil. Run optional input, required model, optional param, solve, then optional output for a feasible incumbent. Phase declarations may appear in any order. Run named helpers with positional parameters and fresh local scopes. Statements may read globals. Use local declarations for temporary variables.

`use io;` exposes the caller-supplied input and one output buffer. Use openRead, readInt, readDouble, readString, readln, eof and close. Token reads consume adjacent whitespace, including line breaks. Line reads preserve leading spaces and strip CRLF. Strings accept JSON escapes, concatenation, equality, trim, split, length, startsWith, endsWith, contains, toInt and toDouble. openWrite requires the supplied solution name. print and println support multiple arguments and compact iterations. The CLI sends script console output to stderr, JSON to stdout and writes a new file only after rendering succeeds. Existing files cause a nonzero exit. The interpreter cannot choose an arbitrary filesystem destination. Run trusted models only.

For embedded use, `hxm::prepare` receives source, numeric globals, text globals and optional input contents. Solve with `script.model()` and `script.options`. Consume the script with `script.output(&solution)` to validate the assignment and obtain both buffers. The shorter `hxm::compile` API returns the model and options alone.

For repeated inputs, `hxm::Template::parse(source)` retains the syntax tree. Each `template.bind(&numbers, &strings, data)` builds an independent script. For the CLI path use `script.execute(&options)`. The returned solution has the same JSON fields as the map API. Its `decisions.iter()` yields borrowed names and values in declaration order. The optional output is absent if no feasible decision vector was found. See the [ownership contract and examples](11-frontend.md#library-use).

## H2 Statements and expansion

A complete list of mandatory intervals can lower directly to a [machine sequence](16-wide.md). The compiler recognizes a top-level hard conjunction or an equivalent single-statement loop over all adjacent pairs after the full list length has been established. The existing list and interval decisions retain their names, indices and output format. Partial lists, filtered ranges and expressions with effects retain ordinary evaluation.

ASCII identifiers, decimal and scientific notation, double-quoted strings, // and block comments are supported. Assign data with `=` and bind expressions with `<-`. Arithmetic compound assignments mutate data. Supported control flow includes if/else, while, do/while, nested and filtered for, break, continue, return, throw with a value, and with for input or output streams. Conditions controlling script execution must be data. Use `condition ? a : b` or iif for model conditions.

Use `0...n` for a half-open range and `1..n` for a closed one. Compact assignments support both fixed and iterated dimensions. Braces initialize indexed data. Numeric indices may be one-based for static access. Dynamic maps need consecutive integer keys starting at zero. Iteration over a read-only sequence yields its values. `sum[i in 0...n : i%2==0](x[i])` expands the even indices. Empty sum/or/xor return zero, empty prod/and return one. An empty static minimum or maximum is an error.

## H3 Numeric graph

Use bool(), int(lo,hi) and float(lo,hi). Integer bounds and input integers are restricted to the consecutive exactly representable binary64 range within ±(2^53−1). Numeric operations use binary64 throughout. Exact search is relative to those operations. The solver does not emulate every type check or integer overflow rule of Modeler.

The scalar repertoire includes arithmetic, remainder, unary minus, comparisons, Boolean operators, ternary, sum, prod, min, max, abs, dist, sqrt, pow, log, exp, sin, cos, tan, ceil, floor, round, and, or, xor and named forms of comparison, division, subtraction and negation. Scalar products use sums of products. The compiler can fuse matching weighted Boolean sums while preserving reduction order. Constant arrays, positive increasing stepArray boundaries, nested at, and piecewise interpolation are supported. At repeated abscissae the final matching ordinate wins. Out-of-domain interpolation is undefined. See the [piecewise specification](https://www.hexaly.com/docs/last/mathematicaloperators/piecewiseoperator.html).

An expression may be undefined on some assignments. A conditional consumes only the selected branch. Undefined active objective or constraint roots make the assignment infeasible. A constant invalid operation discovered during expansion can instead be a compilation error. Absent optional interval endpoints and out-of-prefix dynamic indices are undefined. See [solution validity](https://www.hexaly.com/docs/last/features/solution.html).

## H4 Collections

* A set(n) is represented by n membership bits. partition, disjoint and cover create per-element count tests. contains, count, pairwise union and intersection, find over arrays of sets, dynamic selection and masked member reductions are implemented. Set output lists members in ascending order.
* A list(n) is an ordered selection without duplicates. Internally store a permutation and an active count. The inactive suffix is visible only in raw decision JSON. Script `.value`, count, contains, indexOf and iteration respect the prefix. A direct `constraint count(p)==n;` declared before use can eliminate the count decision. A direct partition on a single fresh list forces full length. A partition of several fresh lists requires equal domains and currently owns all decisions in that model.
* Supported lambdas include indexed range reductions, member reductions and the [recursive array](https://www.hexaly.com/docs/last/mathematicaloperators/delegates.html) form `array(0...n,(i,prev)=>prev+w[i],0)` over static ranges. A single upper range bound equal to a list count can mask a reduction. A recurrence builds a shared graph with one previous-state dependency per step.
* interval(a,b) uses ordered integer endpoints with an exclusive end. Use start, end, length, count, presence, containment and precedence with mandatory intervals. Strict interval precedence allows touching endpoints. Hull and intersection accept mandatory interval operands. optionalInterval introduces a presence bit. For absence, count is zero and length, start and end are undefined. Guard these with presence. Endpoint operations on dynamically selected mandatory tasks support machine order constraints. General optional scheduling and optional collection selection remain partial.

## H5 Parameters and limits

hxSeed, hxIterationLimit, hxTimeLimit and hxNbThreads accept nonnegative integers. For eligible route and scheduling models, hxNbThreads requests CPU workers. One is the default and zero requests automatic sizing. See [parallel budget rules](10-cache-performance.md). Iteration limits and --starts must be positive. hxObjectiveThreshold applies to one objective. A target can terminate a run early with a feasible status. An unconditional script assignment overwrites its corresponding CLI global. Use a nil guard for overridable defaults. No time limit is imposed unless configured. Cooperative checks and the meaning of probes vary by method as recorded in [E5](03-engine.md#e5-operational-bounds).

Use `.value = number` in param for scalar decisions, braces for set or full permutation initialization, or clear/add for a full permutation. Scalar hints rotate enumeration and seed the first generic descent. Collection hints must be in domain. Route hints and interval range initialization are unsupported. See [initial solutions](https://www.hexaly.com/docs/last/features/initialsolution.html).

## H6 Diagnostics and boundaries

Unsupported tokens, entry points, evaluated methods, parameters and arities produce errors. Helpers and conditional branches are interpreted only when executed. Successful parsing alone gives no assurance that an output path or another data-dependent branch works. Parser and expansion errors carry source locations. There is a 48-call limit, a default two-million-visit expansion guard, a 100,000-element limit on each decision collection and a 100,000-row limit on dynamic lookup. Eager expansion may exhaust resources earlier. Use process isolation and external time or memory limits for untrusted inputs. See the [remaining gaps](07-gap-analysis.md#remaining-work).

For trusted large inputs, [industrial scheduling](19-industrial.md) uses the Kortral CLI option `--expansion-limit 10000000` or Rust `Template::bind_with_limit`. The budget covers all phases, including output. Individual collection bounds still apply.

The [matrix compiler](20-exchanges.md#hxm-compilation) specializes pure rectangular reads, permutations, interval declarations, duration constraints and route precedences. Names, scalar reduction order and loop visits remain observable. Unrecognized shapes use scalar evaluation. Later writes can materialize the indexed bindings.
