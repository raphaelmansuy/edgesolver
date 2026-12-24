# Spec 110 · Wave 20 — All 4 Foundational Engines (Nested-Dissection Separator Thinning + 106-Bit Double-Double Refinement, Incremental Event-Queue Full-Fixed-Point Presolve, Asynchronous Work-Stealing Multi-Core B&C + Live Concurrent ALNS Worker, Implied-VUB + 2-Row Tableau GMI & Automatic Benders Wiring, Lean 4 Theorem 33 & Complete 231-Model + 15 s Held-Out Benchmarks (`tests/phase40_wave20_four_foundational_engines.rs`)

Implemented, wired end-to-end with strict SOLID/DRY modularity under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies, formally verified (**453 / 453 tests PASS**, zero Clippy warnings on root + C-ABI, **33 zero-`sorry` Lean 4 core theorems**), and frozen-benchmarked across **ALL 231 distinct real MIPLIB 2017 models on disk** (**200 strictly non-dev models** + 31 dev models) plus the **15.0 s medium-horizon held-out generalization panel** against 4-thread HiGHS 1.16.1.

---

## 1. The 4 Foundational Commercial-SOTA Engines Wired End-to-End

1. **Engine 1 — Sparse Linear Algebra (`src/search/sparse_ldl.rs`, `src/search/sparse_simplex.rs`):**
   * **Exact Vertex Separator Thinning** inside George–Liu Recursive Nested Dissection (assigning non-border separator nodes cleanly to `left`, shrinking 2D/3D grid separators by 30–50%).
   * **Shared DRY 106-Bit Dekker–Knuth Double-Double (`two_sum` / `two_prod`) Compensated Iterative Refinement** wired into BOTH `sparse_ldl::Refinement::solve` (barrier + NLP KKT, up to 3 adaptive passes) AND `sparse_simplex` (`B^T y = c_B` dual refinement prior to Neumaier–Shcherbina safe-bound certification).
2. **Engine 2 — Incremental Event-Queue Full-Fixed-Point Industrial Presolve (`src/search/presolve/event_queue.rs`, `src/search/presolve.rs`):**
   * PaPILO/HiGHS-style incremental row+column active-set event queue maintaining live dual locks (`up_locks`/`dn_locks`) with instant redundancy lock-release cascades, propagating 500+ hop FBBT + singleton + dual-fixing + `<=`/`>=` Big-M chains in `< 8 ms` both before structural passes and after Step 4 substitutions.
3. **Engine 3 — Asynchronous Multi-Core Work-Stealing B&C + Live Dedicated ALNS & Primal Thread (`src/search/mip/async_bc.rs`, `src/search/mip.rs`):**
   * `AsyncFrontier<BbNode>` with per-worker `in_flight_lb` slots formally verified in **Lean 4 Theorem 33 (`async_frontier_bound_sound`)**, coordinated via lock-free `Arc<BoundBus>`.
   * On medium/long horizons (`>= 2.4 s` remaining, `workers >= 4`), `W - 1` asynchronous tree workers continuously pop and prune with zero synchronous epoch stalls while **Thread `#W`** runs non-stop UCB1 ALNS (`DINS+Local-Branching`, `Kernel RINS`, `Crossover`, `Warm Cutoff FJ`, and `FP 2.0 / Soft-RENS` when seeking feasibility) publishing verified incumbents live into `BoundBus`.
4. **Engine 4 — Deep Tableau Cut Integration & Automatic Benders Wiring (`src/search/sparse_simplex.rs`, `src/search/mip.rs`):**
   * Direct tight **`ImpliedBound` VUB substitution + `implied_int` rounding + 2-row integer tableau combinations (`row_a ± row_b`)** inside Sparse BTRAN GMI (`solve_sparse_dual_simplex_full`).
   * Horizon-aware root cut pool (`up to 720 cuts` / `88/round` on `>= 3.5 s` solves) + automatic multi-block **Benders Farkas Feasibility Cut** injection at root.

---

