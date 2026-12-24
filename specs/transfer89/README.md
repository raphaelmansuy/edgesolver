# Reproduce experiment 89

Use the repository root, release toolchain and Python environment of [experiment 88](../transfer88/README.md). Keep Python assertions enabled. This comparison uses HiGHS 1.16.1 and SCIP 10.0.2 via highspy and PySCIPOpt. It reuses the original MPS files under tmp/86, tmp/87 and tmp/88. Fetch those panels first if needed.

## Replay the saved evidence

```sh
set -eo pipefail
d=specs/transfer89
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
shasum -a 256 -c "$d/final-lock.txt"
bash "$d/fetch.sh"
for name in bench89 regressions layout recheck proof; do
  output=$name
  if [ "$name" = bench89 ]; then output=results; fi
  "$py" "$d/$name.py" | diff -u "$d/$output.txt" -
done
```

The replay checks model SHA-256, call schedule, status consistency, and the sparse decisions stored in the three compressed witness archives. SCIP checks each point on the original model. NumPy checks the HiGHS matrix separately, including row activities, integrality, column bounds and objective. A reported lower bound must be consistent with the best available plan and catalog reference. Only the values explicitly covered in [proof.txt](proof.txt) have an additional rational certificate. Replay uses the imported binary64 numbers exactly. Generating new LP prices with `proof.py --build` is optional. It uses a separate single-threaded continuous HiGHS solve with five seconds per model. A tiny negative reduced cost invalidates a finite certificate at an infinite upper bound. If the first price vector fails and a column is open on one side, a second solve gets up to 12 seconds. Its objective coefficient is decreased by 1e−6 for open upper endpoints and increased by 1e−6 for open lower endpoints. Only the original objective, bounds and matrix are used in the rational verifier. The disjoint-flow proof reconstructs its own pairs and capacities from rows. The packing proof reuses the independently generated LP witness from experiment 88.

## Repeat the experiment in a scratch copy

The final source differs from the measured candidate by one Clippy cleanup in the gate objective loop and test-only additions. To reproduce the timed solver in a scratch copy, run `git apply -R specs/transfer89/lint.patch` and verify `lock.txt`. For the final release use `final-lock.txt` and run `"$py" "$d/smoke.py"` after building to check all three target metrics at each seed. The parent includes the previous uncommitted experiments. To reproduce that parent in another copy of the final source run `git apply -R specs/transfer89/change.patch`. The new unused modules are unreachable in that build. Check against `specs/transfer88/final-lock.txt`. Build both with `cargo build --release --locked` and copy their executables to tmp/89/edge and tmp/89/base. The measured SHA-256 values are in [run.log](run.log). The final binary is identified in [smoke.txt](smoke.txt).

```sh
"$py" "$d/bench89.py" --run > "$d/runs.csv"
"$py" "$d/bench89.py" --pack > "$d/results.txt"
"$py" "$d/regressions.py" > "$d/regressions.txt"
for name in layout recheck; do
  "$py" "$d/$name.py" --run > "$d/$name.csv"
  "$py" "$d/$name.py" --pack > "$d/$name.txt"
done
```

The panel is fixed in [panel.csv](panel.csv). Rebuilding it with `python3 specs/transfer89/freeze.py` requires the pinned HTML snapshots and Git revision from experiment 86. The selection excludes prior panels and exact historical names, ranks by salted hash inside four nonzero-count bands and prefers unobserved family proxies. Group names and alphabetic prefixes are imperfect proxies. Three instances have an explicit overlap flag. The 12 catalog objectives were checked against the MIPLIB detail pages. For example, [rentacar](https://miplib.zib.de/instance_details_rentacar.html) has more displayed digits than the catalog. Scores use the frozen catalog precision.

## Interpret measurements

All primary solver calls run serially in rotating order at a nominal two seconds. Both external engines have a four-thread cap. Kortral uses the default release CLI. The raw seconds field includes process startup and parsing for Kortral and the optimize call for each library. Wall includes driver reads, validation and witness writing. Timing is imperfect and repeated seeds share a model. The six entries in each pair score count wins, ties, losses, Kortral only, peer only and both missing. The error metric is absolute distance to reference divided by max(1, absolute reference), capped at one. Missing values cost one. Native HiGHS optimal statuses with relative gap above 1e-6 are scored as gap stops.

The permutation test checks model signatures before solving, then verifies assignments in the original variable names. It shuffles row declarations and column blocks separately, keeping integer markers intact. The reverse pass includes the three targets and all model-seed pairs with a loss or a lost plan or bound at relative tolerance 1e-6. In recheck.txt the two signs after the seed compare primal and dual respectively. Positive means a win for the candidate. Values follow in parent and candidate order. Selection on losses makes that pass diagnostic. Keep it out of the primary totals.
