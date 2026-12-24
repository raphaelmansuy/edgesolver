# 11 · Model compilation and result materialization

19 December 2026 · [Language](02-hxm.md) · [Engine invariants](03-engine.md) · [Previous search study](10-cache-performance.md) · [Summary CSV](frontend/summary.csv) · [Differential tests](../tests/frontend.rs)

## What a user waits for

The largest end-to-end improvement on an unchanged Hexaly template was **15.31×** on RBG443 at 1,000 probes. At 100,000 probes the same instance improved **1.48×** and the tour cost fell from 6,816 to 4,180 as the search budget increased. Both builds returned the same tour at each budget. The 100,000-item knapsack improved **12.72×** and retained the independently certified optimum of **40,686,622**.

The baseline is the Kortral source after the [search and cache work](10-cache-performance.md). Both executables are independent Rust implementations of the supported HXM subset. The comparison measures the effect of this change within Kortral. It supplies no runtime comparison against the commercial Hexaly engine.

### Unchanged scripts

[Raw CLI observations and output hashes](frontend/vendor.csv) cover seven measured process pairs per row after one warm-up pair. Times are medians in milliseconds. Ratios divide the two medians. The range spans the smallest and largest individual paired ratios. All rows used 100,000 probes as the ceiling except the two explicitly marked. The two RBG443 rows share one input.

| Template and instance | Objective | Before ms | After ms | Speedup | Paired range |
|---|---:|---:|---:|---:|---:|
| Knapsack 10,000 | 4,092,641 | 30.92 | 5.86 | 5.28× | 4.64–5.63 |
| Knapsack 100,000 | 40,686,622 | 314.34 | 24.71 | 12.72× | 12.29–13.31 |
| ATSP RBG443, 1,000 probes | 6,816 | 133.94 | 8.75 | 15.31× | 14.67–17.01 |
| ATSP RBG443 | 4,180 | 350.31 | 237.46 | 1.48× | 1.43–1.52 |
| QAP TAI50A, 10,000 probes | 5,543,496 | 9.97 | 6.44 | 1.55× | 1.49–1.64 |
| QAP ESC32A | 156 | 14.95 | 13.50 | 1.11× | 0.98–1.16 |
| Job shop LA01 | 666 | 4.39 | 4.28 | 1.03× | 0.87–1.19 |
| Job shop LA11 | 1,222 | 5.93 | 5.72 | 1.04× | 0.99–1.19 |
| Flow shop TAI20×5 | 1,278 | 35.25 | 35.56 | 0.99× | 0.98–1.02 |
| Facility location PMED1 | 5,819 | 24.86 | 14.17 | 1.75× | 1.70–1.84 |
| K-means Iris, k = 3 | 78.940841 | 7.95 | 6.59 | 1.21× | 1.12–1.24 |
| CVRP A-n32-k5 | 5 vehicles, 784 | 267.45 | 267.60 | 1.00× | 0.98–1.03 |

For the flow shop and CVRP, the medians moved slightly backwards and the observed ratios straddle one. The small job shops also overlap one. Treat these as inconclusive. Earlier improvements to search already brought job-shop solve time below most of the process overhead. Repeated measurements of one seed measure variability, not generalization across instances.

### Where the time and allocations went

[Phase observations](frontend/vendor-phases.csv) isolate the 100,000-item knapsack. These are separate in-process measurements starting with resident text. Solve includes the final independent graph check. The original solve also creates the decision map. Render includes script teardown. JSON measures serialization to memory or a buffered sink. Small JSON writes can be slower and the fixed buffer uses more bytes than a small string.

| Phase | Before ms | After ms | Before allocation requests | After requests | Before requested bytes | After bytes |
|---|---:|---:|---:|---:|---:|---:|
| Parse, read, lower and bind | 219.700 | 3.883 | 4,301,158 | 504 | 308,356,383 | 16,155,174 |
| Search and verify | 19.027 | 10.628 | 109,164 | 68 | 28,101,178 | 11,093,104 |
| Render script result | 64.540 | 1.257 | 774,515 | 24 | 49,547,904 | 1,180,233 |
| Encode JSON | 1.920 | 2.158 | 15 | 1 | 4,194,176 | 65,536 |
| **All four phases** | | | **5,184,852** | **597** | **390,199,641** | **28,494,047** |

That is **56.6×** faster preparation, **51.3×** faster rendering, **8,685×** fewer allocation requests and **13.7×** fewer requested bytes across the four phases. The result still contains 100,000 named decisions, 2,089,091 bytes of JSON and a 367,435-byte file. Measured phase medians do not add up to process elapsed time. The [allocator adapter](../scripts/frontend.rs) counts alloc, alloc_zeroed and the new size of realloc in a separate run. These are cumulative requests. They do not measure peak resident memory, cache misses or physical memory bandwidth.

## Can a full run improve 1,000×?

A 1,000× improvement on the baseline 314.34 ms knapsack would require everything to finish within **0.314 ms**. Just the new search and verification take 10.63 ms. Even at zero preparation and publication cost, retaining that solve time limits this comparison to about 30×. A shorter search deadline would change the experiment. A practical route to three orders of magnitude is to find a workload dominated by avoidable superlinear work.

