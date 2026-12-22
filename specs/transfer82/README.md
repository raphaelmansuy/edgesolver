# Reproduce experiment 82

[Analysis](../82-reversible-repair.md) · [Primary comparison](summary.txt) · [Ablation](paired.txt) · [Serial repeats](retests.txt) · [Strict deadlines](strict.txt) · [Independent checks](proofs.txt) · [Column benchmark](sweep.csv)

Use the repository root and the [experiment 81 setup](../transfer81/README.md), including all previous inputs. Measurements used an Apple M4 Max, macOS arm64, Rust 1.95, Python 3.12, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2 and NumPy 2.5.5. Keep assertions enabled. Solvers used for comparison and verification are external to EdgeSolver.

## Sample selection

The [panel](panel.csv) was frozen against revision d6d7f01 by listing previously unused family prefixes in the existing nonzero bands, then sorting within bands by the hash of revision and name. Six families remained below 350,001 nonzeros. The next two came from the 350,001–750,000 band. To regenerate the list from the archived catalog, run the following in a scratch checkout. The historical exclusion method is a name screen, so structural independence is not guaranteed.

```sh
set -eo pipefail
d=specs/transfer82
mkdir -p tmp/82 tmp/audit67
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
"$py" - <<'PY'
from pathlib import Path
import subprocess
s = Path("specs/assessment71/freeze.py").read_text()
s = s.replace("9d7cace97c7c16976e6e214b64afa77f6813a4c4", subprocess.check_output(["git", "rev-parse", "d6d7f01"], text=True).strip())
s = s.replace("(150000, 350000)", "(150000, 350000), (350000, 750000)")
s = s.replace("    assert count == 3", "").replace("count == 3", "count == 9999")
Path("tmp/82/list.py").write_text(s)
PY
"$py" tmp/82/list.py tmp/unseen/set.html >tmp/82/available
head -9 tmp/82/available | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/82/$name.mps.gz"
  gzip -dc "tmp/82/$name.mps.gz" >"tmp/82/$name.mps"
done
```

## Verify the saved evidence

```sh
"$py" "$d/verify82.py" | diff -u "$d/summary.txt" -
"$py" "$d/paired82.py" | diff -u "$d/paired.txt" -
"$py" "$d/repeat82.py" | diff -u "$d/retests.txt" -
"$py" "$d/strict82.py" | diff -u "$d/strict.txt" -
"$py" "$d/proof82.py"
```

[Main replay](verify82.py) checks call order, hashes, permutation signatures, reported optima and every saved solution using [independent original-space checks](../assessment71/replay.py). The recorded parent subprocess timeout counts as a miss. HiGHS gap-limit stops with a remaining gap are marked separately. Bounds checked against known primal values are consistency checks. [Exact replay](proof82.py) additionally checks rounded integer vectors using Python integer row sums and exact objective arithmetic on three models. It fixes all discrete choices to exact integers and reoptimizes continuous recourse on five others. Small numeric differences across versions are possible. The proof for decomp2 uses its original box lower bound.

The summary compares only seed zero in the original layout. The six fields give wins, ties, losses, Edge only, peer only and neither. Relative and absolute comparison tolerances are 1e−6. Mean clipped error averages min(1, |value − reference| / max(1, |reference|)), charging one for missing values.

## Rebuild and measure

Use a scratch checkout since these commands overwrite the measurements. The [binary manifest](binaries.txt) lists the parent, reversible search, objective face and complete build in order. Intermediate commits include their tests. The first two campaigns have two workers each. Serial checks run one process at a time. In the recorded campaign the extra ablation and early retests overlapped part of the multi-seed campaign. Strict deadline checks overlapped some release tests. Reruns can differ with system load.

```sh
for rev in d6d7f01 90f8d93 43c1602
do
  mkdir -p "tmp/82/$rev"
  git archive "$rev" Cargo.toml Cargo.lock src | tar -x -C "tmp/82/$rev"
  cargo build --release --locked --manifest-path "tmp/82/$rev/Cargo.toml" --target-dir "tmp/82/$rev/target"
done
cargo build --release --locked
base=tmp/82/d6d7f01/target/release/edgesolver
trail=tmp/82/90f8d93/target/release/edgesolver
face=tmp/82/43c1602/target/release/edgesolver
edge=target/release/edgesolver
"$py" "$d/run82.py" "$base" base highs scip >"$d/peers.csv"
"$py" "$d/run82.py" "$edge" edge >"$d/edge.csv"
"$py" "$d/verify82.py" --pack
"$py" "$d/paired82.py" "$base" "$trail" "$face" "$edge" >"$d/paired.csv"
"$py" "$d/paired82.py" --pack
"$py" "$d/repeat82.py" "$base" "$edge" >"$d/repeat.csv"
"$py" "$d/repeat82.py" --pack
"$py" "$d/strict82.py" "$base" "$edge" >"$d/strict.csv"
"$py" "$d/strict82.py"
sh "$d/sweep.sh"
cargo test --locked --release --no-fail-fast -- --test-threads=1
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d" specs/transfer81/proof81.py
ruff format --check "$d" specs/transfer81/proof81.py
```

[Repeated trials](repeat82.py) select every original-order seed-zero loss in either metric and alternate AB then BA. The selection can change with timing. [Hard deadlines](strict82.py) measure a preselected subset of gains from this run with 1.65 internal seconds and a two-second external deadline. [Column timings](sweep.rs) compare the shared production sweep with exhaustive evaluation at the breakpoints of an absolute-deviation problem. Each timing is a median over five alternating repetitions with a known analytic answer.
