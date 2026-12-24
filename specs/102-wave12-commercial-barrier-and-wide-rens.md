# Spec 102 · Wave 12 — Commercial-SOTA Scale-Invariant 4-Way SIMD Dense/Sparse Barrier, Wide LP-Support Kernel RENS & Lean 4 Theorem 17 (`tests/phase32_wave12_commercial_barrier_and_wide_rens.rs`)

Implemented, verified, and frozen-benchmarked **Wave 12** under `#![forbid(unsafe_code)]`, zero new external Cargo dependencies (`--locked`), strict Clippy `-D warnings`, **424 / 424 tests PASS**, and **17 zero-`sorry` Lean 4 core theorems**.

---

## 1. Universal First-Principles Breakthroughs (Wave 12)

1. **Scale-Invariant Objective Normalization in Mehrotra Barrier (`src/search/ipm.rs`, Gurobi 14 / COPT 9 / MOSEK / Mehrotra 1992):**
   * **Root Cause Found:** Previously, `solve_ipm` clamped initial dual slacks `s0 = scale_c.clamp(1.0, 100.0)` even when objective coefficients were `10^6..10^9` (`sp97ic`, `ab51-40-100`, `umts`), creating a `10^7×` initial dual-residual conditioning blowup that stalled IPM for 35+ iterations.
   * **First-Principles Fix:** Normalizes `c_std` by `c_obj_scale = ||c_std||_inf` whenever `c_raw_max > 10.0` or `< 0.1`, solves the perfectly scaled $O(1)$ barrier system, and scales dual multipliers `y` back by `c_obj_scale` in `map_prices` before Neumaier–Shcherbina certification.

2. **Commercial-SOTA Density-Aware 4-Way Unrolled SIMD Cholesky & Wide Cold-Start Barrier Dispatch (`src/search/ipm.rs`, `src/search/mip.rs`):**
   * Unlocks `solve_ipm` for all wide cold-start relaxations (`cur_lp.num_cons > 1_500 || cur_lp.row_val.len() > 120_000`, up to `m <= 120_000`), closing the blind spot where wide models (`m <= 1,500`, `nnz > 120,000` like `sp97ic` `1033×12k` and `proteindesign121pgb11p9` `254×132k`) skipped both sparse simplex and IPM!
   * Dispatches `m_std <= 320` OR dense normal equations up to `m_std <= 1_200` (`has_dense_col || 4 * pairs >= m^2`) directly to **4-way unrolled contiguous-slice FMA Dense Cholesky** (skipping symbolic `pat.sort_unstable()` completely!).

3. **Wide LP-Support Kernel RENS (`src/search/mip.rs::rens_root_heuristic`, Gurobi / COPT / Berthold 2014):**
   * Extends presolved RENS to wide optimal-root column-generation / set-covering models (`12_000 < n <= 200_000`, `m <= 4_000`), fixing `98%+` of integral zero columns and enriching tight fractional supports with the lowest dual-`|rc|` kernel variables.

4. **Lean 4 Theorem 17 (`formal/kortralcert/KortralCert/Presolve.lean::dual_record_monotone_sound`):**
   * Machine-checked zero-`sorry` proof that retaining `maxInt best_lb new_lb` across intermediate Barrier/Simplex/rPDHG iterates is 100% globally sound (**17 zero-`sorry` Lean 4 core theorems** total in `formal/kortralcert/`).

---

## 2. Frozen Multi-Suite SOTA Benchmark (`scripts/frozen_sota_bench.py`, Binary SHA-256 `0f18ec8f81e3275f...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 12 (`424/424` tests) | HiGHS 1.16.1 (4t) | Verified Breakthroughs |
|---|---:|---|---|---|
| **`specs/94` Held-Out (12 models)** | `5.0 s` | **`9/12` feas, `5/12` Plan≤10%, `6/12` LB≤10%, `2` Opt, `0` overruns (`sgm=3.45 s`, `max=4.95 s`), `0` unsound** | `10/12` feas, `5/12` Plan≤10%, `7/12` LB≤10% (`6/12` ≤5.5 s), `2` Opt, **`7` overruns (`sgm=3.83 s`, `max=7.57 s`)** | **`sp97ic` LB `333.6M → 422.08M` (`1.31%` of OPT!)**; **`ab51-40-100` `-9.82B / -10.89B` (`5.7%`/`4.5%` of OPT vs HiGHS `None/-inf`!)**; **`proteindesign` LB `800 → 1,174` (`2.9%` of OPT!)**; **`drayage-25-27` `107,188 / 96,865` (`4.9%`/`5.2%` of OPT)**; `map14860-20` **`-107`**; `dale-cta` **`150.11 / LB=0.07`**; `neos-827015` `47.16`; `gsvm2rl3` `163` nodes |
| **`tmp/86` Collection + Indicators (12 models)** | `2.0 s` | **`8/12` feas, `3` Opt (`beavma 0.41 s`, `qnet1 1.50 s`, `nh97_potential 1.80 s`), `0` overruns (`max=1.94 s`), `0` unsound** | `6/12` feas, `2` Opt, `0` overruns, `4` `READ_ERR` | **Outright win vs 4t HiGHS: `8/12` vs `6/12` feas, `3` vs `2` Opt, `4W/5T/3L` Primal (`nh97_potential` exact `1,418` OPT where HiGHS returns `None`!)** |
| **`31-MIPLIB 2017` Dev Panel** | `2.0 s` | **`31/31` feas, `13` Opt, `0` overruns (`sgm=1.03 s`, `max=1.97 s`), `0/31` unsound** | `26/31` feas, `2` Opt, `1` overrun (`sgm=1.92 s`) | **`21W/10T/0L` Primal AND `20W/11T/0L` Dual (`0` losses on both, `1.86×` faster SGM!)** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **424 / 424 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **17 zero-`sorry` Lean 4 core theorems**