### Separate stress experiments

These two models are original examples written for this experiment. Each used three measured process pairs plus a discarded warm-up pair. See [process observations](frontend/stress.csv) and [allocation observations](frontend/stress-phases.csv).

| Model | Before ms | After ms | Ratio of medians | Individual ratios | Cumulative requested bytes |
|---|---:|---:|---:|---:|---:|
| [Order manifest](../examples/cumulative.hxm), vendor KP100000 data | 5,569.51 | 95.662 | 58.22× | 57–62× | 399.97 GB → 49.92 MB |
| [Synthetic rate card](../examples/rate_card.hxm), 12,000 devices | 10,903.44 | 5.162 | **2,112×** | 1,193–2,340× | 768.12 GB → 1.15 MB |

The manifest computes two running totals and prints 62,409 selected orders. Reading an element of either scan previously cloned a 100,000-element sequence. With q reads over n entries, the copy cost grew as Θ(qn). Direct reads reduce that part to Θ(q), with Θ(n) storage for the scans. The checker recomputes every running total, the capacity and the certified objective.

The synthetic tariff has five bands spanning two million possible usage values. Previously each of 12,000 reads requested a fresh copy of about 64 MB. The entire old run therefore requested about 768 GB in short-lived allocations. The new implementation keeps five endpoints and prices. It performs O(b + q log b) construction and lookup work for b bands, plus the ordinary reduction. Both builds enumerate the same two choices and select the fixed contract at 360,000,000 cents. The checker evaluates the tariff with explicit inclusive thresholds. The large ratio comes from removing repeated copies in preprocessing on a deliberately adverse workload. **No unchanged vendor example reached 1,000×.**

## Compiler contract

1. **Prove the layout before specializing.** [Dense lowering](../src/hxm/dense.rs) recognizes one-dimensional Boolean declarations and one- or two-dimensional numeric stream reads. Require positive invariant extents from zero, unfiltered distinct induction variables in index order, a fresh global destination and an unshadowed reader. A matrix costs r + rc expansion ticks, matching the nested loops. Empty, dependent, shifted and filtered domains take the ordinary path. Token conversion rejects nonfinite doubles and integers outside ±(2⁵³−1). The scalar and batch readers share conversion and whitespace consumption.
2. **Keep a single numeric representation.** A dense constant cell uses a row-major binary64 array. Dynamic whole-table references share an immutable array with the model. A fixed row with a dynamic column receives a separate cached row for the flow-shop recognizer. The first unsupported access or write expands the affected binding to ordinary indexed storage. Existing graph references retain their snapshot. Lookup sites evaluate index expressions once and in source order.
3. **Maintain the graph dependencies.** A matching full-range weighted Boolean sum retains ordered decision IDs and shared coefficients in one dot-product node. Both operand orders are accepted. Preserve the original multiplication and summation order, including zero coefficients. Two such sums reduce the knapsack graph from 5n + 4 nodes to n + 4. The [capacity kernel](../src/search/kernels.rs) still checks identity, domain, integer range and bound conditions. With generic search a changed bit still forces a complete sum traversal. Diagnostic node visits can change with graph shape.
4. **Pay for reverse edges on demand.** The [model](../src/model.rs) builds the sparse transpose once when incremental search asks for it. Two flat vectors replace per-node growable lists. Count edges, prefix-sum the counts, then fill backwards using the same offsets as write cursors. Repeated operands remain valid. Full evaluations and direct kernels need no reverse index. Appending nodes invalidates the cached index.
5. **Keep sequences immutable.** A fixed integer index reads an explicit sequence or list by position in O(1). Bounds and optional-list activity checks still apply. [Step arrays](../src/hxm/sequence.rs) hold increasing exclusive ends and numeric values, with a two-million-element logical length limit. Lookup uses binary search for the first end greater than the index, including for decision-dependent indices. Static invalid accesses error. A dynamic invalid index yields the usual undefined marker so a conditional can mask it. Operations enumerating all members still pay for the logical length.

## Result integrity

[Search](../src/search.rs) validates the incumbent against the original compiled graph. The owner of the checked assignment also owns the script, so rendering consumes exactly those values. Output expressions added later evaluate only the appended nodes. A list or set snapshot is computed at most once per collection identity in a script. The two types have disjoint cache keys. A caller-supplied decision map still undergoes domain, permutation, coverage and feasibility checks. Infeasible and unknown results skip the output function.

For a full zero-based loop printing indices filtered by a Boolean decision's value, the compiler can write selected integers and a literal suffix directly to the open stream. The filter, receiver, body and bounds must match the checked shape. A helper call, indirect subscript or additional statement falls back to the interpreter. General print statements reuse scratch space. The file is created exclusively after rendering succeeds. The CLI retains one complete script file buffer, and streams JSON through a 64 KiB buffer. File publication and stdout are separate operations.

