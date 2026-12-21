# Reproduce the MILP comparisons

[Results and derivations](../63-milp-incumbents-and-bounds.md) · [Executable hashes](binaries.sha256) · [Independent checks](bounds.json) · [Matched work](matched.csv)

Run `python3 specs/closure/audit.py` from the repository root with assertions enabled. The offline audit uses the standard library. It reconstructs the original ten losses from the [previous panel](../residual/), checks the hashes, objective and bound directions, verifies coverage, and compares the archived scores with the independent checks. Solver decisions were checked during collection. The CSV files retain summary values and maximum violations. Repeating those checks from scratch requires rerunning the solvers.

## New runs

Use the [data and environment instructions](../assessment/README.md#data-and-environment) and the [fixed-node harness](../capacity/README.md#compare-fixed-amounts-of-work). The measurement machine was an Apple M4 Max. Builds used Rust 1.95.0, Python 3.12, HiGHS 1.16.1 and SCIP 10.0.2. Build the CLI with `cargo build --locked --release` in separate checkouts of 45afd86 and the revised source. Save copies as `tmp/general/budget` and `tmp/general/edge63` respectively. Use the same labels for the fixed-node binaries. Keep the revised CLI in `target/release` for the VIPR test.

The driver rotates solver order, uses the native CLI defaults and gives each peer a four-thread ceiling. Use a separate output directory to preserve the recorded panels. The matched replay uses the baseline node counts from the final three-worker panel for the eight targets and any model and seed that regressed in a panel or repeat, subject to the cod105 timeout below. There is no wall limit inside the fixed-node solver.

```sh
for seed in 0 1
do
  python specs/general/run.py budget edge63 --seconds 2 --jobs 3 --seed "$seed" > "tmp/edge63$seed.csv"
  python specs/general/run.py budget edge63 --seconds 2 --jobs 1 --seed "$seed" --only binkar10_1 mad gmu-35-40 pg5_34 neos-3083819-nubu > "tmp/serial$seed.csv"
done
python specs/closure/audit.py --matched > tmp/matched.csv
python specs/general/oracle.py budget edge63 > tmp/exact.csv
python specs/closure/bounds.py > tmp/bounds.json
python specs/assessment/check_proof.py tmp/viprchk > tmp/proof.json
```

## Reading the evidence

* The two `crown` files measure an earlier integrated build that ran assignment swaps in place of the previous packing repair. The two `plan` files widen the swap shortlist from 104 to 112, give it more time and widen the partition beam from 128 to 320. The final `edge63` files measure the committed algorithm, which combines packing repair and swaps, prices the partition before the tree when timed, and confines auxiliary knapsack enumeration to the outer solve. Intermediate files document development runs. The code for the intermediate builds is not part of the release.
* Each build was compared with the previous main and both independent peers. The machine was shared. Some development, verification and fixed-work jobs overlapped. In particular the first intermediate `plan` panel had substantial contention. Keep the raw timings when interpreting nominal two-second runs. No panel is a held-out test.
* The [campaign](../roadmap/campaign.py) rereads each original MPS with HiGHS and checks the solution vector, integrality, box bounds, objective and row activities independently of EdgeSolver. The [bound checker](bounds.py) reads the original files again. It uses a bit-distance certificate for cod105 and a separate integer-interval proof for glass4. For binkar it generates a polar LP with every feasible pattern as an inequality. For eil33 it adds triple cuts by explicit set intersection. For gmu and pg5 it reuses the previous independent LP branch trees. For gen-ip002 and nubu it runs HiGHS with a larger budget. A separate 60-second SCIP run checks the stronger gen-ip002 bounds from the fixed-node replay. Floating-point LP or MIP checks give numerical corroboration. Only the separate flugpl run uses a checked VIPR proof.
* The [exact oracle](../general/oracle.py) enumerates 120 small integer problems with rational continuous recourse. All EdgeSolver and SCIP rows passed. Three HiGHS rows (38, 52 and 62) missed the absolute tolerance by floating-point amounts around the 1e−6 boundary. The [raw rows](exact.csv) preserve those flags.

The previous binary exceeded the harness watchdog of 90 seconds on the two-node cod105 replay for seed 0. Both seeds of cod105 are omitted from the equal-node comparison. The timed scores and the independent combinatorial proof are retained. The additional one-worker runs use the same two-second limit. Other tests were running on the shared host.
