# Reproducing the December 20 assessment

[Return to the assessment](../53-first-principles-assessment.md)

Run from the repository root. The tracked CSVs suffice to recompute the comparisons using Python's standard library.

```sh
python3 specs/assessment/summary.py
```

## Data and environment

The snapshot used revision `934ea0a`, Rust 1.95.0, macOS arm64 and the existing Python 3.12.14 environment at `tmp/market-env/bin/python` with [these packages](../../scripts/market-requirements.txt). The large-instance replay uses a separate Python with openpyxl. Keep Python assertions enabled. Rust diagnostics use the release library directly. No production code was changed.

The inputs below were already cached outside Git. The runners do not fetch or redistribute the original benchmarks or third-party models. A fresh checkout requires the same inputs. Compare names and SHA-256 columns before comparing reruns. Time-based results vary.

| Input | Local location and source |
|---|---|
| MILP and LP | First 12 names in [mip.csv](mip.csv) in `tmp/miplib2017`, remaining 19 in `tmp/suites/miplib2017_extra`, uncompressed `.mps` files. [MIPLIB download](https://miplib.zib.de/download.html). [reference.csv](reference.csv) records the 29 matches in the [official benchmark set](https://miplib.zib.de/set_benchmark.html). The LP runner changes integrality to continuous, writes a fresh MPS and hashes that file. |
| Job shops | [shop.csv](shop.csv) names correspond to `tmp/NAME.in` in Taillard format. [frontier.py](../../scripts/frontier.py) defines the conversion from [SchedulingLab](https://github.com/SchedulingLab/jsp-instances). Large cases use [bottleneck.inputs](../../scripts/bottleneck.py) with `tmp/frontier/jsp.zip`, `tmp/vendor/jobshop.zip` and [paper.xlsx](https://github.com/fjyuraszeck/CP-Benchmark) in `tmp/market-data`. The adapter received the same HXM source as the small cases. |
| CVRP | Seven [CVRPLIB Set X](https://galgos.inf.puc-rio.br/cvrplib/en/instances) files in `tmp/market-data/X-*.vrp`. The distance-only variant drops the fleet objective in a temporary file. [Reference distances](../market/references.csv). The two-objective failure uses `tmp/vendor/A-n33-k5.vrp`. |
| Models | `tmp/vendor/jobshop.hxm` and `tmp/vendor/cvrp.hxm` from the [pinned vendor archives](../vendor-manifest.json). The route CSV hashes the temporary distance model. The original CVRP model hash is `50634046547ea1d8afe07882dabe8f138a62279dc74038efb4931a7b62300f69`. |

## Run the experiments

Write new results into a fresh directory under tmp. Run sequentially. The matched experiment uses recorded EdgeSolver elapsed times and reruns PyVRP only. To match a new routing run, put a copy of compare.py next to the new route.csv and invoke the copy with matched.

```sh
cargo build --locked --release
cargo build --locked --release --example industrial
cargo test --locked --release
python3 scripts/vendor.py --check-quality
mkdir -p tmp
out=$(mktemp -d tmp/assessment.XXXXXX)
for test in mip lp shop route matched
do
    tmp/market-env/bin/python specs/assessment/compare.py "$test" > "$out/$test.csv" || break
done
python3 specs/assessment/large.py > "$out/large.csv"
rustc --edition 2024 -O specs/assessment/pricing.rs --extern edgesolver=target/release/libedgesolver.rlib -L dependency=target/release/deps -o "$out/pricing"
"$out/pricing" > "$out/pricing.csv"
```

The three initially cached million-operation inputs 81, 85 and 88 ran first. The remaining seven ran next. The runner checks any cached copies against the archive conversion. Every order was replayed before the temporary output was discarded. The CSV stores measurements and input hashes, not the permutations. To retain a fresh witness, run the industrial adapter with a new output path as shown in [large.py](large.py).

Both linear runners record the maximum absolute violation over original row bounds, column bounds, integrality and zero. Objective reconstruction uses a relative tolerance of 10⁻⁸ or absolute 10⁻⁶. The summary applies a 10⁻⁶ absolute feasibility threshold and a separate 10⁻⁶ scaled comparison threshold. Empty cells are missing results. A missing dual column on the HiGHS LP side is intentional. The MIP dual field is inapplicable to continuous LPs. CPU wall measurements are seconds. The HiGHS and PyVRP columns cover the solve calls. CP-SAT provides its solver wall time. EdgeSolver uses process duration except in the large adapter.

## Reproduce the diagnostics

The FlatZinc, unbounded LP and bound examples require no external data. The expected correct outcomes are x = 1, Unbounded and a lower bound at most −8,192. The Rust assertion intentionally fails on the assessed revision. The two-objective route example also exits with an error on this revision.

```sh
mkdir -p tmp
out=$(mktemp -d tmp/diagnostics.XXXXXX)
target/release/edgesolver specs/assessment/equality.fzn hxTimeLimit=1
target/release/edgesolver specs/assessment/unbounded.lp hxTimeLimit=1
rustc --edition 2024 -O specs/assessment/bound.rs --extern edgesolver=target/release/libedgesolver.rlib -L dependency=target/release/deps -o "$out/bound"
"$out/bound"
```

With the benchmark cache, inspect the binary variables in [mas74.json](mas74.json) and the partial range in [flugpl.vipr.txt](flugpl.vipr.txt). The saved mas74 assignment is from a second solve with the same objective and integrality error. The search tree and bound can differ from the timed comparison.

```sh
target/release/edgesolver tmp/suites/miplib2017_extra/mas74.mps hxTimeLimit=2
target/release/edgesolver tmp/suites/miplib2017_extra/flugpl.mps --proof "$out/flugpl.vipr" hxTimeLimit=2
target/release/edgesolver tmp/vendor/cvrp.hxm inFileName=tmp/vendor/A-n33-k5.vrp hxNbThreads=4 hxTimeLimit=1
```

## Follow-up measurements

The [after directory](after/) contains development reruns of the four small benchmark groups and the elapsed-time PyVRP control. The original CSVs remain the baseline. All four sets of input hashes match across revisions. See [the follow-up](../54-result-integrity-and-frontier.md) for timing limitations. Recompute it with Python's standard library.

```sh
python3 specs/assessment/summary.py specs/assessment/after
```

To reproduce, run the same four commands under **Run the experiments** using a fresh output directory. For the elapsed-time control use the new routing results. No edits to the baseline are needed.

```sh
cp specs/assessment/compare.py "$out/compare.py"
tmp/market-env/bin/python "$out/compare.py" matched > "$out/matched.csv"
python3 specs/assessment/summary.py "$out"
```

### Check the proof against the input

The [proof replay](check_proof.py) requires HiGHS, a default-feature release build, the cached MPS and the external [SCIP VIPR checker](https://github.com/scipopt/vipr/tree/35f6fbf69e2765ebb8a195cf53c04d0d24f7f10c). The recorded run used checker revision `35f6fbf69e2765ebb8a195cf53c04d0d24f7f10c`. Pass the path to its compiled `viprchk` executable as the first argument.

```sh
cargo build --locked --release
tmp/market-env/bin/python specs/assessment/check_proof.py tmp/viprchk
```

The script reads the MPS independently, compares the VIPR objective, integer indices, finite row and variable sides, and checks the solution against the JSON decisions before invoking the checker. It expects the exporter’s layout and a zero-offset minimization model. The [record](after/proof.json) contains both SHA-256 digests and the checker's verdict. Equivalent trees can produce different hashes. The script discards its temporary proof. To retain one, pass a new output filename to the CLI as shown above.
