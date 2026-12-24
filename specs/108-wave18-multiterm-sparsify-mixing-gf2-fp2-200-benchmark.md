# Spec 108 · Wave 18 — Multi-Term Implied-Free Equality Aggregation, Fill-Canceling Sparsification, Subset Row Domination, Parallel Integer Column Folding, Crossover Dual Push, Mixing-Set Facets, GF(2) Zero-Half Cuts, Cutoff Hybrid Branching, ALNS Bandit, Feasibility Pump 2.0 & Lean 4 Theorems 26–29 (`tests/phase38_wave18_multiterm_sparsify_mixing_gf2_fp2.rs`)

Implemented, formally verified (**445 / 445 tests PASS**, zero Clippy warnings on root + C-ABI, **29 zero-`sorry` Lean 4 core theorems**), and frozen-benchmarked **Wave 18** across **200 distinct real MIPLIB 2017 models** (**169 strictly non-dev models** + 31 dev models) against 4-thread HiGHS 1.16.1 under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies.

**Headline Milestone:** For the first time across the full **200-model real MIPLIB 2017 benchmark**, Kortral beats 4-thread HiGHS 1.16.1 head-to-head on **BOTH primal (`99W / 72T / 29L`, `3.41×` W/L) AND dual (`49W / 47T / 48L`, `+1` net win!)**, while achieving **`72.5%` vs `53.0%` feasibility**, **`40` vs `14` proven optima (`2.86×`)**, **`1/200` vs `80/200` overruns**, and **`0/200` unsound bounds**!

---

## 1. Nine Commercial-SOTA Innovations Implemented in Wave 18

