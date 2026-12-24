# Reproduce experiment 92

Use the repository root, Rust 1.95.0, Python 3.12.14, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. Keep Python assertions enabled. Use the [experiment 91 setup](../transfer91/README.md) for the catalog, earlier MPS files and imported verification scripts. Two additional sprint models use tmp/89/nursesched-sprint-late03.mps and tmp/81/nursesched-sprint02.mps. Obtain them from the same [MIPLIB collection](https://miplib.zib.de/) if needed. The fetch script downloads the two medium models. The CSV files record the SHA-256 hashes of the uncompressed inputs.

## Replay without timed searches

```sh
set -euo pipefail
d=specs/transfer92
bash "$d/fetch.sh"
bash "$d/verify.sh"
```

The default interpreter is tmp/market-env/bin/python with PYTHONPATH set to tmp/roadmap/peer. Set PYTHON to select another interpreter. The replay rebuilds the permuted inputs, checks their signatures, recomputes all reported objectives and residuals on the original model, checks integrality and column bounds and asks SCIP to validate each plan. It verifies 53 main assignments, 19 short assignments and six reordered assignments. Missing plans are counted separately. The raw CSV files keep solver statuses. The summary separates HiGHS tolerance stops on blend2 and manna81 from tighter optimality comparisons.

[regressions.py](regressions.py) reconstructs the five losses from experiment 91, then compares the two builds measured in this experiment. [short.py](short.py) checks process time from invocation through exit including captured output. Trace timestamps measure only the constructor up to the first complete checked point. The archived plans are the final returned ones.

[bounds.py](bounds.py) independently covers all 38 finite bounds from the candidate using exact arithmetic with the imported coefficients. It uses [prior witnesses](../transfer91/README.md), verifies fresh LP multipliers on additional schedules and checks the original model signatures before transferring bounds to reordered files. The old scripts print their prior counts during replay. The final line counts only experiment 92.

* For neos-820879, two additional leaves after 40 replayed integer cuts raise the checked lower bound to 24,996.
* For rentacar, 300 leaves are priced on the original cost. A finite upper endpoint follows from an inequality by dropping other nonnegative contributions and bounding negative contributions using their upper endpoints. The checker rounds these new upper endpoints outward and iterates. The discovery process perturbs costs on numerically sensitive columns to find more accurate prices. Only the independent original-cost evaluation counts. The minimum exact leaf value is approximately 30,356,760.983685. This covers the reported lower bound within the numerical optimality comparison and does not establish equality to the incumbent.
* The two principal witnesses give −46,628,940.78445 on bmoipr2 and 220 on hidden09. The extra proof time is offline. Neither solver receives these values during search. Peer bounds receive consistency checks against available plans and references.

## Measure again

The parent is experiment 91's final build. [change.patch](change.patch) records only the new Rust delta, including tests. To reconstruct the parent use a separate source copy and apply the patch in reverse there. Compile both copies with cargo build --locked --release. Put the previous binary at tmp/92/base and the current binary at tmp/92/edge. See [run.log](run.log) for measured hashes. No timed job requires a network connection once the models are present.

Run in a disposable results copy because these commands replace the measurements. The 18 seed-zero models use all four solvers, with additional Kortral comparisons at seeds one and two for the two targets. Model and seed rotate the order. Peer settings come from the common benchmark harness, with up to four threads requested for HiGHS and SCIP. Time-limited results and work counts can vary with load.

```sh
set -euo pipefail
d=specs/transfer92
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
"$py" "$d/bench92.py" --run > "$d/runs.csv" 2> "$d/run.log"
"$py" "$d/bench92.py" --pack > "$d/results.txt"
"$py" "$d/regressions.py" > "$d/regressions.txt"
"$py" "$d/short.py" --run > "$d/short.csv"
"$py" "$d/short.py" > "$d/short.txt"
"$py" "$d/layout.py" --run > "$d/layout.csv"
"$py" "$d/layout.py" --pack > "$d/layout.txt"
"$py" "$d/bounds.py" > "$d/bounds.txt"
```

The optional bounds.py flags --discover and --splits replace the scheduling and split witnesses respectively. Use them separately in a disposable copy. A subsequent run with a stronger claimed bound may require a stronger witness.
