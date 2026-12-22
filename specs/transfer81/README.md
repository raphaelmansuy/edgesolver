# Reproduce experiment 81

[Analysis](../81-bounds-and-repair.md) · [Peer comparison](summary.txt) · [Three builds](paired.txt) · [Serial checks](retests.txt) · [Proof checks](proofs.txt) · [Recovery experiment](diagnosis.csv)

Use the repository root and the [experiment 80 setup](../transfer80/README.md) including its earlier inputs. Keep Python assertions enabled. Measurements used an Apple M4 Max, Rust 1.95, Python 3.12, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2 and NumPy 2.5.5. External solvers are used for evaluation only.

## Frozen sample and replay

The selection used the [previous selection script](../assessment71/freeze.py) at b88cd1f. The third nonzero band had one remaining family, so the fourth band received its other slot before solving. Family is defined by the initial alphabetic prefix, falling back to the name for numeric prefixes. This screens repository history for names. Related mathematical models may still occur across bands. The archived snapshot is needed only to regenerate the [panel](panel.csv).

```sh
set -eo pipefail
d=specs/transfer81
mkdir -p tmp/81 tmp/audit67
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
"$py" - <<'PY'
from pathlib import Path
import subprocess
s = Path("specs/assessment71/freeze.py").read_text()
s = s.replace("9d7cace97c7c16976e6e214b64afa77f6813a4c4", subprocess.check_output(["git", "rev-parse", "b88cd1f"], text=True).strip())
s = s.replace("count == 3", "count == target").replace("    count = 0", "    count = 0\n    target = 3 if lo == 150000 else 1 if lo == 60000 else 2")
Path("tmp/81/freeze.py").write_text(s)
PY
"$py" tmp/81/freeze.py tmp/unseen/set.html | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/81/$name.mps.gz"
  gzip -dc "tmp/81/$name.mps.gz" >"tmp/81/$name.mps"
done
cargo build --release --locked
"$py" "$d/verify81.py" | diff -u "$d/summary.txt" -
"$py" "$d/paired81.py" | diff -u "$d/paired.txt" -
"$py" "$d/repeat81.py" | diff -u "$d/retests.txt" -
"$py" "$d/proof81.py"
```

[Replay](verify81.py) regenerates joint permutations. It checks the order of calls, input hashes, model signatures, reported optima, bounds against known values and the three archives of sparse assignments. SCIP checks original feasibility. HiGHS independently parses the source for NumPy evaluation of bounds, rows, integrality and objective. Numerical comparisons use relative and absolute tolerances of 1e−6. The score fields give wins, ties, losses, Edge only, peer only and neither. The clipped metric is the mean of min(1, |value − reference| / max(1, |reference|)), with missing values charged one.

[Proof replay](proof81.py) compiles a standalone [probe](probe.rs) with the production propagation and clique generation code. It recalculates the fixed-iteration row prices on two reduced LPs, checks their lower bounds with exact binary64 rationals and solves the same LPs with HiGHS. The clique checker reads original MPS data via HiGHS, independently proves every required pair by substitution and sums exact disjoint savings. These checks do not prove all presolve transformations or search-tree bounds.

## Rerun with fresh timings

Use a scratch checkout. The commands replace the recorded evidence. The [first comparison](run81.py) uses two workers per batch. The Edge candidate batch originally overlapped release test compilation. Run the [rotating comparison](paired81.py) after compilation. It uses two workers and gives each build the same budgets, starting orders rotating by model. [Retests](repeat81.py) run serially in AB then BA order for every seed-zero two-second loss to the parent from either comparison. The number of retests can change. See [binary hashes](binaries.txt) for the measured executables. The intermediate checkpoint adds a test to the measured retention code. The final build also carries a previous bound through dense box tightening.

```sh
for rev in b88cd1f ff79e51
do
  mkdir -p "tmp/81/$rev"
  git archive "$rev" Cargo.toml Cargo.lock src | tar -x -C "tmp/81/$rev"
  cargo build --release --locked --manifest-path "tmp/81/$rev/Cargo.toml" --target-dir "tmp/81/$rev/target"
done
parent=tmp/81/b88cd1f/target/release/edgesolver
retain=tmp/81/ff79e51/target/release/edgesolver
edge=target/release/edgesolver
"$py" "$d/run81.py" "$parent" base highs scip >"$d/peers.csv"
"$py" "$d/run81.py" "$edge" edge >"$d/edge.csv"
"$py" "$d/verify81.py" --pack
"$py" "$d/paired81.py" "$parent" "$retain" "$edge" >"$d/paired.csv"
"$py" "$d/paired81.py" --pack
"$py" "$d/repeat81.py" "$parent" "$edge" >"$d/repeat.csv"
"$py" "$d/repeat81.py" --pack
"$py" "$d/diagnose81.py" >"$d/diagnosis.csv"
cargo test --locked --release --no-fail-fast -- --test-threads=1
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d"
ruff format --check "$d"
```

[Recovery diagnostic](diagnose81.py) uses single-thread HiGHS with up to 20 seconds per LP solve and two seconds per restricted MILP. It rechecks every returned restricted point against the original model at run time. Restrictions can cut off the optimum. The status and cost columns apply only to each restricted model. These calls are separate from the competitive timings.
