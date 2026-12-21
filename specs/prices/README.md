# Reproducing the structured MILP comparison

[Results and mathematical arguments](../61-milp-structured-bounds.md) · [Input data](../assessment/README.md#data-and-environment) · [Build digests](binaries.sha256)

Run `python3 specs/prices/score.py` at the repository root for the standard-library audit. It checks instance hashes against the prior panel, reported primal errors, consistency with available objectives, the independent checks and coverage of the fixed limits. An empty score means the solver did not return that quantity.

## Fresh runs

The panel used the existing Apple M4 Max environment, HiGHS 1.16.1 and SCIP 10.0.2. Install the [benchmark dependencies](../capacity/README.md). Build the CLI with `cargo build --release --locked` in separate checkouts of `4024694` and this revision. Save the baseline as `tmp/general/quota` and the candidate as `tmp/general/forest`. Keep the current candidate as `target/release/edgesolver` for the VIPR replay.

```sh
for seed in 0 1
do
  python specs/general/run.py quota forest --seconds 2 --jobs 3 --seed "$seed" > "tmp/forest$seed.csv"
done
python specs/general/run.py forest quota --seconds 2 --jobs 1 --seed 0 --only eil33-2 ran14x18-disj-8 > tmp/repeat0.csv
python specs/general/run.py forest quota --seconds 2 --jobs 1 --seed 1 --only binkar10_1 neos-3083819-nubu ran14x18-disj-8 > tmp/repeat1.csv
python specs/general/oracle.py quota forest > tmp/exact.csv
python specs/prices/verify.py tmp/general/forest > tmp/witness.json
python specs/prices/relax.py > tmp/relax.json
python specs/assessment/check_proof.py tmp/viprchk > tmp/proof.json
```

The fresh runs write to scratch files to preserve the original measurements. Keep assertions enabled. The paired runner rotates the solver order and checks original objectives, integrality and feasibility. Peer comparisons and the auxiliary LP checks use separate solves. The independent scripts use pinned input structure and no solver internals. The recorded route prices can be validated without reproducing the native simplex pivots.

For the diagnostic executables follow [the fixed-work instructions](../capacity/README.md#compare-fixed-amounts-of-work) with labels `quota` and `forest`. The following commands replay the archived limits with no time deadline.

```sh
python specs/prices/score.py --matched > tmp/matched.csv
python specs/prices/score.py --matched --endpoints > tmp/endpoints.csv
```

## Measurement history

The numeric suffix is the seed. Each experiment used the same previous build and peer solvers. The stages are cumulative, so the timing differences include interactions. Only the last two integrated builds have full panels. The first invocation of some development builds took longer than the nominal limit. In particular, the intermediate `phase` run took 3.30 seconds on one network trial. The archive retains those measurements.

| Build | Change or check |
|---|---|
| groups | Common resource and private relief |
| subset | Root LP support rounding |
| walks | Time-expanded pricing with route reconstruction |
| mixed | Flow and equipment substitutions on static shores |
| cyclic | Cyclic stock enumeration and an experimental cut cleanup |
| phase | Periodic differences, static shores, no cold cut cleanup |
| prices | Adaptive flow shores with basis compaction |
| forest | Multi-source fixed-charge flow and final integration |
| repeat | Reverse CLI order and run each timed loss in isolation |
| matched | Same node limits including the previous regression cases |
| endpoints | Replay both node counts from the remaining serial loss |
