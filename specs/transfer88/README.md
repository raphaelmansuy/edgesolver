# Reproducing experiment 88

Read [the analysis](../88-milp-generalization.md), [blind comparison](results.txt), [follow-up](final.txt) and [rational checks](proof-final.txt). Use the repository root and the environment and model caches from [experiment 87](../transfer87/README.md). Python assertions must be enabled. The historical kernel replay also needs the experiment 85 model cache.

## Data and source identities

The [frozen panel](panel.csv) extends the prior screen with an independent hash salt. It excludes both previous panels, benchmark members and name or group matches from the frozen history. Nine names survived selection across four size bands. I cross-checked all nine references against individual MIPLIB pages. The screen measures new names. Structural independence is weaker. In particular, [transportmoment](https://miplib.zib.de/instance_details_transportmoment.html) and [maxgasflow](https://miplib.zib.de/instance_details_maxgasflow.html) have a closely related gating structure, while biella1 and dolom1 share a submitter. The protocol does not treat repeated seeds as independent families.

Three [release binaries](binaries.txt) were measured. The starting workspace contained uncommitted work from experiment 87. In a separate clean copy of b3df7de apply parent.patch with `git apply` to reproduce that parent. In a separate copy of the final source apply `git apply -R specs/transfer88/follow.patch` to reproduce the locked solver. Both reconstructions have been checked against their source hashes. Build each with `cargo build --release --locked`. Copy their executables to tmp/88/base, tmp/88/edge and tmp/88/final respectively. Keep the current workspace intact.

## Replay saved measurements

```sh
set -eo pipefail
d=specs/transfer88
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
shasum -a 256 -c "$d/final-lock.txt"
bash "$d/fetch.sh"
"$py" "$d/bench88.py" | diff -u "$d/results.txt" -
"$py" "$d/follow.py" | diff -u "$d/final.txt" -
"$py" "$d/prove.py" --final | diff -u "$d/proof-final.txt" -
```

The first two verifiers read original assignments from points.json.gz and final.json.gz. They check the exact schedule, input hashes, bounds against observed feasible values and references, objective reconstruction, bounds on variables, integrality and all original constraints. The independent readers use SCIP and NumPy with the HiGHS matrix. The third verifier performs rational arithmetic on the parsed binary64 LP data in six models. It verifies the stored prices without calling an optimizer. To regenerate those prices run prove.py with `--build`. It solves continuous relaxations in HiGHS with one thread. For one model, the proof splits three times on binary variables, verifies both children of every split and uses the minimum of the eight leaf bounds. For integer-valued objectives it verifies the objective lattice before applying the ceiling.

## Repeat timed runs in a scratch copy

```sh
bash "$d/freeze.sh" | diff -u "$d/panel.csv" -
"$py" "$d/bench88.py" --run >"$d/runs.csv"
"$py" "$d/bench88.py" --pack
"$py" "$d/follow.py" --run >"$d/final.csv"
"$py" "$d/follow.py" --pack
bash "$d/kernel.sh"
```

The freeze script needs the pinned catalog HTML snapshots. Use the frozen CSV if live HTML has changed. The kernel script uses the older b3df7de exchange routine as the control and runs both methods on identical archived starts. It shares the evaluators from experiment 87. The portfolio has a larger worst-case move allowance. This measures output quality without a time cutoff, so no speed inference is justified.

The main comparison uses two nominal seconds, seed zero for all four engines on the new models and both Kortral builds on 16 development models. Seeds one and two repeat the new models and seven development cases for both Kortral builds. The follow-up uses the same parent records at two seconds and reruns the final solver. Only the short checks have additional paired controls. Driver wall time includes parsing and checking. Solver calls within the primary schedule were serial, with some concurrent diagnostic and compilation work. The full release suite finished before the follow-up schedule. The paired outcome counts give wins, ties, losses, Kortral only, comparator only and neither. The clock is a source of variance.

For the raw loss list run `"$py" "$d/regressions.py"`. To replay the separate reversal control run `"$py" "$d/recheck.py"`. To repeat it from scratch in a scratch copy, use `"$py" "$d/recheck.py" --run > "$d/recheck.csv"` followed by `"$py" "$d/recheck.py" --pack`. Its rule includes every model with a primal or dual loss on at least two seeds. It reverses the order of the two Kortral executables from the initial comparison. Keep it separate when calculating aggregate scores.
