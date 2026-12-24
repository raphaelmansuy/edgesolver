# Spec 104 · Wave 14 — Gondzio Multiple Centrality Correctors, Dual-Cost Column Domination, Hybrid VSIDS + 8-Worker B&C, 2-Row Continuous-Canceling Split Cuts, Lean 4 Theorem 19 & Expanded 103-Model Frozen MIPLIB Benchmark (`tests/phase34_wave14_gondzio_domination_vsids_split_cuts.rs`)

Implemented, verified, and frozen-benchmarked **Wave 14** across an expanded **103-model real MIPLIB 2017 benchmark suite** under `#![forbid(unsafe_code)]`, zero new external Cargo dependencies (`--locked`), strict Clippy `-D warnings`, **430 / 430 tests PASS**, and **19 zero-`sorry` Lean 4 core theorems**.

---

## 1. Commercial-SOTA First-Principles Innovations Implemented (Wave 14)

1. **Gondzio (1996) Multiple Centrality Corrector (`src/search/ipm.rs`, Gurobi 14 / MOSEK / COPT 9 / Clarabel):**
   * When Mehrotra step is blocked (`min(ap, ad) < 0.90`), reuses the exact same Cholesky/`LDL^T` + Woodbury factor to project trial complementarity outliers back into $[0.1\,\mu_{\text{target}},\; 10.0\,\mu_{\text{target}}]$, with strictly monotone acceptance (`min(ap_g, ad_g) > min(ap, ad) + 0.05`).
2. **Exact Dual-Cost Identical-Support Binary Column Domination (`src/search/presolve/strengthen.rs::fix_dominated_binary_columns`, Achterberg et al. 2020 §3.5.2 — Gurobi / SCIP 10.1):**
   * $O(\text{nnz})$ canonical column hashing with exact `f64` verification: whenever two binary columns `a, b` share identical `(row, coeff)` entries, satisfy `c[a] <= c[b]`, and belong to a shared SOS1 clique `x_a + x_b <= 1`, fixes dominated clone `x_b = 0` immediately.
3. **Hybrid VSIDS Conflict-Activity + Structural-Degree + Pseudocost Branching & 8-Worker Deterministic Parallel B&C (`src/search/mip.rs`, Achterberg 2009 / SCIP 10.1 / Gurobi):**
   * Bumps exponential VSIDS activity on every learned conflict variable (`vsids_inc *= 1.05`), blends normalized VSIDS + column degree into `Pseudocosts::score` to break degenerate zero-gain pseudocost ties, and scales deterministic work-epoch parallel B&C from `4 → 8` CPU workers.
   * **Impact on held-out `gsvm2rl3.mps`:** Primal jumped from **`0.59 → 0.34`** (hitting the `0.3365` exact optimum region and **beating 4-thread HiGHS 1.16.1's `0.39`!**).
4. **Balas / Cornuéjols 2-Row Continuous-Canceling Split / c-MIR Cuts (`src/search/cuts.rs::separate_two_row_split_cuts`):**
   * Pairs active tight rows with opposite signs on a shared nonzero continuous variable `u`, forms the exact positive linear combination canceling `u`, and separates exact complemented MIR (`c-MIR`) cuts.
5. **Lean 4 Theorem 19 (`formal/kortralcert/KortralCert/Presolve.lean::dominated_column_fix_zero_sound`):**
   * Zero-`sorry` machine-checked proof of SOS1 identical-column domination soundness (**19 zero-`sorry` Lean 4 core theorems** total).

---

## 2. Expanded 103-Model Frozen SOTA Benchmark (`scripts/frozen_sota_bench.py --expanded`, Binary SHA-256 `701614c0834f9c06...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 14 (`430/430` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (12 held-out)** | `5.0 s` | **`9/12` feas, `2` Opt, `0` overruns (`sgm=3.47 s`), `0` unsound** | `9/12` feas, `2` Opt, `6` overruns (`sgm=3.74 s`) | Primal **`3W/5T/4L`** · Dual `1W/4T/4L` (`gsvm2rl3 0.34` beats HiGHS `0.39`; `sp97ic 454.2M` beats HiGHS `999.7M`; `proteindesign LB 1,174` ties HiGHS) |
| **`tmp86_coll_ind` (12 coll.+ind.)** | `2.0 s` | **`8/12` feas, `3` Opt, `0` overruns (`max=1.95 s`), `0` unsound** | `6/12` feas, `2` Opt, `2` overruns, `4` `READ_ERR` | Primal **`4W/5T/3L`** · Dual `2W/3T/3L` |
| **`tmp95_transfer` (8 transfer)** | `2.0 s` | **`4/8` feas, `0` overruns (`sgm=1.95 s`), `0` unsound** | `2/8` feas, `5` overruns (`sgm=2.14 s`) | Primal **`3W/5T/0L`** · Dual **`1W/2T/0L`** (`comp08-2idx`: `39/37` vs HiGHS `186/2`) |
| **`miplib_ext_40` (40 diverse MIPLIB)** | `2.0 s` | **`27/40` feas, `4` Opt (`blend2`, `cap6000`, `neos-913984`, `gt2`), `1` overrun (`sgm=1.72 s`), `0` unsound** | `20/40` feas, `2` Opt, `22` overruns (`sgm=2.84 s`) | Primal **`14W/20T/6L`** · Dual `10W/6T/14L` (**`1.65×` faster SGM!**) |
| **`miplib31_dev` (31 MIPLIB 2017)** | `2.0 s` | **`31/31` feas, `13` Opt, `0` overruns (`sgm=1.07 s`), `0` unsound** | `26/31` feas, `2` Opt, `1` overrun (`sgm=1.93 s`) | Primal **`21W/10T/0L`** · Dual **`21W/10T/0L`** (**`1.80×` faster SGM!**) |
| **GRAND TOTAL (`103` REAL MIPLIB MODELS)** | `2–5 s` | **`79/103` (`76.7%`) feas, `22` Opt, `1/103` overruns, `0/103` unsound** | `63/103` (`61.2%`) feas, `8` Opt, `36/103` overruns | **Primal `45W / 45T / 13L` (`3.46×` W/L) · Dual `35W / 25T / 21L` (`+14` net wins!)** |
| **NON-DEV SUBSET (`72` MODELS, excl. `miplib31`)** | `2–5 s` | **`48/72` (`66.7%`) feas, `9` Opt, `1/72` overruns, `0/72` unsound** | `37/72` (`51.4%`) feas, `6` Opt, `35/72` overruns | **Primal `24W / 35T / 13L` (`1.85×` W/L) · Dual `14W / 15T / 21L`** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **430 / 430 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **19 zero-`sorry` Lean 4 core theorems**
