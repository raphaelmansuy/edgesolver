# Reproduce experiment 90

Run from the repository root on the release toolchain with Python assertions enabled. Use the [environment and input setup from experiment 89](../transfer89/README.md), including the earlier MPS panels. The frozen catalog, selection procedure and hashes are in [panel.csv](panel.csv), [freeze.py](freeze.py) and [paired/lock.txt](paired/lock.txt). Selection uses the experiment 86 history screen, excludes all panel names through 89 and samples two models in each of four matrix size bands. Four have potential historical family overlap. This screen cannot rule out other related models. The [shiftreg2-7 catalog page](https://miplib.zib.de/instance_details_shiftreg2-7.html) labels it easy while the frozen snapshot labels it hard. The objective matches. Scores use the frozen numbers throughout.

## Replay without solver search

The first comparison is in trial/. The middle/ and top-level comparisons each replace all 57 candidate rows and keep the exact parent, HiGHS and SCIP rows. The top level records the rejected scheduling experiment. The final comparison in paired/ replaces **both** Kortral builds, swapping order across models and seeds. The 42 external rows are identical across all tables. The raw order is in paired/paired.csv. The merged paired/runs.csv restores the original row order for scoring. Reversals are extra observations. The archived decisions and proof prices are sufficient for replay after fetching the original MPS files.

```sh
set -eo pipefail
d=specs/transfer90
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
bash "$d/fetch.sh"
bash "$d/verify.sh"
```

The driver checks the job order, SHA-256 of every model, status, primal and dual consistency, row activities, variable bounds, integrality and recomputed objective. NumPy evaluates the HiGHS matrix. SCIP also checks each original-space assignment. The stored binary64 numbers define the rational verification problem. Archive replay never assumes a target value is a valid lower bound. A catalog comparison alone can detect contradictions but cannot prove a lower bound.

For the split proof, a separate LP proposes a binary column near one half. Both children fix it to a different endpoint. The auxiliary LP has costly signed row slacks to obtain prices even on infeasible children. Its open-column costs are nudged inward. Only the original matrix, costs, endpoints and offset enter the exact rational calculation. The checker requires each split column to be a distinct binary on its path. Taking the minimum of both children covers all original integer assignments. The 30 million stopping target only controls proof search. The saved tree can be checked regardless of the objective values used during search. The checker also reuses witnesses from experiments 87–89. The additional checks reconstruct prices on free columns, inconsistent binary parity relations on disjoint sets of paid variables, and a rational interior-point bound rounded up after checking the objective lattice. For gt2 the separate capacity check gives every free fleet its largest payload on every trip and enumerates allocations of the largest paid truck class. It grants full service to the largest remaining destinations before pricing any residual demand at the cheapest small truck cost and maximum small truck payload. These relaxations all favor cheaper plans.

## Rebuild in scratch copies

The parent includes earlier uncommitted milestones. Build in separate copies with `cargo build --release --locked`. The following reverse patches apply to the final workspace. Source hashes for earlier builds refer to their measurement time. The independent evidence scripts evolved after those locks.

| Build | Reverse patch in specs/transfer90 | Copy target/release/kortral to | Measurements |
| --- | --- | --- | --- |
| Parent | change.patch | tmp/90/base | All |
| First trial | revision.patch | tmp/90/edge | trial/ |
| Refined checkpoints | middle.patch | tmp/90/final | middle/ |
| Rejected time allocation | allocation.patch | tmp/90/release | Top level |
| Final | None | tmp/90/paired | paired/ |

For example, recover the parent with `git apply -R specs/transfer90/change.patch`. Binary digests are recorded in each run.log. The fixed pivot experiment isolates checkpoint recovery by restoring the original refactor interval while keeping all other final LP changes.

```sh
bash "$d/pivots.sh" | diff -u "$d/pivots.txt" -
"$py" "$d/bench90.py" --run > "$d/runs.csv"
"$py" "$d/bench90.py" --pack > "$d/results.txt"
"$py" "$d/regressions.py" > "$d/regressions.txt"
cp "$d"/{runs.csv,results.txt,regressions.txt,points.json.gz} "$d/trial/"
"$py" "$d/repeat.py" --run --middle > "$d/runs.csv"
"$py" "$d/regressions.py" > "$d/regressions.txt"
"$py" "$d/bench90.py" --pack > "$d/results.txt"
cp "$d"/{runs.csv,results.txt,regressions.txt,points.json.gz} "$d/middle/"
"$py" "$d/certify.py" --middle > "$d/middle/proof.txt"
"$py" "$d/recheck.py" --middle --run > "$d/middle/recheck.csv"
"$py" "$d/recheck.py" --middle --pack > "$d/middle/recheck.txt"
"$py" "$d/repeat.py" --run > "$d/runs.csv"
"$py" "$d/regressions.py" > "$d/regressions.txt"
"$py" "$d/recheck.py" --run > "$d/recheck.csv"
"$py" "$d/bench90.py" --pack > "$d/results.txt"
"$py" "$d/recheck.py" --pack > "$d/recheck.txt"
"$py" "$d/certify.py" > "$d/proof.txt"
"$py" "$d/additional.py" > "$d/additional.txt"
"$py" "$d/paired.py" --run > "$d/paired/paired.csv"
"$py" "$d/paired.py" --join > "$d/paired/runs.csv"
"$py" "$d/paired.py" --pack > "$d/paired/results.txt"
"$py" "$d/paired.py" regressions > "$d/paired/regressions.txt"
"$py" "$d/paired.py" certify > "$d/paired/proof.txt"
"$py" "$d/paired.py" additional > "$d/paired/additional.txt"
"$py" "$d/capacity.py" > "$d/capacity.txt"
"$py" "$d/sensitivity.py" > "$d/paired/sensitivity.txt"
```

Keep the original trial data when analysing the recorded results. Repeating timed runs changes the data and can change the set of reverse cases. For witness discovery use `certify.py --build` and `additional.py --build` in a scratch copy. The timed discovery process may produce different prices. Verification is deterministic.

Each six-way comparison counts wins, ties, losses, Kortral only, peer only and both missing. The two signs after each seed in recheck.txt compare primal and dual. Positive favors the final candidate. The next four entries show parent and final primal, then parent and final dual. Rechecks include all three targets plus every pair with a loss in the first comparison or the build being rechecked at relative tolerance 1e-6. They are selected diagnostics and do not contribute to the primary score.
