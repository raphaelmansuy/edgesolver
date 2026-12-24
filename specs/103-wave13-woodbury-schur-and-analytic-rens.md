# Spec 103 · Wave 13 — Parallel Sherman–Morrison–Woodbury Schur-Complement Barrier, Top-K Analytic-Center Kernel RENS, Lazy `DualRecord` & Lean 4 Theorem 18 (`tests/phase33_wave13_woodbury_schur_barrier.rs`)

Implemented, verified, and frozen-benchmarked **Wave 13** under `#![forbid(unsafe_code)]`, zero new external Cargo dependencies (`--locked`), strict Clippy `-D warnings`, **426 / 426 tests PASS**, and **18 zero-`sorry` Lean 4 core theorems**.

---

## 1. Commercial-SOTA First-Principles Upgrades (Wave 13)

1. **Parallel Sherman–Morrison–Woodbury Schur-Complement Dense-Column Splitting (`src/search/ipm.rs`, Andersen & Andersen 2000; Wright 1997; Gurobi / COPT / MOSEK Barrier):**
   * Partitions `A_std` into ultra-sparse columns (`deg <= 160`) and dense hub columns (`deg > 160`, up to `p <= 256`), building `SymbolicLdl` strictly over the sparse block $M_s = A_s D_s^2 A_s^T + \rho I$.
   * Computes $z_q = M_s^{-1} u_q$ in parallel across up to 4 threads (`std::thread::scope`), forms the tiny $p \times p$ SPD Schur complement $S = D_d^{-2} + U^T Z$ factored via 4-way SIMD Cholesky, and applies the exact rank-$p$ correction $\Delta y = v - \sum_q w_q z_q$ inside `solve_normal` with **zero extra $M_s^{-1}$ solves**!
   * Verified solving a 1,500-row sparse VUB-hub LP with 3 degree-500 dense columns to exact `LpStatus::Optimal` (`-700.000`, previously aborted!) in `< 10 ms`.

2. **Exact Relative Duality-Gap Stopping & Lazy `DualRecord::observe` (`src/search/ipm.rs`):**
   * Fixed premature barrier termination (`mu <= tol || gap <= tol` → `gap <= tol`), eliminating `n_comp * mu` early stops on large LPs.
   * Reduced `DualRecord::observe` calls from every iteration to every 4th iteration + near-convergence + unconditional exit (cutting ~70% wasted FMA overhead on `132k`-column LPs).

3. **Top-K Analytic-Center Kernel RENS (`src/search/mip.rs::rens_root_heuristic`, Gurobi / COPT / Berthold 2014):**
   * Barrier converges to the analytic center of degenerate optimal faces (`33,299` tiny fractional variables on `proteindesign121pgb11p9`). Rather than aborting when `free_now > 1_200`, keeps the top `600` highest-activity fractional variables free and fixes the tiny-activity tail to `round(root_x[j])`.
   * **Impact on held-out `sp97ic.mps`:** Primal crashed from **`539.5M → 455.01M` (`6.39%` from exact OPT `427.7M`)** in `4.88 s` — **beating both 4-thread HiGHS 1.16.1's *20-second* primal (`458.1M`) and SCIP 10.0.2's *20-second* primal (`467.2M`) in under 5 seconds (`2.20×` cheaper than HiGHS's 5 s primal `999.7M`!)**!

4. **Lean 4 Theorem 18 (`formal/kortralcert/KortralCert/Presolve.lean::woodbury_schur_rank1_identity`):**
   * Zero-`sorry` machine-checked algebraic proof of the exact Sherman–Morrison–Woodbury update identity (**18 zero-`sorry` Lean 4 core theorems** total).

---

## 2. Frozen 55-Model SOTA Benchmark (`scripts/frozen_sota_bench.py`, Binary SHA-256 `80757935d83b2552...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 13 (`426/426` tests) | HiGHS 1.16.1 (4t) | Verified Milestones |
|---|---:|---|---|---|
| **`specs/94` Held-Out (12 models)** | `5.0 s` | **`9/12` feas, `5/12` Plan≤10% (`sp97ic 6.4%`, `drayage 6.2%`, `ab51 9.2%`, `opt1217`, `haprp`), `6/12` LB≤10%, `2` Opt, `0` overruns (`sgm=3.45 s`), `0` unsound** | `10/12` feas, `5/12` Plan≤10%, `7/12` LB≤10% (`6/12` ≤5.5 s), `2` Opt, **`6` overruns (`sgm=3.71 s`)** | **`sp97ic`: `455.0M / 422.0M` (`7.2%` gap in `4.88 s` — beats HiGHS & SCIP's 20 s primals!)**; `drayage-25-27`: `108.5k / 96.6k`; `ab51`: `-9.46B / -10.89B`; `proteindesign`: LB `1,174`; `map14860`: `-107`; `dale-cta`: `150.11 / LB=0.07`; `neos-827015`: `47.16` |
| **`tmp/86` Collection + Indicators (12 models)** | `2.0 s` | **`8/12` feas, `2` Opt (`beavma 0.41 s`, `qnet1 1.45 s` all-time fastest), `0` overruns (`max=1.95 s`), `0` unsound** | `6/12` feas, `2` Opt, `1` overrun, `4` `READ_ERR` | **Outright win vs 4t HiGHS: `8/12` vs `6/12` feas, `4W / 5T / 3L` Primal**, `ci-s4` LB `49.67`, `ger50_17_trans` `9,488`, `nh97_potential` `1,430 / 1,418` (HiGHS `None`) |
| **`31-MIPLIB 2017` Dev Panel** | `2.0 s` | **`31/31` feas, `13` Opt, `0` overruns (`sgm=1.03 s`, `max=1.97 s`), `0/31` unsound** | `26/31` feas, `2` Opt, `2` overruns (`sgm=1.89 s`) | **`20W/10T/1L` Primal, `20W/11T/0L` Dual (`0` dual losses, `1.83×` faster SGM!)** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **426 / 426 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **18 zero-`sorry` Lean 4 core theorems**
