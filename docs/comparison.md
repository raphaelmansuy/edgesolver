# How Kortral compares with leading solvers

[Documentation index](README.md) · [Benchmarks](benchmarks.md) · [All test records](../specs/README.md)

**As of 24 December 2026.** This page says where Kortral is a good choice, where another solver is better, and where nobody has tested yet.

![Head-to-head results: wins, ties and losses for Kortral in five tests](images/head-to-head.png)

## The short answer

- **Short deadlines on yes-or-no and whole-number problems:** Kortral found plans more often than HiGHS in our largest two-second test. On smaller sets of unfamiliar models, HiGHS was often better.
- **Factory schedules with fixed machines:** this is where Kortral looks strongest. It matched or beat Google's CP-SAT in every case of our one-second tests.
- **Delivery routes:** about level with PyVRP, but Kortral took longer.
- **Long, hard proofs and large linear models:** use an established solver. Kortral is behind.
- **Gurobi, CPLEX, Xpress, COPT and Hexaly:** we have not run them side by side with Kortral. Any claim that Kortral beats them would be a guess.

We ran these tests ourselves. Nobody outside the project has repeated them.

## Head to head

“Win” means that Kortral had the better result. Each row links to its record.

| Problem | Compared with | Test | Wins | Ties | Losses | What it means |
|---|---|---|---:|---:|---:|---|
| Whole-number models, best **plan** | HiGHS 1.16.1 | 200 public models, mostly 2 seconds | **89** | 71 | 40 | Kortral found a plan for 145 models, HiGHS for 107. [Record](../specs/110-wave20-four-foundational-engines-231-and-15s-benchmark.md) |
| Whole-number models, best **bound** | HiGHS 1.16.1 | The same test | 43 | 49 | **55** | HiGHS more often showed how good a plan could possibly be. The other 53 could not be compared. |
| Factory schedules | CP-SAT 9.15 | 16 new job shops, 1 second, 8 workers | **11** | 5 | 0 | Half of all schedules were at least 2.7% shorter. [Record](../specs/86-december-assessment.md) |
| Delivery routes | PyVRP 0.14.1 | 100 public maps, about 1 second | **73** | 1 | 26 | The average difference was only 0.13%, too small to call. Kortral's typical run took 1.21 seconds against 1.02. [Record](../specs/55-measured-roadmap.md) |
| Linear models, speed | HiGHS 1.16.1 | 28 models that both solved | 10 | 0 | **18** | Kortral typically took 1.5 times as long, and a few models took far longer. [Record](../specs/86-december-assessment.md) |

### The tests that went against us

The table above includes the test with the most favourable numbers. These smaller ones, on models chosen before anyone ran a solver, tell a more careful story:

| Test | Kortral | HiGHS 1.16.1 | SCIP 10.0.2 |
|---|---|---|---|
| 12 unfamiliar models, 5 seconds: plans found | 9 | **10** | 9 |
| The same: plans within 10% of the best known | 3 | **5** | 3 |
| The same: bounds within 10% of the best known | 2 | **7** | 6 |
| 12 other unfamiliar models, 10 seconds: plans found | 6 | **10** | 9 |

Both used versions of Kortral from 22 December, before the last improvements. In the final test on the first 12 models, Kortral still found 9 plans and HiGHS 10. Sources: [first set](../specs/94-december-assessment.md), [second set](../specs/71-independent-assessment.md), [final test](../specs/110-wave20-four-foundational-engines-231-and-15s-benchmark.md).

The lesson: the kind of model matters more than the average. **Test with your own models.**

## Solvers we have not tested against

For these we can only point to independent tests. Kortral took part in none of them, so the numbers cannot be compared with ours.

**Whole-number models, two hours per model.** [Hans Mittelmann's benchmark](https://plato.asu.edu/ftp/milp.html), 18 December 2026, 240 models:

| Solver | Models solved |
|---|---:|
| COPT 9.0.0 | 225 |
| OptVerse 2.0.1 | 210 |
| HiGHS 1.16.1 | 187 |
| SCIP 10.0.0 | 136 |
| Kortral | not tested |

Gurobi, CPLEX and Xpress no longer take part in this benchmark.

**Linear models.** In [the matching test for linear models](https://plato.asu.edu/ftp/lpopt.html), also from 18 December, COPT solved 65 and HiGHS 51.

**Delivery routes.** In [Mittelmann's routing test](https://plato.asu.edu/ftp/hex_hgs.html) of 22 December, HGS and Hexaly 15 had minutes to hours per map. On the smaller maps both often reached the best known routes.

**Scheduling.** A [2026 study of 332 job shops](https://doi.org/10.3390/math14122179) compared OptalCP, CP Optimizer, CP-SAT and Hexaly with ten minutes per case. OptalCP proved the most answers.

**Curves and graphics cards.** For nonlinear, global and GPU solving, Kortral has passed checks for correctness. There is no fair comparison yet with Ipopt, Knitro, BARON or NVIDIA cuOpt.

## Which solver should you try first?

| Your situation | Start with | Then |
|---|---|---|
| Models must be solved in the browser, or without sending data away | **Kortral** | |
| An AI assistant should write and solve the model | **Kortral** | Check important answers with HiGHS |
| Factory schedule with fixed machines, answer needed in seconds | **Kortral** | Compare with CP-SAT |
| A usable plan within a few seconds | **Kortral and HiGHS**, side by side | Keep the better plan |
| General planning with whole numbers, minutes available | HiGHS or SCIP | Add Kortral as a second opinion |
| Large linear models | HiGHS | COPT, Gurobi or MOSEK if speed is worth money |
| Rosters and schedules with many special rules | CP-SAT | |
| Routes with time windows, driver breaks and mixed vehicles | PyVRP | |
| Very hard models where an hour saved is worth a licence | Gurobi, COPT, CPLEX or Xpress | |
| A proof that an auditor can check | SCIP in exact mode | Kortral's `--proof`, which works for smaller models |

## What else is different about Kortral

- **It runs in a web page.** Every kind of model works in the browser, and no data leaves the device.
- **One program for many kinds of problem:** linear, whole-number, routing, scheduling and curved models.
- **It is ready for AI assistants.** The server they connect to is built in. See the [AI agent guide](ai-agents.md).
- **The licence asks more of you.** Kortral uses the AGPL. HiGHS (MIT), SCIP and OR-Tools (both Apache 2.0) have fewer conditions. If you offer software built on Kortral to others, you share its source code or buy a [commercial licence](../LICENSING.md).
- **It is young.** Established solvers have met far more strange models than Kortral has. Check important answers with a second solver.

## How we tested

- One computer, an Apple M4 Max. One run per case unless the record says otherwise.
- Plans from the whole-number tests were checked against the original model with separate code.
- In the 200-model test the number of threads was not equal. HiGHS was limited to 4. Kortral chose its own number, which can be up to 8. This may have helped Kortral.
- In the same test, both times include reading the file. HiGHS went past the limit on 68 models, and its late answers still counted. It could not read 4 of the models, and those count as losses for HiGHS.
- We leave out 31 more models from that test, because we used them while developing Kortral. With them the totals are 109 wins, 81 ties and 41 losses for plans.
- The tests come from different days in December 2026, while Kortral was changing. The scheduling, routing and linear tests are older than the 200-model test and were not repeated with the final version.

Found a model where Kortral does badly? [Please send it](https://github.com/raphaelmansuy/kortral/issues/new/choose). Those are the most useful reports we get.