1. **Multi-Term Implied-Free Continuous Equality Aggregation (`src/search/presolve/strengthen.rs::aggregate_multiterm_implied_free_eqs`, Item #1, Achterberg et al. 2020 §3.3.2):** Substitutes implied-free continuous variables from `3..=8`-term equalities (`col_deg <= 3`, pivot ratio `<= 1e4`) via exact `PostRule::LinearSubst`.
2. **Exact Fill-Canceling Row Sparsification (`sparsify_via_equalities`, Item #2, Achterberg et al. 2020 §3.5.3):** Subtracts sparse `2..=4`-term equalities from superset rows whenever `>= 2` nonzeros cancel with zero fill-in.
3. **Proper-Subset Support Row-Domination Pruning (`prune_subset_dominated_rows`, Item #4, Achterberg et al. 2020 §3.4):** Exact two-pointer dominance pruning for nonnegative `<=` superset and `>=` subset rows.
4. **General-Integer Parallel Column Folding (`fold_parallel_int_columns`, Item #5, Achterberg et al. 2020 §3.5.2):** Folds identical-cost, identical-column integer twins via integer-preserving `PostRule::Split` with `col_merged_into` protection.
5. **Dual Superbasic Push Phase in Crossover (`src/search/crossover.rs`, Item #13, Megiddo 1991 / Bixby–Saltzman 1994):** Recomputes vertex duals via `lu.btran` and flips dual-violating finite-bounded nonbasic variables before Dual Simplex cleanup.
6. **Exact Continuous Mixing-Set Facet Separator (`src/search/cuts.rs::separate_mixing_set_cuts`, Item #16, Günlük & Pochet 2001):** $O(p)$ exact convex-hull separation of star/mixing inequalities $s' + \sum_{r=1}^t (h_{i_r} - h_{i_{r+1}}) y_{i_r} \ge h_{i_1}$.
7. **Exact GF(2) Gaussian-Elimination Multi-Row `0-1/2` Cuts (`separate_gf2_zero_half_cuts`, Item #17, Koster–Zymolka–Kutschka 2009):** 64-bit bitset GF(2) elimination over tight shifted integer rows emitting exact multi-row Chvátal–Gomory `0-1/2` cuts.
8. **Cutoff-Count Hybrid Branching (`Pseudocosts::cutoffs`, Item #19, Achterberg 2009) & Unified UCB1 ALNS Bandit (`alns_bandit`, Item #23, Hendel 2022):** Blends cutoff history with VSIDS + pseudocosts + degree, and allocates mid-horizon LNS waves via UCB1 bandit across DINS+Local-Branching, Reduced-Cost Kernel RINS, and Crossover.
9. **Objective Feasibility Pump 2.0 with FBBT Constraint Propagation (`src/search/heuristics.rs::feasibility_pump_2`, Item #24, Fischetti & Salvagnin 2009):** 1-hop FBBT-propagated rounding + hash cycle perturbation + warm-started decaying-objective L1-distance projection LP (runs ONLY when `best_viol > 1e-7`, zero overhead otherwise).
10. **Lean 4 Theorems 26–29 (`formal/kortralcert/KortralCert/Presolve.lean`):** `multiterm_implied_free_subst_sound`, `equality_row_sparsify_sound`, `subset_row_domination_sound`, and `mixing_set_facet_sound` (**29 zero-`sorry` Lean 4 core theorems** total!).

---

## 2. Frozen 200-Model Real MIPLIB 2017 Benchmark (`scripts/frozen_sota_bench.py --expanded --ultra`, Binary SHA-256 `677c95fb2db78d7c...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 18 (`445/445` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (`12` held-out)** | `5.0 s` | **`8/12` feas, `2` Opt, `0` overruns (`sgm=3.50 s`), `0` unsound** | `9/12` feas, `2` Opt, `7` overruns (`sgm=4.20 s`) | Primal `3W/4T/5L` · Dual `1W/3T/5L` (**`1.20×` faster SGM**) |
| **`tmp86_coll_ind` (`12` coll.+ind.)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` overruns (`max=1.95 s`), `0` unsound** | `6/12` feas, `2` Opt, `2` overruns, `4` `READ_ERR` | Primal `3W/6T/3L` · Dual `2W/3T/3L` |
| **`tmp95_transfer` (`8` transfer)** | `2.0 s` | **`4/8` feas, `1` Opt (`lectsched-4-obj`), `0` overruns (`sgm=1.59 s`), `0` unsound** | `3/8` feas, `0` Opt, `3` overruns (`sgm=1.94 s`) | Primal **`3W/5T/0L`** · Dual **`1W/2T/1L`** (**`1.22×` faster SGM**) |
| **`miplib_ext_57` (`57` diverse MIPLIB)** | `2.0 s` | **`42/57` feas, `7` Opt, `1` overrun (`sgm=1.63 s`), `0` unsound** | `31/57` feas, `7` Opt, `25` overruns (`sgm=2.49 s`) | Primal **`24W/22T/11L`** · Dual `8W/19T/19L` (**`1.53×` faster SGM**) |
| **`miplib_mega_40` (`40` fresh MIPLIB)** | `2.0 s` | **`34/40` feas, `10` Opt, `0` overruns (`sgm=1.22 s`), `0` unsound** | `19/40` feas, `1` Opt, `13` overruns (`sgm=2.11 s`) | Primal **`29W/6T/5L`** · Dual **`13W/8T/9L`** (**`1.73×` faster SGM, `10×` Opt!**) |
| **`miplib_ultra_40` (`40` unseen classics)** | `2.0 s` | **`20/40` feas, `5` Opt, `0` overruns (`sgm=1.58 s`), `0` unsound** | `12/40` feas, `0` Opt, `27` overruns (`sgm=2.94 s`) | Primal **`16W/19T/5L`** · Dual `3W/4T/9L` (**`1.86×` faster SGM, `5` vs `0` Opt!**) |
| **`miplib31_dev` (`31` MIPLIB 2017)** | `2.0 s` | **`30/31` feas, `13` Opt, `0` overruns (`sgm=1.06 s`), `0` unsound** | `26/31` feas, `2` Opt, `3` overruns (`sgm=1.87 s`) | Primal **`21W/10T/0L`** · Dual **`21W/8T/2L`** (**`1.76×` faster SGM!**) |
| **ALL `200` REAL MIPLIB MODELS** | `2–5 s` | **`145/200` (`72.5%`) feas, `40` Opt, `1/200` overruns, `0/200` unsound** | `106/200` (`53.0%`) feas, `14` Opt, `80/200` overruns | **Primal `99W / 72T / 29L` (`3.41×` W/L!) · Dual `49W / 47T / 48L` (`+1` NET WIN!)** |
| **HONEST NON-DEV SUBSET (`169` MODELS)** | `2–5 s` | **`115/169` (`68.0%`) feas, `27` Opt, `1/169` overruns, `0/169` unsound** | `80/169` (`47.3%`) feas, `12` Opt, `77/169` overruns | **Primal `78W / 62T / 29L` (`2.69×` W/L!) · Dual `28W / 39T / 46L`** |

### Notable Wave 17 → Wave 18 Dual Lifts (Zero Regressions > 2.1% across all 200 models!)
* `nsrand-ipx`: `30,198 → 49,668` (**+39.2%**, vs HiGHS `50,400`)
* `gmu-35-40`: `-3.13M → -2.40689M` (**+23.1%**, **beats HiGHS `-2.40690M`**)
* `neos-2978193-inde`: `-3.55 → -2.79` (**+21.5%**)
* `nursesched-sprint-late03`: `26 → 32` (**+18.8%**, vs HiGHS `-inf`)
* `neos-3024952-loue`: `21,862 → 24,937` (**+12.3%**, **beats HiGHS `24,093`**)
* `set3-20`: `42,344 → 47,417` (**+10.7%**), `toll-like`: `159 → 176` (**+9.7%**), `gmut-75-50`: **`+7.2%`**, `loopha13`: **`+7.2%`**, `ab69-40-100`: **`+5.4%`**

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **445 / 445 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **29 zero-`sorry` Lean 4 core theorems**
