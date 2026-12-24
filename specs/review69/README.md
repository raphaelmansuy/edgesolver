# Reproducing the independent checks

[Assessment](../69-honest-assessment.md) · [Models](panel.csv) · [Timing runs](results.csv) · [Serial sensitivity](serial.csv) · [Relaxations](relax.csv) · [Job shops](shop.csv) · [LP counterexamples](probes.csv)

Run from the repository root with assertions enabled. The release binary was the local [iteration 68 build](../measure68/README.md), based on 8b68a0f with working tree changes, SHA-256 `01c760e58ddb30d6fc73c31adaff8a188dff98247e9c8f40705444c9fba7f14c`. Use the [audit Python environment](../audit67/README.md) for MILP and OR-Tools 9.15.6755 with the dependencies of scripts/market.py for scheduling. Timings will vary.

## LP readers and proof scope

The experiment records observed answers, including wrong ones. A file that the reader cannot interpret should result in an explicit error. All five intended models attain 2. The integer probe is deliberately redundant except for the first row on the section header. Use a fresh path for proof generation. The archived [proof](integer.vipr.txt) is plain VIPR text. Our local [VIPR checker](https://github.com/scipopt/vipr) executable had SHA-256 `84c51fe8e7acc4e3d64953971a49bd33385ff35c788480a4296a98ddeeac2612`.

```sh
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
mkdir -p tmp/review69 tmp/audit67
"$py" specs/review69/probes.py
target/release/kortral specs/review69/probes/integer.lp hxTimeLimit=2 --proof tmp/review69/reproduced.vipr
tmp/viprchk tmp/review69/reproduced.vipr
```

## Archived MILP results

Use [the official table](https://miplib.zib.de/set_benchmark.html). The selection used a local copy with SHA-256 `cbd74ea7d59ff8f2f0214d110aeb9002dcef53fd13dce30526d62a95714f51d2`. To reproduce selection run `python3 specs/review69/select_models.py tmp/unseen/set.html`. The saved panel is authoritative if the website changes. Model hashes are of decompressed MPS files and are checked during replay.

```sh
tail -n +2 specs/review69/panel.csv | cut -d, -f1 | while read -r model
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$model.mps.gz" | gzip -dc > "tmp/review69/$model.mps"
done
"$py" specs/review69/replay.py
"$py" specs/review69/replay.py --serial
```

The [runner](../audit67/run.py) checks every vector with the HiGHS reader and separate NumPy arithmetic. The replay script checks sparse vectors using SCIP's original variables, constraints and objective. Pairwise fields are Kortral wins / ties / losses / Kortral only / peer only / neither. Reference proximity is absolute distance divided by max(1, absolute reference). Missing values score one in the capped mean and fail all proximity tests.

## Fresh runs

Use a separate copy of the review69 folder under specs for new campaigns to preserve the recorded data. Run from the repository root, substituting the new directory for review69 in the script and CSV paths below. The MPS cache stays at tmp/review69. The pack option reads temporary vectors created by the most recent corresponding run. The scheduling runner writes orders.json beside its script. Replay alone leaves archives intact.

```sh
"$py" specs/review69/mip.py > specs/review69/results.csv
"$py" specs/review69/replay.py --pack
"$py" specs/review69/mip.py --serial > specs/review69/serial.csv
"$py" specs/review69/replay.py --serial --pack
"$py" specs/review69/relax.py > specs/review69/relax.csv
unset PYTHONPATH
"$py" specs/review69/shop.py --replay
"$py" specs/review69/shop.py > specs/review69/shop.csv
```

For a fresh job-shop run, use the [vendor manifest](../vendor-manifest.json) version of tmp/vendor/jobshop.hxm, SHA-256 `353d5873a8a86a74c9ac74b54f5269f3aa11fe3e5cba1ed3e1b29192e6a9af06`. The order replay works without that model or an optimizer. It reconstructs the generated instances and the earliest schedule for each machine ordering.
