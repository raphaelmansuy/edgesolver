# Reproducing the inventory and assignment experiments

[Study](../60-milp-inventory-and-assignment.md) · [Data and environment](../assessment/README.md#data-and-environment) · [Binary fingerprints](binaries.sha256)

Run from the repository root with assertions enabled. The comparison used an Apple M4 Max with Rust 1.95.0, HiGHS 1.16.1 via highspy and SCIP 10.0.2 via PySCIPOpt. See the [previous setup](../capacity/README.md) for paths and solver dependencies. Only the analysis scripts require the external optimizers.

## Inspect the archive

```sh
python3 specs/chain/score.py
```

This uses the standard library. Every timed file has an input digest, seed, nominal time limit, status, measured time, bound and independent error for each available solution. Empty values indicate missing results. The script checks these against the [prior hashes](../dual/report0.csv), the best available feasible value on that row and [known objectives](../assessment/reference.csv). A consistency check cannot establish an arbitrary solver's lower bound.

To verify the integer witness independently with the original files, run `python specs/chain/verify.py --replay`. It uses highspy as an MPS reader, requires NumPy, and does not call any optimizer. It recomputes the exact lower bound from the saved integer multipliers and again evaluates every assignment permutation.

## Rebuild and measure

Build the baseline from `c5391dc` and the candidate from the revision containing this file. In each checkout run `cargo build --release --locked`. Keep the resulting CLI files as `tmp/general/paths` and `tmp/general/quota` in the analysis tree. Local toolchains and checkout paths can change the hashes.

```sh
for i in 0 1
do
  python specs/general/run.py paths quota --seconds 2 --jobs 3 --seed "$i" > "tmp/panel$i.csv"
  python specs/general/run.py quota paths --seconds 2 --jobs 1 --seed "$i" \
    --only $(python specs/chain/score.py --targets "$i") > "tmp/repeat$i.csv"
done
python specs/chain/verify.py tmp/general/quota > tmp/integer-checks.json
python specs/general/oracle.py paths quota > tmp/oracle.csv
python specs/dual/witness.py tmp/general/quota > tmp/dense.json
python specs/assessment/check_proof.py tmp/viprchk > tmp/proof.json
```

For fixed node limits use [the diagnostic Rust example](../capacity/nodes.rs) from each revision, following the [work comparison instructions](../capacity/README.md#compare-fixed-amounts-of-work) with labels `paths` and `quota`. Run `python specs/chain/score.py --matched > tmp/matched.csv`. This reads the archived node counts and uses the smaller count in each pair. It disables the time limit and checks returned points using a separate MPS reader. Equal node allowances can involve different amounts of LP work. Use `python specs/chain/score.py --matched --endpoints > tmp/endpoints.csv` to repeat both observed node counts for every residual timing loss.

## Development history

The suffix 0 or 1 is the seed. Each intermediate binary was compared to the same baseline and peers. The files record cumulative changes and some rejected intermediate results. Since the changes accumulated, these comparisons cannot isolate every component's contribution.

| Label | Experiment |
|---|---|
| lu | Sparse cancellation fix alone, full first seed |
| stock | Inventory lower bound alone after LU repair |
| spans | First construction, candidate validation rejected the plan |
| carry | Corrected validation and wide equality root scheduling |
| balance | Extra marginal cut rounds without restoring the earlier basis |
| lift | Exact search on the lifted assignment |
| tail | Branch from the saved basis, polish inventory interval endpoints |
| chain | First integrated two-seed panel |
| detour | Reprice bounded network installations and reroute |
| repair | First restricted packing search and continuous box correction |
| expand | Expand cheap packing groups and allow small periodic offsets |
| refined | First integrated repairs and the node limit test in matched.csv |
| quota | Final comparison including node reservations |
| repeat | Reverse build order, one benchmark job at a time. Some seed 0 runs overlapped separate node diagnostics |
| final-matched | No deadline, common node allowance |
| endpoints | Both node limits from each reversed timing loss |

The integer checker constructs the additional Loue rows directly in the original coordinates, solves the augmented LP using HiGHS, then prices every residual coefficient over its finite variable box with Python integers. For the assignment model it evaluates every permutation in batches. The [witness file](witness.json) records the nonzero original columns by zero-based MPS position. The verifier rechecks the box, integrality, every row and the objective of the CLI results on both seeds.
