# Benchmarks

[Documentation index](README.md) · [How Kortral compares](comparison.md) · [All test records](../specs/README.md)

Detailed measurements from December 2026. If you want to know which solver to choose, read [How Kortral compares](comparison.md) first.

**Words used here.** A *plan* is an answer that keeps every rule. A *bound* is a limit that no plan can beat. When the two meet, the plan is *proven best*. An *overrun* is a run that took more than 0.2 seconds longer than allowed.

## Whole-number models against HiGHS

231 public models from [MIPLIB 2017](https://miplib.zib.de/). The time limit was 2 seconds, except for 12 models with 5 seconds. Kortral chose its own number of threads (up to 8). HiGHS 1.16.1 was limited to 4.

We used 31 of the models while developing Kortral. The fair number is therefore the second column pair.

| | Kortral, all 231 | HiGHS, all 231 | Kortral, 200 not used in development | HiGHS, the same 200 |
|---|---:|---:|---:|---:|
| Models with a plan | 176 | 133 | **145** | 107 |
| Proven best | 49 | 20 | **36** | 18 |
| Overruns | 0 | 69 | **0** | 68 |
| Bounds found to be wrong | 0 | 0 | 0 | 0 |

| Kortral against HiGHS | Wins | Ties | Losses |
|---|---:|---:|---:|
| Best plan, all 231 | 109 | 81 | 41 |
| Best plan, 200 | 89 | 71 | 40 |
| Best bound, all 231 | 65 | 57 | 56 |
| Best bound, 200 | 43 | 49 | 55 |

The counts for bounds are lower than 231 and 200 because some models could not be compared.

**More time.** With 15 seconds on 12 hard models, Kortral had no overruns. On `sp97ic` it reached 451.7 million against 458.1 million for HiGHS (lower is better). On `drayage-25-27` it came within 1.9% of the best known answer.

[Full record](../specs/110-wave20-four-foundational-engines-231-and-15s-benchmark.md)

## In the browser

The WebAssembly version, measured in Node.js 22 or newer on an Apple M4 Max.

| Model | Result | Time |
|---|---|---:|
| Small packing problem (HXM) | Proven best, 113 | 6 ms |
| Small curved problem (HXM) | Best value found, no proof | 4 ms |
| Small rule-based problem (FlatZinc) | Proven best, 5 | 4 ms |
| Small whole-number model (LP file) | Proven best, 200 | 37 ms |
| Small whole-number model (JSON) | Proven best, 43 | 1 ms |
| Conflict in a small model | Found, and shown to be smallest | under 1 ms |
| `opt1217` from MIPLIB | Proven best, −16 | 257 ms |
| `haprp` from MIPLIB | Proven best, 3,673,280.68 | 177 ms |
| `drayage-25-27` from MIPLIB, 11,000 variables, 1 second allowed | A plan of 115,535, bound 96,339 | 990 ms |

The browser version uses one thread, so large models take longer than on the command line. [Full record](../specs/111-wave21-full-wasm32-web-solver-app.md)

## What these numbers do not show

- **Long runs.** Nearly all tests here last a few seconds. On problems that run for minutes or hours, commercial solvers are well ahead.
- **Your models.** Results differ greatly between kinds of model.
- **Other people's view.** We ran everything ourselves. Independent repeats are welcome.

## Run them yourself

```bash
# The whole-number test. Needs the public model files and `pip install highspy`.
python3 scripts/frozen_sota_bench.py --help

# Quality check against reference answers
python3 scripts/vendor.py --check-quality

# The browser version
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm
```

Older studies of job shops, routing and other problems are in the [test records](../specs/README.md).