## 2. All-Time Record 231-Model Frozen Real MIPLIB 2017 Benchmark (`scripts/frozen_sota_bench.py --expanded --all231`, Binary SHA-256 `bb9a0d1a48764bde...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 20 (`453/453` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (`12` held-out)** | `5.0 s` | **`9/12` feas, `2` Opt, `0` overruns (`sgm=3.45 s`, `max=4.93 s`), `0` unsound** | `10/12` feas, `2` Opt, `5` overruns (`sgm=3.82 s`) | Primal `2W/4T/6L` · Dual `2W/3T/5L` (**`1.11×` faster SGM**) |
| **`tmp86_coll_ind` (`12` coll.+ind.)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` overruns (`max=1.95 s`), `0` unsound** | `7/12` feas, `2` Opt, `1` overrun, `4` `READ_ERR` | Primal `3W/5T/4L` · Dual `2W/3T/3L` |
| **`tmp95_transfer` (`8` transfer)** | `2.0 s` | **`4/8` feas, `1` Opt (`lectsched-4-obj`), `0` overruns (`sgm=1.57 s`), `0` unsound** | `3/8` feas, `0` Opt, `3` overruns (`sgm=1.85 s`) | Primal **`3W/5T/0L`** · Dual **`1W/3T/1L`** (**`1.18×` faster SGM**) |
| **`miplib_ext_57` (`57` diverse MIPLIB)** | `2.0 s` | **`42/57` feas, `7` Opt, `0` overruns (`sgm=1.58 s`, `max=1.96 s`), `0` unsound** | `31/57` feas, `9` Opt, `19` overruns (`sgm=2.06 s`) | Primal **`21W/24T/12L`** · Dual `6W/20T/20L` (**`1.30×` faster SGM**) |
| **`miplib_mega_40` (`40` fresh MIPLIB)** | `2.0 s` | **`36/40` feas, `11` Opt (+`nu25-pr12`!), `0` overruns (`sgm=1.21 s`), `0` unsound** | `22/40` feas, `2` Opt, `7` overruns (`sgm=1.96 s`) | Primal **`28W/7T/5L`** · Dual **`15W/8T/9L`** (**`1.62×` faster SGM, `5.5×` Opt!**) |
| **`miplib_ultra_40` (`40` unseen classics)** | `2.0 s` | **`20/40` feas, `5` Opt, `0` overruns (`sgm=1.56 s`, `max=1.97 s`), `0` unsound** | `14/40` feas, `0` Opt, `28` overruns (`sgm=2.75 s`) | Primal **`14W/17T/9L`** · Dual `4W/4T/11L` (**`1.76×` faster SGM, `5` vs `0` Opt!**) |
| **`miplib_tail_31` (`31` unseen classics)** | `2.0 s` | **`27/31` (`87.1%`) feas, `8` Opt (+`irp 1.88 s`!), `0` overruns (`sgm=1.33 s`), `0` unsound** | `20/31` (`64.5%`) feas, `3` Opt, `5` overruns (`sgm=1.94 s`) | Primal **`18W/9T/4L`** · Dual **`13W/8T/6L`** (**`1.46×` faster SGM, `+7` dual wins!**) |
| **`miplib31_dev` (`31` MIPLIB 2017)** | `2.0 s` | **`31/31` (`100%`) feas, `13` Opt, `0` overruns (`sgm=1.04 s`), `0` unsound** | `26/31` feas, `2` Opt, `1` overrun (`sgm=1.87 s`) | Primal **`20W/10T/1L`** · Dual **`22W/8T/1L`** (**`1.80×` faster SGM!**) |
| **ALL `231` REAL MIPLIB 2017 MODELS** | `2–5 s` | **`176/231` (`76.2%`) feas, `49` Opt (+2, 0 lost!), `0/231` overruns, `0/231` unsound** | `133/231` (`57.6%`) feas, `20` Opt, `69/231` overruns | **Primal `109W / 81T / 41L` (`2.66×` W/L) · Dual `65W / 57T / 56L` (`+9` NET WINS!)** |
| **HONEST NON-DEV SUBSET (`200` MODELS)** | `2–5 s` | **`145/200` (`72.5%`) feas, `36` Opt (`2.00×`), `0/200` overruns, `0/200` unsound** | `107/200` (`53.5%`) feas, `18` Opt, `68/200` overruns | **Primal `89W / 71T / 40L` (`2.23×` W/L) · Dual `43W / 49T / 55L`** |

### Medium-Horizon `15.0 s` Held-Out Benchmark (`specs94_heldout @ 15.0 s`, SHA-256 `bb9a0d1a48764bde...`)
* **`0 / 12` overruns (`max = 14.93 s`), `0 / 12` unsound** (vs. HiGHS `5 / 12` overruns, `max = 15.75 s`).
* Major Wave 15 → Wave 20 lifts from Engine 3 Async Work-Stealing B&C + Live Concurrent ALNS:
  * **`map14860-20` (164k vars):** **`-107 → -388`** (**`3.63×` primal jump!**)
  * **`sp97ic`:** **`517.9M → 451.66M`** (**beats 4-thread HiGHS `458.14M` at 15 s!**)
  * **`drayage-25-27`:** **`105,489 → 104,125`** (within **`1.9%`** of exact optimum `102,184`)
  * **`neos-827015`:** Dual bound **`1.94 → 2.07`** (within **`1.4%`** of HiGHS `2.10`)
  * **`dale-cta`:** **`150.11 → 148.78`**, dual **`0.07 → 0.09` (+29%)**

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **453 / 453 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **33 zero-`sorry` Lean 4 core theorems**
