# 05 · Validation protocol

[Requirements](README.md) · [Historical results](06-results.md) · [Current measurements](08-evidence.md)

| Gate | Adversarial cases | Acceptance |
|---|---|---|
| H1–H6 | Two range forms, shadowing, empty range, bracket vs lambda, I/O, unsupported hooks, bad indices, malformed tokens | Hand-computed result or explicit error, no ignored constraint |
| E1–E2 | Shared subexpression, repeated leaf, crossing a branch, simultaneous changes, rejection | Every incremental root and cached node agrees with fresh evaluation, including after undo |
| E3–E4 | Tiny maximization, contradiction, early stop, plateau, cardinality, lexicographic ties | Only enumeration, guarded capacity and job-shop proofs certify. Same seed and probe budget reproduce decisions |
| P1 | Last duplicate wins, shortest path beats direct arc, p=1, p=n, tied sites | Compare each exchange against a fresh cost. Compare five graphs to [published optima](https://people.brunel.ac.uk/~mastjjb/jeb/orlib/files/pmedopt.txt) |
| P2 | Singleton, duplicates, ragged or nonfinite data, k=n | Recompute means, coverage, residuals. For Iris k=3 target SSE below 79 with fixed multistart |
| P3 | Return edge, diameter, capacity violation | Independent analytical or enumerated objective and domain checks |

Build release once. Use seeds 0 through 9 and fixed start counts. Record best, median, worst and hits, including unfavorable runs. For an external positive reference r report 100(f−r)/r. This measures deviation, with no claim that this solver established a lower bound. Never mix preprocessing cost with per-move complexity. Wall times, if supplied, are local observations. No comparison with commercial runtimes is supported by this experiment.

Run [the replication script](../scripts/bench.sh) on data prepared according to [provenance](../data/README.md). Tests must also run offline without remote graph files. Development checks include formatting, Clippy with warnings denied, debug and release tests. Beyond this release, evaluate geographical graphs and larger p at fixed time, model size, best-so-far curves and peak memory. Hold out instances before changing proposal policy.

## Reproduce 0.2

Use release binaries, Python 3.10+ with assertions enabled and a fresh output directory. The optional external suite reads public archives under their own terms. The Rust crate contains original fixtures, generated solutions and hashes. No vendor source files or instance archives are included.

```sh
cargo build --locked --release
mkdir -p tmp
python3 scripts/vendor.py --fetch --check-quality --solutions tmp/checked > tmp/checked.csv
python3 -B scripts/speed.py > tmp/paired.csv
scripts/bench.sh
```

Omit --fetch when using cached archives. Use --archives DIRECTORY for a separate cache of the named ZIP files. The fetch URL is https://www.hexaly.com/examples/last/ followed by the stem and .zip. [Manifest](vendor-manifest.json) entries cover the individual source and instance members. Refuse changed contents before execution. Review differences and revalidate results before updating pins. The [public catalog](https://www.hexaly.com/templates) provides example descriptions. The output directory must be new. Omitting --solutions uses temporary files. Quality checking requires each case to meet or improve its recorded objective in its original sense, allowing small floating discrepancies. The larger cases may need longer budgets on slower systems.

The timing script always runs the six same-binary ablations. To add the three historical pairs, supply `--baseline /path/to/0.1/zz-solver` pointing to a separate release build. It is available locally at `tmp/v01/zz-solver` in the development workspace. A fresh package excludes that machine-specific binary. The [timing report](08-evidence.md) describes the design. Compare the multiseed output tmp/results.csv with [the 0.2 snapshot](results-v02.csv).

| Additional regression | Failure being caught |
|---|---|
| [Stream and output tests](../tests/compat.rs) | Wrong branch in nil guard, lost whitespace, caller-local leakage, overwritten output, forged decisions |
| [Operators](../tests/compat.rs) | Constant-table mutation, masked undefined roots, empty active lists, interval absence, jump discontinuities |
| [Capacity](../tests/compat.rs) | Invalid reduced-cost fixing, duplicate variable matches, zero weights, ties and residual reconstruction |
| [Flow insertion](../src/search/flow.rs) and [assignment swap](../src/search/assignment.rs) | Wrong boundary conditions, asymmetric weights, double-counted intersections |
| [Original-file checker](../scripts/vendor.py) | Model-specific output mistakes, implicit index shifts, malformed coverage, incorrect solution scores |
| [Job-shop proof and schedule tests](13-job-shop.md#j6--validation-and-reproduction) | Invalid lower bounds, stale path labels, false timeout proofs, worker reduction errors and incomplete schedules |
| [Learning and certification](14-learning.md) | Unsound clause reuse, restricted repair leaking a bound, incomplete region coverage and mismatched schedules across budgets |
| [Wide machine checks](16-wide.md) and [paired replay](../scripts/wide.py) | Cross-word order loss, incomplete permutations, spurious restricted proofs, changed rollback scores and excessive graph operands |
| [Bottleneck portfolio](18-bottleneck.md) and [scale checks](../scripts/bottleneck.py) | Cycles in reversed or combined orders, displaced reserved tasks, incorrect move estimates, seed sensitivity and incomplete large schedules |
| [Industrial job shops](19-industrial.md) and [independent replay](../scripts/industrial.py) | Cyclic batches, truncated propagation, bad window moves, invalid permutations, budget errors and missing large cases |
| [Dependency-aware search](20-exchanges.md) and [multi-seed replay](../scripts/exchanges.py) | Cross-job cycles, stale dependency labels, worker index remapping, changed visit charges, missing seed pairs and invalid output orders |
| [Job-shop bounds](21-relaxation.md), [small oracles](../src/search/shop/relax.rs) and [audit](../scripts/relaxation.py) | Invalid machine cutoffs, lost job delays, interrupted propagation, contradictory bounds, incorrect status and missing schedules |
| [Square-shop certification](22-congestion.md), [oracles](../src/search/shop/proof/congestion.rs) and [audit](../scripts/congestion.py) | Incorrect optional-task bounds, incomplete rollback, infeasible root windows, mismatched archived schedules and inconsistent stage bounds |
| [Frontend differential tests](../tests/frontend.rs) | Divergent scalar and dense graphs, missed mutations, malformed streams, cross-run contamination, output order, compressed boundaries and side effects |

The [frontend measurement protocol](11-frontend.md#reproduction) requires separate CLI and allocation trials. [Raw artifact digests](frontend/vendor.csv) preserve the expected complete outputs. Recompute the summary with `python3 -B scripts/frontend-report.py`.
