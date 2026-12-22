# December 2026 comparison and replay

Run from the repository root. The assessment used the local experiment 93 release artifacts on Apple M4 Max, with changes after b3df7de still in the working tree. The base revision alone does not reproduce them. [Hashes](freeze.txt) identify both the CLI and the Rust library linked into the timer. The pinned revision in freeze.py is for screening previous model names. See [experiment 86](../assessment86/README.md) for the catalog snapshots and [experiment 93](../transfer93/README.md) for the shared environment. Assertions must be enabled.

## Replay without timed search

Use Python 3.12 with highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2 and NumPy 2.5.5. The two environment paths below are local examples. Fetching the models requires network access only on a cache miss.

```sh
set -eo pipefail
d=specs/assessment94
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
bash "$d/fetch.sh"
curl -fsSL https://miplib.zib.de/WebData/instances/beavma.mps.gz | gzip -dc >tmp/94/beavma.mps
"$py" "$d/audit.py" | diff -u "$d/results.txt" -
"$py" "$d/audit.py" --long | diff -u "$d/results-long.txt" -
"$py" "$d/contrast.py" | diff -u "$d/contrast.txt" -
"$py" "$d/rounding.py" | diff -u "$d/rounding.csv" -
"$py" "$d/support.py" | diff -u "$d/support.csv" -
```

The replay verifies schedules, model hashes, sparse assignment keys, original-space SCIP checks, independent numerical residuals and objectives, and screens lower bounds against reference values and incumbents. Gap stops are relabeled in memory and the CSV retains native status. Pair counts in contrast.txt are Edge wins, ties, losses on shared outputs, then Edge alone, peer alone and neither. Retrospective removal of late results cannot recreate what a timed interrupt would return.

The rounding test fixes each discrete decision to its nearest integer with continuous values unchanged. The separate beavma record checks a historical failure mode. For lower bounds, support.py applies [exact rational pricing](../transfer88/prove.py) to saved row multipliers and to the zero vector. With row intervals and variable boxes it minimizes each row multiplier times its row interval, then each reduced cost times its column interval, adding the objective offset. An integral objective permits rounding the resulting lower bound up. Exact arithmetic concerns the imported binary64 model. A blank support field means no finite reported bound. False means this witness did not establish the reported number.

## Generate a new comparison

Use a scratch copy to avoid replacing the archived evidence. The optional freeze step needs both historical HTML files and the pinned Git revision. The supplied panel and MPS hashes suffice if the live collection changes.

```sh
"$py" "$d/freeze.py" | diff -u "$d/panel.csv" -
cargo build --release --lib --bin edgesolver
rustc --edition 2024 -O "$d/loaded.rs" --extern edgesolver=target/release/libedgesolver.rlib -L dependency=target/release/deps -o tmp/94/loaded
"$py" "$d/audit.py" --run >"$d/runs.csv"
"$py" "$d/audit.py" --pack >"$d/results.txt"
"$py" "$d/audit.py" --long --run >"$d/runs-long.csv"
"$py" "$d/audit.py" --long --pack >"$d/results-long.txt"
"$py" "$d/contrast.py" >"$d/contrast.txt"
"$py" "$d/rounding.py" --build >"$d/rounding.csv"
"$py" "$d/support.py" --build >"$d/support.csv"
"$py" "$d/proofs.py" >"$d/proofs.csv"
```

The follow-up uses three deliberately selected cases from the five-second run. Rebuilding price witnesses uses up to eight seconds per continuous relaxation with HiGHS. The proof attempt separately runs the CLI with a five-second limit and requires tmp/viprchk for a successful export. [Indicator checks](../assessment86/indicators.py) require the original experiment 86 files. Timing varies across executions. No solver receives the archived assignments, reference objectives or offline prices.

For the post hoc one-node controls, run `"$py" "$d/root.py"` and compare with [root.csv](root.csv). These are separate diagnostic calls, outside the timed comparison. They require the same solver versions for the specific cut and iteration counts.
