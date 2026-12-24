# Spec 109 · Wave 19 — Homogeneous Self-Dual Embedding (HSD), Balas Lift-and-Project Cuts, 3..=4-Row Multi-Row Aggregation c-MIR, Mid-Tree Dynamic Restarts, ConcurrentMIP Portfolio, Endgame Polishing, Automatic Block-Angular Benders Decomposition, Günlük–Linderoth Perspective Cuts, Lean 4 Theorems 30–32 & Complete 231-Model Frozen Real MIPLIB 2017 Benchmark (`tests/phase39_wave19_hsd_benders_lap_perspective_concurrent.rs`)

Implemented, formally verified (**449 / 449 tests PASS**, zero Clippy warnings on root + C-ABI, **32 zero-`sorry` Lean 4 core theorems**), and frozen-benchmarked **Wave 19** across **ALL 231 distinct real MIPLIB 2017 models on disk** (**200 strictly non-dev models** + 31 dev models) against 4-thread HiGHS 1.16.1 under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies.

---

## 1. Seven Major Commercial-SOTA Subsystems Implemented in Wave 19

1. **Homogeneous Self-Dual Embedding (`src/search/hsd.rs::solve_standard_lp_hsd`, Item #10, Ye–Todd–Mizuno 1994 / MOSEK / Clarabel):** Single lifted $(\tau, \kappa)$ Mehrotra predictor–corrector barrier pass over one SPD Cholesky factor certifying **Optimal**, **PrimalInfeasible (Farkas ray $y$)**, and **DualInfeasible / Unbounded (primal ray $x$)** simultaneously with zero artificial bounds.
2. **Exact Balas Lift-and-Project Disjunctive Cuts (`src/search/cuts.rs::separate_balas_lift_and_project_cuts`, Item #14, Balas 1979 / Balas–Ceria–Cornuéjols 1993):** Pairs opposing-sign active rows touching fractional binaries $x_k \in (0, 1)$, shifts bounded variables to $z_j \ge 0$, and emits exact convex-hull disjunctive cuts $\sum_{j\neq k} \min(\lambda_0 a_{0,j}, \lambda_1 a_{1,j}) z_j + (\lambda_0 \beta_0 - \lambda_1 \beta_1) x_k \le \lambda_0 \beta_0$.
3. **3..=4-Row Continuous-Canceling Shared-Aggregation c-MIR (`src/search/cuts.rs::separate_multi_row_cmir_cuts`, Item #15, SCIP 10.1 `sepa_aggregation`):** Chains up to 4 tight rows (including pure-continuous flow/inventory balance rows) canceling opposing-sign continuous terms before exact `implied_int` c-MIR rounding.
4. **Mid-Tree Dynamic Restarts with Global Cut Preservation (`src/search/mip.rs`, Item #20, Gurobi / SCIP / HiGHS):** Re-presolves and restarts cleanly carrying `active_lp + global_pool` whenever an in-tree incumbent unlocks `>= 12%` root reduced-cost + FBBT integer fixings.
5. **`ConcurrentMIP` Portfolio (`src/search/mip.rs::solve_mip_concurrent_portfolio`, Item #26) + Endgame Polishing Mode (`MIPFocus=1`, Item #27):** Races 2–4 diverse seeded full-MIP workers with sound max-dual / best-primal reduction, and launches an endgame Local-Branching polish burst in the final 15% of medium/long solves.
6. **Automatic Block-Angular Benders Decomposition (`src/search/benders.rs`, Item #28, Benders 1962):** $O(\text{nnz})$ BFS bipartite decomposition into master integers + $K$ independent continuous recourse blocks (`detect_block_angular`), with self-certifying Benders Optimality & sign-agnostic Farkas Feasibility cut separation (`separate_benders_block`).
7. **Exact Günlük–Linderoth Perspective Cuts (`src/search/minlp.rs::separate_perspective_cut`, Item #29, Günlük & Linderoth 2010):** Exact perspective cuts $t \ge (2\bar{x}/\bar{y}) x - (\bar{x}/\bar{y})^2 y$ for indicator-linked convex quadratics $t \ge x^2 / y$.
8. **Lean 4 Theorems 30, 31 & 32 (`formal/kortralcert/KortralCert/Presolve.lean`):** `balas_disjunctive_cut_sound`, `perspective_cut_sound`, and `benders_opt_cut_sound` (**32 zero-`sorry`, zero-Mathlib Lean 4 core soundness theorems** total!).

---

## 2. Complete 231-Model Frozen Real MIPLIB 2017 Benchmark (`scripts/frozen_sota_bench.py --expanded --all231`, Binary SHA-256 `a54f54e73bb30b26...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 19 (`449/449` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (`12` held-out)** | `5.0 s` | **`9/12` feas, `2` Opt, `0` overruns (`sgm=3.46 s`, `max=4.93 s`), `0` unsound** | `10/12` feas, `2` Opt, `5` overruns (`sgm=3.70 s`) | Primal `3W/4T/5L` · Dual `2W/3T/5L` (**`1.07×` faster SGM**) |
| **`tmp86_coll_ind` (`12` coll.+ind.)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` overruns (`max=2.02 s`), `0` unsound** | `6/12` feas, `2` Opt, `2` overruns, `4` `READ_ERR` | Primal `3W/6T/3L` · Dual `2W/3T/3L` |
| **`tmp95_transfer` (`8` transfer)** | `2.0 s` | **`4/8` feas, `1` Opt (`lectsched-4-obj`), `0` overruns (`sgm=1.60 s`), `0` unsound** | `3/8` feas, `0` Opt, `3` overruns (`sgm=1.83 s`) | Primal **`3W/5T/0L`** · Dual **`1W/2T/1L`** (**`1.14×` faster SGM**) |
| **`miplib_ext_57` (`57` diverse MIPLIB)** | `2.0 s` | **`41/57` feas, `7` Opt, `0` overruns (`sgm=1.60 s`, `max=1.96 s`), `0` unsound** | `31/57` feas, `8` Opt, `23` overruns (`sgm=2.16 s`) | Primal **`22W/25T/10L`** · Dual `6W/20T/20L` (**`1.35×` faster SGM**) |
| **`miplib_mega_40` (`40` fresh MIPLIB)** | `2.0 s` | **`35/40` feas, `10` Opt, `0` overruns (`sgm=1.21 s`, `max=1.96 s`), `0` unsound** | `21/40` feas, `2` Opt, `8` overruns (`sgm=1.98 s`) | Primal **`30W/5T/5L`** · Dual **`13W/9T/9L`** (**`1.64×` faster SGM, `5×` Opt!**) |
| **`miplib_ultra_40` (`40` unseen classics)** | `2.0 s` | **`20/40` feas, `5` Opt, `0` overruns (`sgm=1.53 s`, `max=1.96 s`), `0` unsound** | `14/40` feas, `0` Opt, `28` overruns (`sgm=2.79 s`) | Primal **`14W/18T/8L`** · Dual `6W/3T/11L` (**`1.82×` faster SGM, `5` vs `0` Opt!**) |
| **`miplib_tail_31` (`31` unseen MIPLIB classics)** | `2.0 s` | **`27/31` (`87.1%`) feas, `7` Opt (`beasleyC3 0.05 s`, `fastxgemm 0.08 s`, `rococoC11 0.18 s`, `istanbul 0.39 s`, `sp150x300d`, `split`, `pk1`), `0` overruns (`sgm=1.35 s`), `0` unsound** | `20/31` (`64.5%`) feas, `3` Opt, `5` overruns (`sgm=1.94 s`) | Primal **`18W/9T/4L`** · Dual **`13W/8T/6L`** (**`1.44×` faster SGM, `+7` dual wins!**) |
| **`miplib31_dev` (`31` MIPLIB 2017)** | `2.0 s` | **`31/31` (`100%`) feas, `13` Opt, `0` overruns (`sgm=1.05 s`), `0` unsound** | `26/31` feas, `2` Opt, `1` overrun (`sgm=1.90 s`) | Primal **`21W/10T/0L`** · Dual **`20W/10T/1L`** (**`1.81×` faster SGM!**) |
| **ALL `231` REAL MIPLIB 2017 MODELS** | `2–5 s` | **`174/231` (`75.3%`) feas, `47` Opt, `0/231` overruns, `0/231` unsound** | `131/231` (`56.7%`) feas, `19` Opt, `75/231` overruns | **Primal `114W / 82T / 35L` (`3.26×` W/L!) · Dual `63W / 58T / 56L` (`+7` NET WINS!)** |
| **HONEST NON-DEV SUBSET (`200` MODELS)** | `2–5 s` | **`143/200` (`71.5%`) feas, `34` Opt, `0/200` overruns, `0/200` unsound** | `105/200` (`52.5%`) feas, `17` Opt, `74/200` overruns | **Primal `93W / 72T / 35L` (`2.66×` W/L!) · Dual `43W / 48T / 55L`** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **449 / 449 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **32 zero-`sorry` Lean 4 core theorems**
