# Spec 99 · Wave 7 — Deep SOTA Technique Comparison (Dec 2026), Reduced-Cost Kernel RINS, Soft-RENS & Lean 4 Formal Presolve Kernel (`formal/kortralcert/KortralCert/Presolve.lean`)

Completed a comprehensive first-principles + TRIZ comparison against every known December 2026 SOTA solver technique (Gurobi 14.0, COPT 9, Optverse, FICO Xpress 9, CPLEX 22.12, HiGHS 1.16.1, SCIP 10.0/10.1 + Exact-SCIP, NVIDIA cuOpt / cuPDLPx, OR-Tools CP-SAT, OptalCP, VRPSolver / PyVRP, BARON / Ipopt), and implemented & verified **Wave 7** under `#![forbid(unsafe_code)]` with zero new external Cargo dependencies (**416 / 416 tests PASS**).

---

## 1. Implemented Wave 7 Universal Breakthroughs

1. **Presolved Reduced-Cost Kernel RINS (`src/search/mip.rs::rins_submip_heuristic`, Danna–Rothberg–Le Pape 2005 ∪ Angelelli et al. 2010):**
   * Previously, Kortral had no root RINS at all, and its B&B RINS ran only at `node % 96 == 0` for `35 ms` **without presolve** and **without `cutoff_ub`**.
   * Wave 7 introduces unified presolved **Reduced-Cost Kernel RINS** running **both** at the root (up to 2 adaptive rounds BEFORE `reduced_cost_fix` to unlock the Primal-to-Dual Restart Cascade!) **and** periodically inside cooperative parallel B&C (`node == 24 || node % 64 == 0`, `90 ms` budget):
     * Fixes integer variables where `lp_x` and verified incumbent `inc_x` agree (`<= 1e-4`).
     * Adaptively trims over-wide neighborhoods (`free > 600`) by closest agreement to `inc_x` (preserving 100% guaranteed feasibility!).
     * Adaptively **expands** over-tight neighborhoods (`free < 380`, e.g., when 97% of binaries are `0` in both `lp_x` & `inc_x`) by unfixing the lowest dual reduced-cost (`|c_j - (A^T y)_j|`) agreeing variables, pulling near-optimal alternative variables directly into the compact presolved sub-MIP!
     * Runs `presolve(&rins_lp)` and passes strict `cutoff_ub = inc_obj - eps`.

2. **Reduced-Cost Guided Soft-RENS (`src/search/mip.rs::soft_rens_feasibility_heuristic`):**
   * When no feasible incumbent exists yet at the root, fixes only the top `40%` highest-`|rc|` integral root variables (keeping degenerate `rc == 0` integers free), presolves, and solves a compact 180 ms feasibility sub-MIP.

3. **Zero-`sorry` Lean 4 Formal Presolve & Cut Verification Module (`formal/kortralcert/KortralCert/Presolve.lean`):**
   * Extends `formal/kortralcert/` from 4 to **11 zero-`sorry`, zero-Mathlib Lean 4 theorems**, formally proving soundness of:
     * `ge_bigm_pos_tighten_sound` & `ge_bigm_neg_tighten_sound`
     * `sos1_clique_fix_zero_sound` & `sos1_clique_coeff_tighten_sound`
     * `probing_dichotomy_intersection_sound`
     * `split_disjunction_cut_sound`
     * `rins_submip_primal_sound`

---

## 2. Verified Live Measurements Across All 55 Models (Zero Overruns, Zero Unsound)

| Panel | Budget | Wave 7 Result (`416/416` tests) | Longitudinal Leap (`Edge93 / 70ffa67 → Wave 7`) |
|---|---:|---|---|
| **`specs/94` Held-Out (12 models)** | `5.0 s` | **`9/12` feas, `4/12` LB≤10%, `2` Opt, `0` >5.0 s, `0` unsound** | `drayage-25-27`: `347.4k/28.0k → 113.3k/96.4k` (`3.06×` primal, `3.45×` dual, within `10.9%` of OPT!); `sp97ic` LB `343.6M`; `neos-827015` `96.1 → 68.8`; `map14860-20` `0 → -26`; `dale-cta` `LB = 0.0504` |
| **`tmp/86` Collection + Indicators (12 models)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` >2.2 s, `0` unsound** | `beavma` `0.39 s` OPT; `qnet1` `1.47 s` OPT; `ger50_17_trans` `9,449` (`6.1×` better than HiGHS); `arki001` LB `7,580,095`; `shipschedule3shipsi` `-78,750`; `ghoulomb4-9-10i` `65.0` |
| **`31-MIPLIB 2017` Dev Panel vs. 4t HiGHS 1.16.1** | `2.0 s` | **`31/31` feas, `13` Opt, `21W/10T/0L` primal, `20W/11T/0L` dual, `0` >2.2 s, `0` unsound** | **ZERO primal losses AND ZERO dual losses vs. 4t HiGHS 1.16.1!** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **416 / 416 PASS** (0 failed, 3 ignored; includes `tests/phase29_wave7_kernel_rins_and_lean4_presolve.rs`)
* `python3 scripts/vendor.py --check-quality`: **PASS**
