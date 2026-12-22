# Reproducing the network and timetable experiments

[Report](../77-terminal-cuts-and-patterns.md) · [Parent](base.csv) · [Candidate](edge.csv) · [HiGHS](highs.csv) · [SCIP](scip.csv) · [External deadline](strict.csv) · [Second panel](control.csv) · [Retests](repeat.csv) · [Binary hashes](binaries.txt)

Use the [assessment 71 environment and both input directories](../assessment71/README.md). The recorded machine was an Apple M4 Max, macOS arm64 with Rust 1.95, Python 3.12, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. Run from the repository root with assertions enabled. The archived evidence is sufficient for replay with the corresponding original MPS files.

## Offline verification

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/assignment77
"$py" "$d/verify77.py"
"$py" "$d/repeat77.py"
```

[verify77.py](verify77.py) regenerates permutations under `tmp/71`, checks the complete named models and input digests, replays [assignments](points.json) on the original MPS and reports paired scores. [repeat77.py](repeat77.py) does the same for [serial retests](repeated.json). Both use the [SCIP original-model check and separate HiGHS-reader/NumPy evaluation](../assessment71/replay.py). Metrics use the [existing comparison tolerance](../audit67/score.py). The six numbers in each comparison are wins, ties, losses, EdgeSolver only, peer only and neither. The first panel also reuses the [assessment 76](../calendars76/README.md) checks on earlier bounds and optima.

[bounds.py](bounds.py) independently constructs a directed cut packing, verifies all activation budgets, reads the [integer timetable prices](witness.json) and calculates a lower bound on the original instance. It checks the variable partition, all claimed exclusions, ownership of costs and the supports of the charged rows. Each local minimum is evaluated in reverse group order with Python integers. The six fixed-work assignments are checked against the original matrix separately. Other time-limited bounds receive consistency checks against known feasible values. An optimal status in the second panel does not supply an independent proof.

## Fresh experiment

Work in a scratch checkout to preserve the recorded CSVs and archives. Build commit `251cd54` separately and place its release CLI at `tmp/76/pooled`. Use the candidate checkout for the other commands.

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/assignment77
mkdir -p tmp/77 tmp/audit67
cargo build --locked --release
cp target/release/edgesolver tmp/77/final
shasum -a 256 tmp/76/pooled tmp/77/final > "$d/binaries.txt"
for solver in base highs scip
do
  "$py" "$d/run77.py" "$solver" tmp/76/pooled > "$d/$solver.csv"
done
"$py" "$d/run77.py" edge tmp/77/final > "$d/edge.csv"
"$py" "$d/strict.py" tmp/77/final > "$d/strict.csv"
"$py" "$d/control77.py" tmp/76/pooled tmp/77/final > "$d/control.csv"
"$py" "$d/repeat77.py" tmp/76/pooled tmp/77/final > "$d/repeat.csv"
"$py" "$d/probe77.py"
"$py" "$d/verify77.py" --pack
"$py" "$d/repeat77.py" --pack
"$py" "$d/verify77.py"
"$py" "$d/repeat77.py"
cargo test --locked --release --no-fail-fast
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d"
ruff format --check "$d"
```

[run77.py](run77.py) and [control77.py](control77.py) use the [shared harness](../audit67/run.py) with two workers and four requested threads per peer. EdgeSolver wall times include startup, input and output. Peer timers start after reading. The machine was shared with development work. Trial ordering and timing affect results. The second panel rotates solver order. Retests alternate the two EdgeSolver builds serially for four pairs on every comparable second-panel loss. [strict.py](strict.py) runs the candidate alone with a 1.75-second internal allowance, a two-second process timeout and an elapsed-time check. A late call gets no credit.

[probe77.py](probe77.py) compiles an instrumented copy of the current Rust pattern routines in a temporary directory. It captures the best complete price sweep, compares fixed update counts with and without adjustments for inconsistent local choices and tests temporary softening at eight million proposals. This probe requires the release library at `target/release/libedgesolver.rlib`. It does not modify the implementation or supply data to the solver. The witness is for the original model. Equivalence of the shuffled inputs makes the same lower bound applicable there.
