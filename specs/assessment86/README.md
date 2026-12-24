# Reproduce the December 22 assessment

[Assessment](../86-december-assessment.md) · [Frozen panel](panel.csv) · [MILP](results.txt) · [Sensitivity](diagnosis.txt) · [LP](lp.txt) · [Scheduling](shop.txt)

The measured revision was b3df7de on an Apple M4 Max. The [binary identities](binaries.txt) include the release executable, library, timing adapter and scheduling model. The test used Python 3.12, NumPy 2.5.5, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2 and OR-Tools 9.15.6755. Use the environment and model caches described in the [roadmap setup](../roadmap/README.md) and the [MIPLIB benchmark snapshot](../transfer85/README.md). Use assertions and run from the repository root in a scratch checkout. The Python path below is specific to the local environment.

## Replay

The screen uses the full [MIPLIB collection](https://miplib.zib.de/set_collection.html), excluding the 240-model benchmark, names present in the specified tracked history and related prefix or group names. It filters nonnumeric references and selected cryptography-related names. Three hash-ranked names per size interval were frozen before measurements. This screen does not establish independence of mathematical structure. The catalog is mutable. Both HTML hashes are checked in freeze.py. If the live page changes, use the frozen panel and the individual MPS digests for replay.

```sh
set -eo pipefail
d=specs/assessment86
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
mkdir -p tmp/86 tmp/audit67
curl -fsSL https://miplib.zib.de/set_collection.html -o tmp/86/catalog.html
"$py" "$d/freeze.py" | diff -u "$d/panel.csv" -
bash "$d/fetch.sh"
"$py" "$d/bench.py" | diff -u "$d/results.txt" -
"$py" "$d/rounding.py" | diff -u "$d/rounding.csv" -
for task in shop lp diagnosis
do
  "$py" "$d/$task.py" | diff -u "$d/$task.txt" -
done
```

The MILP replay checks all 37 nonempty assignments, point keys, input hashes, solver and job order, original-space feasibility in SCIP and independent objective and residual calculations on the HiGHS matrix. Sparse archives omit zeros. LP replay checks the recorded measurements, with residuals and objective recomputation during the original run. Job-shop replay reconstructs makespans from every archived machine order. The indicator probe tests import only. Failed imports get no credit for solving. The first attempt stopped on the first indicator file in the shared driver. Its incomplete sample was discarded. The complete measurements use all eight mutually readable inputs with a separate four-file format audit. No models were substituted.

## Rerun

These commands replace the corresponding outputs in a scratch checkout. Build the solver at the measured revision. The proof probe needs tmp/viprchk if it produces a certificate. See [the proof setup](../milp70/README.md). Running the LP experiment requires the earlier 31 inputs, which are relaxed through HiGHS and checked against the historical hashes. The scheduling run uses the vendor job-shop model. The original runs were serial within each campaign, without core pinning. Short diagnostics and some verification work shared the machine. Timed results and parallel search can vary.

```sh
cargo build --release --locked
rustc --edition 2024 -O "$d/lp.rs" --extern kortral=target/release/libkortral.rlib -L dependency=target/release/deps -o tmp/86/lp
"$py" "$d/indicators.py" >"$d/indicators.csv"
"$py" "$d/bench.py" --run >"$d/runs.csv"
"$py" "$d/bench.py" --pack >"$d/results.txt"
"$py" "$d/rounding.py" >"$d/rounding.csv"
"$py" "$d/proofs.py" >"$d/proofs.csv"
"$py" "$d/lp.py" --run >"$d/lp.csv"
"$py" "$d/shop.py" --run >"$d/shop.csv"
for task in shop lp diagnosis
do
  "$py" "$d/$task.py" >"$d/$task.txt"
done
```

The [MILP runner](../audit67/run.py) uses four requested peer threads, seed zero, and the Kortral CLI default. Native time limits are soft. Kortral seconds include CLI launch, input and output. Peer seconds measure the native solve. The separate wall field includes validation and harness work. The 110% wall analysis censors late returns after measurement. No process was killed at that threshold. The result file lists wins, ties, losses, Kortral-only, peer-only and neither, in that order. The shared relative and absolute comparison tolerance is 1e-6. HiGHS gap stops above that threshold are retained in raw results and separated from tighter closes in the summary.

LP timers begin after parsing and end before solution formatting. The Kortral Rust adapter invokes the same solve dispatch and node cap as the CLI. Each repetition starts a fresh Kortral process outside the timer and a fresh HiGHS model in a persistent interpreter. HiGHS may reuse a thread pool. The test is not a factorization microbenchmark. For scheduling, both sides request eight workers and one second. CP-SAT elapsed time includes model setup and order extraction. Kortral elapsed includes the command invocation. Both orders are scored at their earliest feasible completion.
