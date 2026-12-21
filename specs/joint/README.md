# Reproduce the pricing and setup experiments

[Results and derivations](../64-milp-pricing-and-setup-branches.md) · [Binary hashes](binaries.sha256) · [Saved solutions](points.json) · [Matched work](matched.csv)

## Replay the records

Run from the repository root with assertions enabled. The first command uses the Python standard library and recorded data. The second checks every row, bound, integer and objective directly from the original decimal MPS text using rational arithmetic. It supports the MPS sections present in these three files. The witnesses are sparse extracts from separate two-second seed 0 CLI runs with the same objectives as the panel.

```sh
python3 specs/joint/audit.py
python3 specs/joint/check_points.py tmp/miplib2017 tmp/suites/miplib2017_extra
```

The largest exact row residuals were zero on binkar10_1 and tr12-30 and 1.57e−16 on mad. The [campaign](../roadmap/campaign.py) also checks the solutions for every timed run against an independent HiGHS read of each input. Its reported errors include a tolerance for tiny residuals.

## Rerun with the binaries

Follow the [data setup](../assessment/README.md#data-and-environment) and [fixed-node build instructions](../capacity/README.md#compare-fixed-amounts-of-work). The host was an Apple M4 Max with Rust 1.95.0, Python 3.12.14, HiGHS 1.16.1 and SCIP 10.0.2. Use separate checkouts of e601ffe and the revised source. Build each with `cargo build --release --locked`. Copy the CLIs to `tmp/general/edge63` and `tmp/general/edge64` respectively. Use the corresponding labels in the node harness paths. Keep the revised binary in `target/release` for the proof test.

The driver rotates solver order. Each worker runs a model's solvers in sequence. The baseline reproduction used one worker before the changes. The short and serial runs used one worker and the large panel used three. Other work, including independent solves and test builds, overlapped some timed runs on the shared machine. The limits are solver settings. The CSV files include measured elapsed times. For example, the largest measured times in the two-second panel were 2.080 s for the revised build, 2.138 s for the baseline, 3.182 s for HiGHS and 2.022 s for SCIP.

```sh
for seed in 0 1
do
  python specs/general/run.py edge63 --seed "$seed" --seconds 2 --jobs 1 --only tr12-30 mad binkar10_1 > "tmp/before$seed.csv"
  python specs/general/run.py edge63 edge64 --seed "$seed" --seconds 1 --jobs 1 --only tr12-30 mad binkar10_1 > "tmp/short$seed.csv"
  python specs/general/run.py edge63 edge64 --seed "$seed" --seconds 2 --jobs 1 --only tr12-30 mad binkar10_1 > "tmp/serial$seed.csv"
  python specs/general/run.py edge63 edge64 --seed "$seed" --seconds 2 --jobs 3 > "tmp/edge64$seed.csv"
done
python specs/joint/audit.py --matched > tmp/matched.csv
python specs/joint/interval.py
python specs/joint/independent.py > tmp/independent.json
python specs/general/oracle.py edge63 edge64 > tmp/exact.csv
python specs/assessment/check_proof.py tmp/viprchk > tmp/proof.json
```

* The matched replay uses the recorded baseline node limit on the three targets and all timed losses to that build. The reported nodes include the priced frontier. There is no internal wall limit in this replay. The harness applies a 90-second subprocess watchdog.
* The independent LP reconstruction is specific to the hashed tr12-30 file and its column order. The solver code uses structural recognition. The longer HiGHS runs use a 120-second ceiling and request interruption once the bound reaches 130,430 on tr12-30 or 6,742.2 on binkar10_1. The separate SCIP run uses 60 seconds. These checks are outside the timed scores.
* The [exact oracle](exact.csv) enumerates 120 small models with rational continuous recourse. Both EdgeSolver builds and SCIP passed. HiGHS cases 38, 52 and 62 triggered the existing check at the 1e−6 threshold. The [VIPR verification](proof.json) covers the separate flugpl proof.