Decision names occupy one text buffer with ranges. For one complete Boolean vector, decimal suffixes have a useful order. Every digit sorts before the closing bracket, so `x[10]` precedes `x[1]`. A postorder walk of decimal prefixes emits keys in map order using constant auxiliary space and linear work. Other shapes sort borrowed name/value pairs in O(n log n) comparisons with O(n) temporary space. The [tests](../tests/frontend.rs) compare pretty JSON against the map API at powers of ten, partial final levels and mixed declarations.

## Library use

```rust
use kortral::{hxm::Template, Result};

fn main() -> Result<()> {
    let template = Template::parse(
        "function model(){ x <- int(0,n); maximize x; }
         function output(){ println(x.value); }"
    )?;
    for n in [3., 8.] {
        let globals = [("n".to_owned(), n)].into();
        let script = template.bind(&globals, &Default::default(), None)?;
        let options = script.options.clone();
        let result = script.execute(&options)?;
        assert_eq!(result.solution.objectives, [n]);
        assert_eq!(result.output.unwrap().console, format!("{n}\n"));
    }
    Ok(())
}
```

A template shares only parsed syntax on the calling thread. Each binding gets fresh data, options and mutable scopes. For delayed rendering, call `script.solve(&options)`, inspect `solved.solution()`, then consume it with `solved.finish()`. Use `result.solution.decisions.iter()` for borrowed names in declaration order. For multiple searches on one numeric model or an owned name map, the existing `hxm::compile` and `kortral::solve` functions remain available. The CLI measurements include a fresh parse on every invocation.

## Reproduction

Apple M4 Max, macOS 27.2.1, rustc 1.95.0, aarch64-apple-darwin, Cargo release defaults, seed zero, one worker, default starts. Both builds used identical locks and an effectively inactive 3,600-second limit with an external 120-second timeout. The [runner](../scripts/frontend.py) uses a new process and a new file on every trial, alternating launch order. The wall clock includes launching, reading files, compiling, solving, internal verification, rendering, writing the file, collecting stdout and stderr, and process exit. It excludes compilation of Rust, Python's validation and explicit disk synchronization. There was no filesystem cache flush. Trial zero is retained for inspection and excluded from medians.

The final regression run passed 72 Rust tests in each of debug and release, 33 original quality checks, 12 [additional one- and four-worker cases](cache/additional.csv) with identical results to the earlier run, and the 160-run [location and clustering suite](05-validation.md).

The [vendor checker](../scripts/vendor.py) reconstructs feasibility and objective from the instance and output, including a fractional upper bound for the large knapsacks. Each configuration checks one reference result, then requires byte identity for every pair and repeat, including the warm-up. Console comparisons normalize the fresh output path. The [manifest](vendor-manifest.json), [additional job-shop hashes](../scripts/cache_inputs.py) and extra hashes in the runner pin archive members. [Quality replay](frontend/quality.csv) uses the ordinary vendor budgets separately.

First reverse the [congestion delta](congestion/changes.patch), then the [relaxation delta](relaxation/changes.patch), then the [exchange delta](exchanges/changes.patch), then the [industrial delta](dense/changes.patch), then the [bottleneck delta](bottleneck/changes.patch), then the [wide scheduling delta](wide/changes.patch), the [learning delta](learning/changes.patch) and then the [job-shop delta](shop/changes.patch) in a scratch copy to restore the measured build, including its historical JSON fields. Then reverse the [front-end delta](frontend/changes.patch) in another copy to recover the baseline. Run from the repository root with the public ZIP cache populated as described in [validation](05-validation.md). Use a new temporary copy for the baseline.

```sh
mkdir -p tmp
after=$(mktemp -d tmp/post-front.XXXXXX)
cp -R Cargo.toml Cargo.lock src "$after"
(cd "$after" && git apply --no-index -R ../../specs/congestion/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/relaxation/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/exchanges/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/dense/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/bottleneck/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/wide/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/learning/changes.patch)
(cd "$after" && git apply --no-index -R ../../specs/shop/changes.patch)
base=$(mktemp -d tmp/pre-front.XXXXXX)
cp -R Cargo.toml Cargo.lock "$after/src" "$base"
(cd "$base" && git apply --no-index -R ../../specs/frontend/changes.patch)
cargo test --locked --release
cargo build --locked --release
python3 -B scripts/vendor.py --check-quality > tmp/front-quality.csv
python3 -B scripts/frontend.py "$base" tmp/front --after "$after"
python3 -B scripts/frontend.py "$base" tmp/front --after "$after" --stress --trials 3
python3 -B scripts/frontend-report.py tmp/front > tmp/front-summary.csv
```

Source signatures hash each sorted relative file name, a zero byte and the file contents for Cargo.toml, Cargo.lock and `src/**/*.rs`. The runner prints both. The recorded baseline is `156b25e5bd10e4ad90559ea5613c0875d9bc921a2f682a6b73b4034746ae2190`. The new source is `18b601c8fc2706410e2a5c475f4fb8197bfefd23560d1bdf1dc671653eb728be`.
