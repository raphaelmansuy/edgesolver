# Reproduce the setup and primal experiments

[Results and proof derivation](../65-milp-setup-proof-and-primal-search.md) · [Hashes](binaries.sha256) · [Witnesses](points.json)

## Independent replay

Run from the repository root with Python 3.12 and assertions enabled. The first command needs only the repository. The remaining commands use the [original uncompressed MPS files](../assessment/README.md#data-and-environment).

```sh
python3 specs/covers/review.py
python3 specs/covers/verify.py tmp/miplib2017 tmp/suites/miplib2017_extra
python3 specs/covers/prove_lots.py tmp/miplib2017/tr12-30.mps > tmp/lot-proof.json
cmp tmp/lot-proof.json specs/covers/lot-proof.json
```

* The audit reconstructs the lost model-seed pairs from [the prior panel](../joint/README.md), checks hashes, coverage, scores, recorded feasibility errors and bound consistency. It compares each of the final seven target objectives with its saved witness on both seeds in all three campaigns.
* The separate seed 0 CLI witnesses omit zero coordinates. The Python checker uses rational arithmetic directly on the original decimal row coefficients, objectives, bounds and integer markers for these files. All seven maximum row violations were zero. Only the tr12-30 checker also excludes every strictly cheaper objective. It verifies the specific file layout and hash before running a separate untruncated enumeration.
* The [120-case exact oracle](exact.csv) enumerates small rational models. Both EdgeSolver builds and SCIP passed all 120. HiGHS triggered the existing 1e−6 check on 38, 52 and 62. The [VIPR replay](proof.json) independently checks flugpl, a separate regression test.

## Benchmark runs

The machine was an Apple M4 Max running Rust 1.95.0 and Python 3.12.14 with highspy 1.16.1 and SCIP 10.0.2 via PySCIPOpt. Follow the [environment](../assessment/README.md#data-and-environment) and [node harness](../capacity/README.md#compare-fixed-amounts-of-work) instructions. Build b2163f0 and this revision separately with `cargo build --release --locked`. Copy the executables to `tmp/general/edge64` and `tmp/general/final65` respectively. Use the same labels for the fixed-node harness. Keep the revised build in target/release for the proof regression.

```sh
for seed in 0 1
do
  for seconds in 1 2
  do
    python specs/general/run.py edge64 final65 --seconds "$seconds" --seed "$seed" --jobs 1 \
      --only tr12-30 pk1 ic97_potential glass4 eil33-2 supportcase18 neos-2978193-inde \
      > "tmp/target-$seconds-$seed.csv"
  done
  python specs/general/run.py edge64 final65 --seconds 2 --seed "$seed" --jobs 3 > "tmp/panel-$seed.csv"
done
python specs/covers/review.py --matched > tmp/matched.csv
python specs/covers/review.py --extra > tmp/extra.csv
python specs/general/oracle.py edge64 final65 > tmp/exact.csv
python specs/assessment/check_proof.py tmp/viprchk > tmp/proof.json
```

The one-second targets are saved as short0/1, the two-second targets as recheck0/1 and the full panel as final650/1. All seven final objectives repeated under the shorter budget, with a maximum elapsed time of 1.447 s. The one-second primal comparisons were 10/2/0 against HiGHS and 14/0/0 against SCIP. Timed endpoints can vary with load. Each CSV includes elapsed time and the original file hash.

The matched and extra commands replay the stored baseline node limits with no internal deadline and a 90-second external watchdog. The former covers both seeds on every target. The latter covers the three other timed declines against the previous build. The earlier experimental build edge65 used strict clock moves and recomputed transport. Its records are serial0/1 and edge650/1. They document the intermediate results and are excluded from the final scores.
