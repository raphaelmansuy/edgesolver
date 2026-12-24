# Spec 106 · Wave 16 — Probing-Guided Big-M Tightening, Concurrent Root LP Portfolio Racing (`Simplex || Barrier`), Strict-SPD `LDL^T` + Deadline-Guarded Markowitz LU, Large-Scale DINS + Local-Branching LNS, Lean 4 Theorem 22 & 160-Model Frozen MIPLIB Benchmark (`tests/phase36_wave16_probed_bigm_concurrent_root_dins.rs`)

Implemented, formally verified (**437 / 437 tests PASS**, zero Clippy warnings on root + C-ABI, **22 zero-`sorry` Lean 4 core theorems**), and frozen-benchmarked **Wave 16** across an expanded **160-model real MIPLIB 2017 benchmark suite** (**129 strictly non-dev models** + 31 dev models) against 4-thread HiGHS 1.16.1 under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies.

---

## 1. Commercial-SOTA First-Principles & TRIZ Innovations Implemented in Wave 16

1. **Wave 16A — Probing-Guided Implied-Bound Coefficient Tightening (`src/search/presolve/probing.rs`, `src/search/presolve.rs`, Achterberg et al. 2020 §3.6.3 — Gurobi / SCIP 10.1 / HiGHS):**
   * Reuses the live sparse-worklist probing maps `m0` ($y = 0$) and `m1` ($y = 1$) in L1 cache to compute branch-conditioned row activities on every touched one-sided row containing $y$, tightening Big-M coefficients $a_y$ (and RHS when slack clears `y = 0`) far beyond global Big-M tightening, followed by a post-probing $O(\text{nnz})$ `merge_parallel_rows` pass.
2. **Wave 16B — Concurrent 2-Thread Root LP Portfolio Racing (`Simplex || Mehrotra+Gondzio+Woodbury Barrier`, Gurobi `Method=3` / COPT 9 / Xpress `DEFAULTALG=4` — `src/search/mip.rs`, `src/search/ipm.rs`, `src/search/sparse_simplex.rs`):**
   * Adds lightweight `AtomicBool` early-cancellation hooks (`solve_ipm_cancellable`, `solve_sparse_dual_simplex_cancellable`) and races **Sparse Dual Simplex** against **Mehrotra + Gondzio + Woodbury Barrier** on contested cold-start root LPs (`1,000 <= m <= 6,000, nnz <= 120,000`).
   * Resolves the classic Simplex-vs.-Barrier contradiction with zero compromise: Barrier wins `dg012142` (`757,818` dual, `11.89M` primal, `13×` better than HiGHS), while Dual Simplex wins `lrn` (`44.07M`) and `set3-20` (`1.35M / 49,660`). If both hit deadline, retains `max(lb_simplex, lb_ipm)` (sound via Lean 4 Theorem 17).
3. **Wave 16C — Strict-SPD `SymbolicLdl::factorize_spd` + Deadline-Guarded Markowitz LU `SparseBasis::factorize_with_deadline` (`src/search/sparse_ldl.rs`, `src/search/ipm.rs`, `src/search/sparse_simplex.rs`, `src/search/crossover.rs`):**
   * Expanding to 160 models uncovered a `20.93 s` overrun on `cmflsp50-24-8-8.mps` caused by SPD LP normal equations ($M = A D^2 A^T + \text{reg}\,I$) falling back into the $O(m^3)$ indefinite Bunch–Kaufman saddle-point solver on tiny pivots at `reg = 1e-10`.
   * Strict-SPD `factorize_spd` returns `None` immediately on any non-positive pivot so `ipm.rs`'s regularization ladder (`reg *= 100`) recovers in milliseconds, while `SparseBasis::factorize_with_deadline` guards dense crossover/simplex fill-in every 32 steps.
   * **Impact:** `cmflsp50-24-8-8.mps @ 2.0 s` dropped **`23.93 s → 1.70 s` (`14.1×` faster)** with tighter dual bound (`54,633,108`), achieving **`0 / 160` overruns across the entire 160-model suite!**
