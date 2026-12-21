# Reproduce the EdgeSolver audit

[Assessment](../67-edgesolver-assessment.md) · [Frozen sample](panel.csv) · [Main results](results.csv) · [Serial checks](serial.csv) · [Permutations](order.csv) · [MPS probes](probes.csv) · [Sparse solutions](witnesses.json)

Run from the project root with Python assertions enabled. The historical comparisons and new score tables can be recomputed offline with no solver libraries.

```sh
python3 specs/audit67/score.py
python3 specs/unseen/review.py
python3 specs/covers/review.py
```

Paired fields print EdgeSolver wins / ties / losses / EdgeSolver only / peer only / neither. For each order comparison the first solver is the permuted run. Finite minimization objectives favor smaller values and finite lower bounds favor larger values. Ties use Python math.isclose with both tolerances 1e−6. Reference proximity uses absolute difference divided by max(1, absolute reference). An absent solution earns no hit. Lower bound checks compare against all accepted objectives for the same run and the available reference. A noncontradiction check cannot certify a bound.

## Environment and selection

Apple M4 Max, macOS arm64, Rust 1.95.0, source 8b68a0f195bb426f4f4a340c2f6d9f97b80401d3. The measured release CLI SHA-256 was 6fc9a43edb4bca14e21250e95debf7f6ec873559a28188cf2e8496b4830d5ae2. Use Python 3.12.14 with numpy 2.5.5, highspy 1.16.1 and pyscipopt 6.3.0 linked to SCIP 10.0.2. The local installation used tmp/market-env/bin/python with PYTHONPATH=tmp/roadmap/peer. Rebuild the release in a checkout at the specified commit with the audit directory available. The command below assumes the dependencies are already available to python3.

```sh
cargo build --locked --release
mkdir -p tmp/audit67/data
python3 specs/audit67/probes.py > tmp/audit67/probes.csv
diff -u specs/audit67/probes.csv tmp/audit67/probes.csv
```

The [benchmark index](https://miplib.zib.de/set_benchmark.html) snapshot in tmp/unseen/set.html had SHA-256 cbd74ea7d59ff8f2f0214d110aeb9002dcef53fd13dce30526d62a95714f51d2. The live page may change. The recorded panel and input hashes define the experiment. Selection removes the previous 35 names, names containing “crypt” and instances above 150,000 nonzeros. Split the remaining 94 finite cases by increasing nonzero count into thirds. Rank each group by SHA-256 of the string `8b68a0f:` followed by the instance name, keeping four per group. Take two of the three infeasible models by the same hash. The script expects the snapshot's HTML structure.

```sh
curl -fsSL https://miplib.zib.de/set_benchmark.html -o tmp/audit67/set.html
python3 specs/audit67/select_panel.py tmp/audit67/set.html | diff -u specs/audit67/panel.csv -
tail -n +2 specs/audit67/panel.csv | cut -d, -f1 | while read -r model
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$model.mps.gz" -o "tmp/audit67/data/$model.mps.gz" &&
    gzip -dc "tmp/audit67/data/$model.mps.gz" > "tmp/audit67/data/$model.mps"
done
```

For the 12 development models use the original paths in the [earlier data guide](../assessment/README.md) and [four additional inputs](../unseen/README.md). These are needed for replay, order.py and serial.py. No model in the timing runs received a reference, cutoff or starting solution.

## Validation and fresh runs

```sh
python3 specs/audit67/replay.py
python3 specs/unseen/verify.py tmp/unseen tmp/suites/miplib2017_extra
python3 specs/covers/prove_lots.py tmp/miplib2017/tr12-30.mps
python3 specs/audit67/run.py > tmp/audit67/results.csv
python3 specs/audit67/order.py > tmp/audit67/order.csv
python3 specs/audit67/serial.py > tmp/audit67/serial.csv
```

The first command replays the archived 73 + 34 + 26 assignments against original MPS files read by SCIP, checking input hashes, original-space feasibility and objective. Missing entries in a sparse assignment are zero. The live runner first checks domains, integrality, row activities and objective using the HiGHS matrix and NumPy. Maximum violation is 1e−6 and objective agreement uses relative 1e−8 or absolute 1e−6. This gives each solver a check through a different parser. The probe files intentionally test parser disagreements and are scored analytically, outside this archive.

The main run rotates solver order with three concurrent processes. EdgeSolver time covers the CLI. Peer time covers optimization after import. HiGHS threads and SCIP parallel/maxnthreads are set to four. The latter does not force concurrent SCIP. EdgeSolver's tree uses at most four workers. Actual CPU use is unmatched. The serial check runs one solver at a time on the same models with seed zero at two seconds. The permutation test shuffles constraint definitions and intact column blocks within marker segments, leaving the objective and variable names intact. It verifies the named matrices, domains, sense, costs and offset for equality via HiGHS. Seeds 67 and 68 select permutations only. Solver seed stays zero.

The last three commands deliberately leave the recorded CSVs unchanged. To archive another run, work in a separate copy of this directory under specs, replace the three CSVs there with the fresh outputs and run that copy's replay.py with --pack immediately after all runs, followed by score.py. The pack option reads per-run temporary vectors and replaces that copy's witnesses.json. Wall-clock runs can change with system load. The MPS probe test records observed failures so corrected versions should differ.
