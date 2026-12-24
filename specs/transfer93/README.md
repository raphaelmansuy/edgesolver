# Experiment 93 reproduction

Use the [experiment 92 setup](../transfer92/README.md) for the earlier MPS files, pinned catalog and shared verification modules. Run from the repository root with Python assertions enabled. The original environment used Rust 1.95.0, Python 3.12.14, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2.

## Replay the recorded results

```sh
bash specs/transfer93/fetch.sh
bash specs/transfer93/verify.sh
```

This replays the 132 original comparison calls, 84 short calls, 82 final retests and 12 permutations. The default interpreter is tmp/market-env/bin/python. Set PYTHON to override it. The fetch script retrieves eight compressed MPS files from [MIPLIB](https://miplib.zib.de/). The replay checks the [selection hashes](freeze.txt), reproduces the panel and checks model hashes against the CSV records. It reconstructs permutations in tmp/71. No solver search or network connection is needed for replay after setup.

* [Main](bench93.py), [short](short.py), [retest](final.py) and [permutation](layout.py) scripts check that all scheduled calls are present, then verify saved assignments against the HiGHS import and original SCIP model. Missing solutions count as missing. Model signatures compare named rows, bounds, integrality, costs and coefficients after permutation.
* [Exact checking](exact.py) independently recomputes the candidate assignments on the two integer cut targets using Python integers. [Pairing](paired.py) matches model, seed, limit and layout. An overrun means elapsed process time exceeds the requested budget, even when it exceeds it by less than 10%. Main and permutation CSV files store elapsed times to six decimal places.
* [Lower bounds](witness.py) use separate LP price vectors or branching certificates. The exact arithmetic refers to the independently imported binary64 coefficients. The [integer cut checker](integer.py) reconstructs each new row from previously established rows, verifies multiplier signs against finite sides and computes the resulting objective bound with rational arithmetic. Its basis and cuts are generated separately by HiGHS. The independent proof may be stronger than the scalar being checked. It does not replay the solver's own search.
* None of the prices, cut certificates, reference scores or stored solutions are provided to Kortral. The peer lower bounds are screened against known solutions and reference values. A numerical status from a peer is not an exact proof.

## Measure again

Use a disposable results copy. The commands overwrite measurements. Build both versions with `cargo build --release --locked`. The [source delta](change.patch) can be applied in reverse to a separate copy of the candidate to reconstruct experiment 92. Place the resulting parent binary in tmp/93/base. For the intermediate build, apply [revision.patch](revision.patch) in reverse to a second copy of the final source. Use tmp/93/edge for that intermediate build and tmp/93/final for the final build. The measured hashes are in [run.log](run.log) and [final.log](final.log). Launch each binary once with `--help` before timing to avoid measuring first-launch system checks.

```sh
set -euo pipefail
d=specs/transfer93
py=${PYTHON:-tmp/market-env/bin/python}
export PYTHONPATH=tmp/roadmap/peer
"$py" "$d/bench93.py" --run > "$d/runs.csv" 2> "$d/run.log"
"$py" "$d/short.py" --run > "$d/short.csv"
"$py" "$d/final.py" --run > "$d/final.csv" 2> "$d/final.log"
"$py" "$d/layout.py" --run > "$d/layout.csv"
"$py" "$d/bench93.py" --pack > "$d/results.txt"
"$py" "$d/short.py" > "$d/short.txt"
"$py" "$d/final.py" --pack > "$d/final.txt"
"$py" "$d/layout.py" --pack > "$d/layout.txt"
"$py" "$d/paired.py" > "$d/paired.txt"
"$py" "$d/exact.py" > "$d/exact.txt"
"$py" "$d/witness.py" > "$d/bounds.txt"
```

The final retest repeats all 82 Kortral calls against the archived comparator results. It also measures six reordered inputs against the parent. The main calls run serially in cyclic order. All four solvers receive the same nominal two-second limit at seed zero, with extra paired Kortral runs at seeds one and two on the seven development targets. The common [runner](../audit67/run.py) requests four threads for HiGHS and SCIP. The operating-system process timer for Kortral includes startup, input, search and output. The peer timers cover their optimization calls. The outer wall column also includes independent import and checking. Outcomes under a time limit can change with load.

The optional `--discover` modes of integer.py, domains.py, outflow.py and witness.py regenerate offline witnesses in a disposable directory. [Domain replay](domains.py) tightens implied endpoints with rational arithmetic before rounding outward. [Flow replay](outflow.py) derives activation and subset inequalities from the original network and verifies the two children of every split. The witness.py generator resumes from any existing prices archive. Remove that archive in the disposable copy first to regenerate all eight entries. A stronger solver result may require a new witness.