4. **Wave 16D — Large-Scale RINS (`n <= 200,000`) + True DINS & Fischetti–Lodi Local-Branching LNS + Coordinator Mid-Horizon LNS & Deep-Node Feasibility LNS (`src/search/mip.rs`, Ghosh 2007 / Fischetti & Lodi 2003 / Danna et al. 2005):**
   * Lifts RINS scale cap from `30k → 200k` vars, introduces `dins_local_branching_lns` (triply-consistent soft-fixing + Hamming-distance Local-Branching cut $\sum_{\text{inc}=0} x_j + \sum_{\text{inc}=1} (1 - x_j) \le K$), and adds a time-scheduled B&C coordinator LNS + Deep-Node Soft-RENS Feasibility LNS scheduler for medium/long budgets (zero cost on 2 s solves).
5. **Lean 4 Theorem 22 (`formal/kortralcert/KortralCert/Presolve.lean::probed_bigm_tighten_sound`):**
   * Zero-`sorry` machine-checked soundness proof of Wave 16A probing-guided Big-M coefficient tightening (**22 zero-`sorry` Lean 4 core theorems** total).

---

## 2. Expanded 160-Model Frozen SOTA Benchmark (`scripts/frozen_sota_bench.py --expanded --mega`, Binary SHA-256 `f51d3f342e61460b...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 16 (`437/437` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (`12` held-out)** | `5.0 s` | **`9/12` feas, `2` Opt, `0` overruns (`sgm=3.36 s`, `max=4.93 s`), `0` unsound** | `10/12` feas, `2` Opt, `5` overruns (`sgm=3.83 s`) | Primal `3W/4T/5L` · Dual `2W/3T/5L` (**`1.14×` faster SGM**) |
| **`tmp86_coll_ind` (`12` coll.+ind.)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` overruns (`max=1.94 s`), `0` unsound** | `7/12` feas, `2` Opt, `1` overrun, `4` `READ_ERR` | Primal `3W/5T/4L` · Dual `2W/3T/3L` |
| **`tmp95_transfer` (`8` transfer)** | `2.0 s` | **`4/8` feas, `1` Opt (`lectsched-4-obj`), `0` overruns (`sgm=1.56 s`), `0` unsound** | `3/8` feas, `0` Opt, `3` overruns (`sgm=1.83 s`) | Primal **`3W/5T/0L`** · Dual **`1W/2T/1L`** (**`1.17×` faster SGM**) |
| **`miplib_ext_57` (`57` diverse MIPLIB)** | `2.0 s` | **`43/57` feas, `8` Opt, `0` overruns (`sgm=1.61 s`, `max=1.95 s`), `0` unsound** | `31/57` feas, `9` Opt, `19` overruns (`sgm=2.04 s`) | Primal **`22W/24T/11L`** · Dual `6W/20T/20L` (**`1.27×` faster SGM**) |
| **`miplib_mega_40` (`40` fresh MIPLIB)** | `2.0 s` | **`37/40` (`92.5%`) feas, `10` Opt, `0` overruns (`sgm=1.26 s`, `max=1.97 s`), `0` unsound** | `23/40` (`57.5%`) feas, `2` Opt, `9` overruns (`sgm=2.03 s`) | Primal **`28W/5T/7L`** · Dual **`14W/9T/10L`** (**`1.61×` faster SGM, `5×` Opt!**) |
| **`miplib31_dev` (`31` MIPLIB 2017)** | `2.0 s` | **`31/31` (`100%`) feas, `13` Opt, `0` overruns (`sgm=1.01 s`, `max=1.96 s`), `0` unsound** | `26/31` feas, `2` Opt, `1` overrun (`sgm=1.87 s`) | Primal **`20W/11T/0L`** · Dual **`23W/7T/1L`** (**`1.85×` faster SGM!**) |
| **ALL `160` REAL MIPLIB MODELS** | `2–5 s` | **`131/160` (`81.9%`) feas, `36` Opt, `0/160` overruns, `0/160` unsound** | `100/160` (`62.5%`) feas, `17` Opt, `38/160` overruns | **Primal `79W / 54T / 27L` (`2.93×` W/L) · Dual `48W / 44T / 40L` (`+8` net wins!)** |
| **HONEST NON-DEV SUBSET (`129` MODELS)** | `2–5 s` | **`100/129` (`77.5%`) feas, `23` Opt, `0/129` overruns, `0/129` unsound** | `74/129` (`57.4%`) feas, `15` Opt, `37/129` overruns | **Primal `59W / 43T / 27L` (`2.19×` W/L) · Dual `25W / 37T / 39L`** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **437 / 437 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **22 zero-`sorry` Lean 4 core theorems**
