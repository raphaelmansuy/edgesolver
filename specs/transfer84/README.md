# Reproduce experiment 84

[Findings](../84-priced-columns.md) · [Main comparison](summary.txt) · [Sensitivity](effects.txt) · [Independent optimality proof](proof.txt) · [Strict deadlines](layout.txt)

Run from the repository root in a scratch checkout. Follow [experiment 83](../transfer83/README.md) for the previous 72 inputs, catalog snapshot and Python environment. Measurements used macOS arm64, Apple M4 Max, Rust 1.95, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2, Python 3.12 and NumPy 2.5.5. Use assertions. The [two executables](binaries.txt) are the final normalized build of 6b9f534 and the new release. No external solver is linked into the Rust implementation.

## Recreate the panel

Use the previous catalog screen through 1.5 million nonzeros with the history and hashes at 6b9f534. This exhausts its remaining eligible names. Family prefixes are a coarse proxy for independence. Keep the ten new MPS files compressed. The runner materializes one per worker outside the clock.

```sh
set -eo pipefail
mkdir -p tmp/84 tmp/audit67
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/transfer84
"$py" - <<'PY'
from pathlib import Path
import subprocess
s = Path("specs/assessment71/freeze.py").read_text()
s = s.replace("9d7cace97c7c16976e6e214b64afa77f6813a4c4", subprocess.check_output(["git", "rev-parse", "6b9f534"], text=True).strip())
s = s.replace("(150000, 350000)", "(150000, 350000), (350000,750000), (750000,1500000)")
s = s.replace("    assert count == 3", "").replace("count == 3", "count == 9999")
Path("tmp/84/list.py").write_text(s)
PY
"$py" tmp/84/list.py tmp/unseen/set.html | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/84/$name.mps.gz"
  gzip -t "tmp/84/$name.mps.gz"
done
```

## Replay the evidence

```sh
"$py" "$d/verify84.py" | diff -u "$d/summary.txt" -
"$py" "$d/prove.py" | diff -u "$d/proof.txt" -
"$py" "$d/repeat84.py" | diff -u "$d/retests.txt" -
"$py" "$d/repeat84.py" --long | diff -u "$d/long.txt" -
"$py" "$d/layout.py" | diff -u "$d/layout.txt" -
"$py" "$d/generated.py" | diff -u "$d/generated.txt" -
"$py" "$d/effects.py" | diff -u "$d/effects.txt" -
```

The [shared verifier](../assessment71/replay.py) checks digests, original-space SCIP feasibility, objective and numerical matrix residuals using HiGHS. Its reference checks of reported dual bounds are consistency tests. [prove.py](prove.py) gives a separate integer proof of nw04. Its price proposal can differ between HiGHS builds, changing state counts. The generated tests have a separate exact minimum-cost oracle. Witness archives omit zeros.

## Rerun measurements

Build the parent release in a separate checkout and supply it as tmp/83/scaled. Regenerating the files overwrites experimental outputs in the scratch checkout. Run the release tests after the performance runs.

```sh
cargo build --release --locked
cp target/release/kortral tmp/84/full
"$py" "$d/run84.py" tmp/83/scaled base highs scip >"$d/peers.csv"
"$py" "$d/run84.py" tmp/84/full edge >"$d/edge.csv"
"$py" "$d/verify84.py" --pack >"$d/summary.txt"
"$py" "$d/prove.py" >"$d/proof.txt"
"$py" "$d/repeat84.py" tmp/83/scaled tmp/84/full >"$d/repeat.csv"
"$py" "$d/repeat84.py" --pack >"$d/retests.txt"
"$py" "$d/repeat84.py" --long tmp/83/scaled tmp/84/full >"$d/long.csv"
"$py" "$d/repeat84.py" --long --pack >"$d/long.txt"
"$py" "$d/generated.py" tmp/83/scaled tmp/84/full >"$d/generated.csv"
"$py" "$d/layout.py" tmp/84/full >"$d/layout.csv"
"$py" "$d/sweep.py" >"$d/sweep.csv"
"$py" "$d/effects.py" >"$d/effects.txt"
cargo test --release --locked --no-fail-fast -- --test-threads=1
cargo clippy --release --locked --all-targets -- -D warnings
```

The main campaign used the [inherited driver](../audit67/run.py) with two worker processes, peer thread limits of four and seed zero. Peers use native time limits after input loading. Kortral uses a CLI limit, and its seconds column includes process launch, parsing and output. Wall also includes runner overhead and checks. Only layout.py imposes a strict external two-second deadline, with 1.55 internal seconds. A win line reports wins, ties, losses, Kortral only, peer only and both missing, in order. The historical 64 controls compare Kortral versions only.

The two-second retest runs AB and BA serially. The ten-second retest dispatches both builds to two workers. In the original campaign, diagnostics and compilation overlapped some measurements. Retest data are exploratory and timed results can vary. An initial launch lost the long-budget flag in child processes and reused short-budget witness names. Both retest sets were discarded and regenerated with explicit budgets and disjoint names. The replay scripts check budgets, job order and assignments. The primary file was separate throughout.

The fixed-work benchmark compiles both coordinate updates against the current LP arithmetic. It uses the same presolved input, 160 first-order iterations and seven alternating measurements per method. It times the coordinate pass alone. Layout tests use the existing deterministic row and column permutations with a full matrix signature check. The generated cases use 12 random seeds with a singleton fallback for each row, 4,096–4,349 columns, 12–14 rows and two representations per seed. They test the method inside its intended class.
