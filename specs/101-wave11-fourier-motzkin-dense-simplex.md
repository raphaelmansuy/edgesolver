# Spec 101 · Wave 11 — Exact Fourier–Motzkin Degree-2 DAG Elimination, Density-Aware Simplex Sweep, Compact Heuristic Cap, Warm FJ Continuation & Lean 4 Theorem 16 (`tests/phase31_wave11_fourier_motzkin_and_dense_simplex.rs`)

Implemented, verified, and frozen-benchmarked **Wave 11** under `#![forbid(unsafe_code)]`, zero new external Cargo dependencies (`--locked`), strict Clippy `-D warnings`, **421 / 421 tests PASS**, and **16 zero-`sorry` Lean 4 core theorems**.

---

## 1. Universal First-Principles Upgrades (Wave 11)

1. **Exact Fourier–Motzkin / Implied-Free Degree-2 Continuous Column Elimination (`src/search/presolve/strengthen.rs::eliminate_fourier_motzkin_deg2_cols`, Achterberg et al. 2020 §3.3.2):**
   * Works at ANY problem scale (including `> 100k`-row layered DAGs like `map14860-20`!).
   * Whenever an unfixed continuous variable `x_e` appears in exactly two alive one-sided inequalities with opposing directions (`x_e <= f_up(x_-)` and `x_e >= f_lo(x_-)`), substitutes `x_e = f_up` (for `c[e] <= 0`, when `f_up in [lx[e], ux[e]]` always) or `x_e = f_lo` (for `c[e] >= 0`, when `f_lo in [lx[e], ux[e]]` always), collapsing multi-layer continuous chains with minimal/zero fill-in (`20`-layer DAG verified collapsing to `<= 2` rows in `tests/phase31_wave11_fourier_motzkin_and_dense_simplex.rs`).
2. **Density-Aware Hypersparse vs. Sequential-Sweep Simplex Dispatch (`src/search/sparse_simplex.rs`):**
   * Precomputes `base_lu_nnz` once per Markowitz factorization and dispatches `ftran_sparse` / `btran_unit` to the zero-alloc sequential cache-hot sweep whenever `m <= 256 || (m <= 512 && base_lu_nnz >= 10 * m)`, eliminating Gilbert–Peierls DFS overhead on compact dense matrices (`gsvm2rl3` node throughput `+32%`, `99 → 131` nodes; `qnet1` restored to `Optimal 16,029.69` in `1.63 s`).
3. **Compact-Model Root Heuristic Budget Cap & Warm-Incumbent FJ Continuation (`src/search/mip.rs`):**
   * Caps combined root sub-MIP heuristics at `min(320 ms, rem/6)` on compact MILPs (`n <= 500 && m <= 400`) so high-throughput B&B gets 80%+ of the clock.
   * On large MILPs (`n >= 5_000`) once a feasible incumbent exists, warm-starts alternating `feasibility_jump` restarts directly from `best_x` so 100% of their steps execute Luteberget–Sartor objective-cutoff polish (`neos-827015` `68.79 → 47.16`; `map14860-20` `-56 → -62`).
4. **Lean 4 Theorem 16 (`formal/kortralcert/KortralCert/Presolve.lean::fourier_motzkin_deg2_elim_sound`):**
   * Machine-checked zero-`sorry` proof of Fourier–Motzkin degree-2 continuous column elimination soundness (16 zero-`sorry` Lean 4 core theorems total).

---

## 2. Frozen Multi-Suite Benchmark (`scripts/frozen_sota_bench.py`, Binary SHA-256 `e41e7ec86559bfbf...`, Apple M4 Max)

| Panel | Budget | Kortral (`421/421` tests) | HiGHS 1.16.1 (4t) | Verified Head-to-Head & Highlights |
|---|---:|---|---|---|
| **`specs/94` Held-Out (12 models)** | `5.0 s` | `8/12` feas, `2` Opt, **`0` overruns (`sgm=3.47 s`, `max=4.94 s`)**, **`0` unsound** | `9/12` feas, `2` Opt, `6` overruns (`sgm=3.68 s`, `max=5.85 s`) | `drayage-25-27`: `108,503 / 96,631` (within `6.2%` of opt); `map14860-20`: **`-62.00`** (all-time best); `neos-827015`: **`47.16`**; `gsvm2rl3`: **`131` nodes (+32%)**; `sp97ic`: `512.0M` vs HiGHS `999.7M` |
| **`tmp/86` Collection + Indicators (12 models)** | `2.0 s` | **`7/12` feas, `2` Opt (`beavma 0.45 s`, `qnet1 1.63 s`), `0` overruns (`max=2.01 s`), `0` unsound** | `6/12` feas, `2` Opt, `1` overrun, `4` `READ_ERR` | **`3W / 6T / 3L` Primal (even with HiGHS-4t!)**, `ger50_17_trans`: `9,498` (`6.1×` cheaper than HiGHS); `shipschedule3shipsi`: `-78,750`; `ghoulomb4-9-10i`: `65.0` |
| **`31-MIPLIB 2017` Dev Panel** | `2.0 s` | **`31/31` feas, `13` Opt, `0` overruns (`sgm=1.05 s`, `max=1.96 s`), `0/31` unsound** | `26/31` feas, `2` Opt, `2` overruns (`sgm=1.91 s`) | **`21W / 10T / 0L` Primal AND `21W / 10T / 0L` Dual (`0` losses on both, `1.82×` faster SGM!)** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **421 / 421 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **16 zero-`sorry` Lean 4 core theorems**
