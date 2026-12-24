# Reproduce experiment 91

Start at the repository root. Use the [earlier environment and MPS setup](../transfer90/README.md) for the six development models. This run used Rust 1.95.0, Python 3.12.14, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. Keep Python assertions enabled. The panel selection and parent hash were [frozen](freeze.txt) before tuning. The catalog comes from the pinned experiment 86 snapshot. The inputs are from [MIPLIB](https://miplib.zib.de/).

## Replay the saved results

```sh
set -euo pipefail
d=specs/transfer91
bash "$d/fetch.sh"
bash "$d/verify.sh"
```

Set PYTHON to the Python executable if the environment is elsewhere. Replay imports the input models and checks their hashes. The scripts do not require an Kortral binary or a new solver search. They verify the initial 112 calls, the merged final 112 calls and a separate nine-call target run. The final comparison reuses 42 parent and 28 peer calls from the initial comparison. There were 163 distinct scheduled calls. HiGHS stops with a relative gap above 1e-6 are recorded separately from the optimal count. The six entries in each pairwise score are wins, ties, losses, Kortral only, peer only and both missing.

[historical.py](historical.py) derives the seven targets from the paired experiment 90 table, including seed, metric and model checksum. It uses the prior relative and absolute 1e-6 comparison rule. The comparison to the remeasured experiment 90 binary is separate. Label `base` in experiment 90 refers to a different, older binary.

## Offline proof checks

* [bounds.py](bounds.py) reuses the exact Lagrangian checker from experiment 88. It recomputes the minimum over each variable box after pricing all rows. For triptim2 it eliminates the sum variables with exact dyadic multipliers. For f2gap40400 it checks 342 leaves and rounds up the integral objective. Ten models are covered here.
* [components.py](components.py) partitions the priced incidence graph on manna81. With zero offset and an integral objective on each component, the ceiling can be taken separately before summing.
* [integer.py](integer.py) replays signed row combinations, substitutes selected complements and floors coefficients and capacity on nonnegative integer variables. The derivation can use earlier verified cuts. The final LP prices apply to the strengthened relaxation of neos-820879.
* [rounding.py](rounding.py) floors coefficients and rounds capacities up on a dyadic grid for nonnegative columns. After optional binary complementation, write the right side as dq + r. For integer variable coefficient a the new coefficient is (d−r)floor(a/d) + max(0, a mod d − r). For continuous columns retain only negative coefficients. The right side becomes (d−r)q. The paper-and-pencil MIR argument uses the integer sum of floor terms **plus one copy of each integer variable whose remainder exceeds r**. Denote that sum by K. For K at most q the cut follows by bounding each new coefficient by (d−r) times its contribution to K. For K at least q+1, subtracting the cut left side from the original left side gives at least rK. This proves the cut on both sides. Replay verifies all Test3 leaves under the original objective. The six offline branch columns came from probing fractional solutions. Both sides of every split are mandatory.
* [proof.py](proof.py) enumerates the two private integer quantities in each blend2 equality, verifies the gate implication and checks a full partition of the resulting domains. Multipliers are exact dyadics. Each leaf minimizes independently over attainable amounts and the remaining continuous interval. The three measured solutions also satisfy every original constraint and match the exact proof cost.

## Repeat the measurements

Use a disposable source copy for rebuilding earlier binaries. The local source includes earlier uncommitted experiments. [change.patch](change.patch) is the delta from the experiment 90 source, and [warm.patch](warm.patch) is the delta from the first trial. Reverse each patch separately from the final source in its own copy to obtain the corresponding earlier build. The extra test cases have no effect on release builds. Use `cargo build --locked --release` in each copy. Store the parent as tmp/91/base and the candidate under test as tmp/91/edge. Binary hashes are in [trial/run.log](trial/run.log) and [run.log](run.log).

In a disposable results copy, run the initial candidate first, then substitute the final candidate. Retain the individual assignment files under tmp/audit67 between runs. The second candidate runs in reverse schedule order. The nine extra calls repeat the three targets in that same order.

```sh
set -euo pipefail
d=specs/transfer91
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
"$py" "$d/bench91.py" --run > "$d/runs.csv" 2> "$d/trial/run.log"
"$py" "$d/bench91.py" --pack > "$d/trial/results.txt"
cp "$d"/{runs.csv,points.json.gz} "$d/trial/"
cp target/release/kortral tmp/91/edge
"$py" "$d/repeat.py" --run > "$d/candidate.csv" 2> "$d/run.log"
"$py" "$d/repeat.py" > "$d/runs.csv"
"$py" "$d/repeat.py" --reverse --run > "$d/reverse.csv" 2>> "$d/run.log"
"$py" "$d/bench91.py" --pack > "$d/results.txt"
"$py" "$d/repeat.py" --reverse --pack > "$d/reverse.txt"
"$py" "$d/historical.py" runs.csv reverse.csv
"$py" "$d/regressions.py"
```

The four witness generators bounds, proof, rounding and integer take `--discover` to replace the archived witnesses. Run proof discovery after packing the corresponding decisions. Repeated time-limited measurements can vary with machine load and can exceed the archived proof strength.
