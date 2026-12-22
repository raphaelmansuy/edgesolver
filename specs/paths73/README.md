# Reproduce the path and cover experiments

[Report](../73-paths-and-covers.md) · [Original models and environment](../assessment71/README.md) · [CLI hashes](binaries.txt)

Use the repository root and the Python dependencies from assessment 71. Only the twelve assessment 71 models in `tmp/71` are required. The replay creates the redundant-row control and shuffled files locally. Input hashes refer to decompressed bytes.

## Replay the archived experiment

```sh
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/paths73
"$py" "$d/replay_paths.py"
```

Leave assertions enabled. The script verifies model identities, solver/instance/budget coverage, permutation equivalence, original-space feasibility in SCIP, and an independent matrix and objective calculation using HiGHS and NumPy. It checks consistency against reference values and available incumbents, and compares all candidate bounds on the three targets with [separate rational evaluations](proofs.py). Run `proofs.py` alone to check just those witnesses.

* [net.json](net.json) contains row multipliers from a separate network pricing run on the second joint permutation, remapped by name to the original rows.
* [sets.json](sets.json) contains added row supports and the original and additional row multipliers from a separate run of the cover pricing routine. The checker proves each inequality using only the original rows. Appending the rows uses HiGHS as matrix storage. Replay calls no optimizer for the bound checks.
* The trento1 certificate uses the [saved assessment 71 prices](../assessment71/prices.json). The [control](../transfer72/control.py) proves that deleting the row preserves the feasible region, so the original lower bound applies to both versions.
* A sparse point in [points.json](points.json) omits zeros. Tags identify the build or shuffle. The score is ordered by wins, ties, losses, EdgeSolver only, peer only, neither. It uses the [existing comparison tolerance](../audit67/score.py).

## Run a fresh experiment

Build the parent revision `a74f6f1` separately and put its release executable at `tmp/73/base`. The commands below keep fresh CSVs separate from the archive. The harness also caches solver assignments under `tmp/audit67`.

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/paths73
mkdir -p tmp/audit67 tmp/73
cargo build --locked --release
for s in base highs scip final
do
  binary=target/release/edgesolver
  if [ "$s" = base ]; then binary=tmp/73/base; fi
  "$py" "$d/compare_paths.py" "$s" "$binary" 2,10 >"tmp/73/$s.csv"
done
"$py" "$d/permute.py" target/release/edgesolver >tmp/73/shuffled.csv
```

The development snapshots `dag`, `projection`, `cooled` and `edge` have archived results and assignments. They were intermediate binaries. The published solver is `final`. Times and incumbents can vary with load. To create the original archive, `replay_paths.py --pack` read the per-call caches for **all** snapshots. Ordinary replay only needs the tracked files and input models.

The [serial repeat](repeat.csv) follows the panel. The order is parent, final, final, parent. To rerun it after the commands above, use

```sh
"$py" "$d/repeat_paths.py" tmp/73/base target/release/edgesolver >tmp/73/repeat.csv
```
