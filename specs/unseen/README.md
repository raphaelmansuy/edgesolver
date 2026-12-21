# Reproducing the unseen-model campaign

[Results and mathematical derivations](../66-milp-unseen-and-timetables.md) · [Final CLI vectors](repeat.json) · [Independent checker](verify.py) · [Hashes](binaries.sha256)

## Replay

Run from the repository root with Python 3.12 and assertions enabled. The score audit needs only the repository. The proof and point checks require the five original uncompressed MPS files.

```sh
python3 specs/unseen/review.py
python3 specs/unseen/verify.py tmp/unseen tmp/suites/miplib2017_extra
```

The checker uses exact decimal fractions, verifies input hashes and marker integrality, recomputes every original objective, bound and row, and replays the new lower bounds without importing a solver. The original ns1208400 witness has residual 1e−10 and the timtab1 witnesses have residual 2.84217e−14. The remaining three residuals are zero. The 1/3 interpretation is verified separately after the original decimal check. Only the MPS sections used in these files are supported.

The [cycle certificate](cycles.json) is an array of records. Each contains pairs of zero-based input row number and signed integer multiplier, the indices of complemented duration columns, a projection flag for zero-cost columns, and a nonnegative decimal dual multiplier. These are the nonzero rows of a diagnostic replay of the final modular master. The verifier rebuilds inequalities independently with the exact input RHS. The [assignment prices](prices.json) are per-task potentials from a separate subgradient run. The checker rescales them to integers and enumerates all 65,780 groups of five and 230,230 groups of six.

## Inputs and solvers

The [official benchmark index](https://miplib.zib.de/set_benchmark.html) supplies reference objectives. Download markshare2, neos5, assign1-5-8 and timtab1 from [MIPLIB](https://miplib.zib.de/download.html) into a dedicated directory. Keep ns1208400 in the previous panel. The four new models are sorted by size for selection and by file name for benchmark order.

```sh
mkdir -p tmp/unseen
for f in markshare2 neos5 assign1-5-8 timtab1
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$f.mps.gz" -o "tmp/unseen/$f.mps.gz"
  gzip -dc "tmp/unseen/$f.mps.gz" > "tmp/unseen/$f.mps"
done
```

Use the [previous environment and 31 inputs](../assessment/README.md#data-and-environment). The host was an Apple M4 Max with Rust 1.95.0, Python 3.12.14, HiGHS 1.16.1 and SCIP 10.0.2 via PySCIPOpt. Compile separate checkouts of 40d3f5d and the delivered source with `cargo build --locked --release`. Copy the release CLIs to tmp/general/final65 and tmp/general/swap66. Follow the [fixed-work harness instructions](../capacity/README.md#compare-fixed-amounts-of-work) with the same labels. Binary digests identify the measured artifacts. Compiler output can differ between installations.

```sh
for seed in 0 1
do
  python specs/general/run.py final65 --directory tmp/unseen --jobs 2 --seed "$seed" > "tmp/before$seed.csv"
  for t in 1 2
  do
    python specs/general/run.py final65 swap66 --seconds "$t" --seed "$seed" --directory tmp/unseen --jobs 1 > "tmp/check$t$seed.csv"
  done
  python specs/general/run.py final65 swap66 --seed "$seed" --jobs 3 > "tmp/all$seed.csv"
done
python specs/unseen/review.py --repeat > tmp/repeat_nodes.csv
python specs/general/oracle.py final65 swap66 > tmp/oracle.csv
python specs/unseen/reference.py > tmp/neos5.json
python specs/assessment/check_proof.py tmp/viprchk > tmp/flugpl.json
```

## Record map

* **before** records the only untouched baseline. **check10/11** and **check20/21** are the final four-model comparisons at one and two seconds. **all0/1** rerun the 31 older cases including ns1208400. Every timed incumbent is checked by the common harness. The JSON witnesses come from separate CLI runs. Both final two-second timtab1 costs are reproduced in repeat.json.
* **edge66**, **final66** and **priced66** record intermediate two-second builds in order. The prefix ns denotes a separate serial ns1208400 run. The first used the initial cut policy, the second adjusted short deadlines and bye windows, and the third retained recently added cuts. **panel0/1** and **short0/1** record the third build on the previous panel and the one-second stress test. **swap10/11/20/21** isolate the final group exchange change at both budgets on assign1-5-8. The first launch of that build in swap10 took 2.078 seconds. Times are cooperative, include CLI startup for EdgeSolver and measure optimization for the in-process peers.
* **matched** replays timed losses to 40d3f5d in panel0/1. **repeat_nodes** replays those in all0/1. Both use the smaller observed node count for each pair and disable internal wall limits. A subprocess watchdog limits each replay to 90 seconds. Equal node limits need not correspond to equal LP or heuristic work.
* **exact** and **oracle** compare the intermediate and final builds against 120 rational enumeration cases. Both EdgeSolver versions and SCIP passed. HiGHS triggered the existing checks on 38, 52 and 62. **reference.json** records an additional 60-second limit for neos5 outside the paired scores. HiGHS proved 15, and SCIP returned 15 with a 14.1667 lower bound. **proof.json** is the separate flugpl VIPR regression check.
