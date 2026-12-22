# Reproducing assessment 71

[Assessment](../71-independent-assessment.md) · [Panel](panel.csv) · [Solver calls](results.csv) · [Serial repeat](serial.csv) · [Input order](order.csv) · [Relaxations](relax.csv) · [Assignments](points.json) · [Row multipliers](prices.json)

Run from the repository root with assertions enabled. The environment was an Apple M4 Max, macOS arm64, Rust 1.95, Python 3.12, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2 and NumPy 2.5.5. See the [Python setup](../audit67/README.md) and the [separate LP and optimality checks](../milp70/README.md), which also use OR-Tools and viprchk.

## Recompute and replay

`python3 specs/assessment71/diagnose.py` reads only archived CSVs. For the model checks, use the following commands with the Python environment above. The two download loops below share a single function and can be skipped for already populated caches. Each hash refers to decompressed MPS bytes.

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
mkdir -p tmp/review69 tmp/71 tmp/audit67
fetch_assessment_models() {
  tail -n +2 "$1" | cut -d, -f1 | while read -r model
  do
    curl -fsSL "https://miplib.zib.de/WebData/instances/$model.mps.gz" -o "$2/$model.mps.gz"
    gzip -dc "$2/$model.mps.gz" > "$2/$model.mps"
  done
}
fetch_assessment_models specs/review69/panel.csv tmp/review69
fetch_assessment_models specs/assessment71/panel.csv tmp/71
"$py" specs/assessment71/order.py --prepare
"$py" specs/assessment71/replay.py
"$py" specs/assessment71/box.py
```

The [selection script](freeze.py) uses the [official table](https://miplib.zib.de/set_benchmark.html) snapshot with SHA-256 `cbd74ea7d59ff8f2f0214d110aeb9002dcef53fd13dce30526d62a95714f51d2` and the git tree at `9d7cace97c7c16976e6e214b64afa77f6813a4c4`. With that snapshot, run `python3 specs/assessment71/freeze.py tmp/unseen/set.html | diff -u specs/assessment71/panel.csv -`. Use the archived panel if the site changes.

For the solver scores, six counts mean first wins / ties / losses / first only / second only / neither. Smaller primal and higher dual values win. Ties use 1e-6 relative and absolute tolerances. Each reference distance is the absolute difference divided by max(1, absolute reference). The mean caps distances at one and assigns one to missing results. Original-space checks use 1e-6 absolute feasibility and 1e-8 relative or 1e-6 absolute objective tolerance. A sparse assignment omits zeros. SCIP checks the original variables and rows. A separate calculation uses HiGHS input and NumPy. Replay checks all reported lower bounds for contradictions and verifies input hashes and permutation equivalence.

[box.py](box.py) uses the HiGHS reader without calling optimization on replay. It recomputes five separate lower bounds with exact fractions of shortest round-trip decimal values, including all variable bounds. It does not validate the solver's derivation of its own bounds. A missing multiplier is zero. The verifier scales all prices together if required by columns with infinite upper bounds and positive costs. It fails if the minimizing endpoint is infinite for a nonzero residual.

## Repeat the timed runs

Use a separate checkout for this section. Redirection and `--pack` replace the evidence in that checkout. Build the candidate with `cargo build --release --locked` at the revision above. Build the baseline at `1ef3e3e` separately and place its executable at `tmp/70/base`. The measured binaries match base and v17 in [the hash manifest](../milp70/binaries.txt). Rebuilds may differ. Set up the environment and input files as above.

```sh
d=specs/assessment71
"$py" "$d/bench.py" frozen base,edge,highs,scip 2,10 3 > "$d/results.csv"
"$py" "$d/order.py" > "$d/order.csv"
"$py" "$d/bench.py" serial edge,highs,scip 2 1 > "$d/serial.csv"
"$py" "$d/relax.py" > "$d/relax.csv"
"$py" "$d/replay.py" --pack
"$py" "$d/replay.py"
"$py" "$d/box.py" --pack
"$py" "$d/box.py"
```

The [runner](../audit67/run.py) sends no references, starting points or cutoffs to the solvers. Timed results vary. The archive checks describe this campaign, including the count of five bounds in box.py. A different count or a newly contradictory result needs review before generating new evidence. To replicate the separate integrity tests run probes.py, verify.py, enumerate_lp.py, bounds.py and pipe.py as described in [iteration 70](../milp70/README.md).
