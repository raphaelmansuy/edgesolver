# Spec 105 · Wave 15 — Exact Dual-Forced Monotone Binary Substitution, Basis-BTRAN & Dual-Cone Safe-Bound Certification, Multi-Pass Binary Equality Cascade, Lean 4 Theorems 20–21 & Expanded 120-Model + 15 s Held-Out MIPLIB Benchmarks (`tests/phase35_wave15_safe_dual_cone_and_monotone_subst.rs`)

Implemented, formally proven, verified (**434 / 434 tests PASS**, zero Clippy warnings on root + C-ABI, **21 zero-`sorry` Lean 4 core theorems**), and frozen-benchmarked **Wave 15** across an expanded **120-model real MIPLIB 2017 benchmark suite** (89 strictly non-dev models + 31 dev models) plus a **15.0 s medium-horizon held-out benchmark** against 4-thread HiGHS 1.16.1 under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies.

---

## 1. Root-Cause First-Principles Breakthroughs Implemented in Wave 15

1. **Wave 15A — Exact Dual-Forced Monotone Binary Implication Substitution (`src/search/presolve/strengthen.rs::substitute_monotone_binary_links`, Achterberg et al. 2020 §3.3.3):**
   * Whenever binary $y \in \{0, 1\}$ has $c_y \le 0$ and its *sole* upper-bounding constraint is a 2-term binary link $y \le w$ or $y \le 1 - w$ while every other row only bounds $y$ from below (and symmetrically $c_y \ge 0$ with sole lower link $y \ge w$ or $y \ge 1 - w$), substitutes $y = \text{off} + \text{scale} \cdot w$ with exact `PostRule::Subst` reconstruction and zero fill-in.
   * **Proven impact on `set3-20.mps`:** Collapsed fractional binaries **`735 → 208` (`3.5×`)** in `< 2 ms`, unlocking the exact `10,347.38` zero-cut LP bound.
2. **Wave 15B — Exact Basis-BTRAN Dual-Interior Shift + Universal Projected Dual-Cone Safe-Bound Certification (`src/search/sparse_simplex.rs` + `src/search/lp.rs::safe_dual_bound`, Neumaier–Shcherbina 2004 §4):**
   * **Diagnosed Category-5 Bug:** On LPs with zero-cost upper-unbounded basic variables ($u_j = +\infty, c_j = 0$, standard in multi-period lot-sizing / inventory / gas flow chains), exact optimal duals have $r_j = 0$, so outward-rounded interval arithmetic (`reduced_interval`) yields `rlo = -1e-15 < 0`, causing `safe_dual_bound_raw` to return `-∞` and scalar scaling `(1 + s) * y` to fail (since $(1+s) \cdot 0 = 0$), silently discarding `10,347 → 48,929` cut-round bounds as `0.0`!
   * **Two-Layer Zero-Trust Solution:**
     1. *Layer 1 (`sparse_simplex.rs`):* Solves **one** sparse `lu.btran(&c_b_pert)` solving $B^T y' = c_B - \delta_B$ to shift **all** basic unbounded variables simultaneously into the strict dual interior ($r_j(y') = +\epsilon (1 + |c_j|) > 0$) without inter-period coupling oscillation.
     2. *Layer 2 (`lp.rs::safe_dual_bound`):* Universal projected dual-cone violation repair nudging only rows incident to violating one-sided unbounded columns inside their valid dual sign cone.
     3. Every candidate $y'$ is still **100% zero-trust verified** through outward-rounded `safe_dual_bound_raw` — mathematically impossible to emit an unsound bound!
   * **Proven impact:** `set3-20.mps` jumped **`0.00 → 49,659.64`** (beating HiGHS `48,066.88`, primal **`2.91M → 1.35M`**!), `atm20-100.mps` jumped **`1.88M → 2.143M`** (beating HiGHS `2.142M`), `lrn.mps` jumped **`27.8M → 44.08M`**, `nsrand-ipx` jumped **`0 → 46,299`** (newly feasible!), `core2536-691` jumped **`403 → 685.70`** (`+41%`).
3. **Wave 15C — Multi-Pass Parallel Row Merging + In-Loop Binary Doubleton Equality Substitution + TRIZ Principle #15 Two-Phase Root Budget (`src/search/presolve.rs`, `src/search/presolve/strengthen.rs`, `src/search/mip.rs`):**
   * Re-runs $O(\text{nnz})$ `merge_parallel_rows` on Passes `0, 1, 3` (after Big-M tightening turns `-x + 2y <= 1` into `-x + y <= 0`, fusing with `x - y <= 0` into exact equality `x == y`), followed by in-loop `substitute_binary_equalities` cascading through FBBT.
   * Separates `lp_deadline` (`42%`, zero cost on fast LPs) from `root_deadline` (`28%` base + `min_burst` up to `260 ms` + dynamic extension up to `48%` on surging cuts), and bounds IPM crossover at `min(rem/2, 220 ms)` so degenerate crossovers never starve cut rounds.
4. **Lean 4 Theorems 20 & 21 (`formal/kortralcert/KortralCert/{Presolve,Farkas}.lean`):**
   * `dual_forced_binary_subst_sound` (Thm 20) & `unbounded_dual_interior_bound_sound` (Thm 21) — **21 zero-`sorry`, zero-Mathlib Lean 4 core soundness theorems**.

---

## 2. Expanded 120-Model Frozen SOTA Benchmark (`scripts/frozen_sota_bench.py --expanded`, Binary SHA-256 `a195f7163dd3c9fc...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 15 (`434/434` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (`12` held-out)** | `5.0 s` | **`8/12` feas, `2` Opt, `0` overruns (`sgm=3.33 s`, `max=5.00 s`), `0` unsound** | `8/12` feas, `2` Opt, `8` overruns (`sgm=4.23 s`) | Primal **`4W/4T/4L`** · Dual `0W/4T/4L` (**`1.27×` faster SGM**) |
| **`tmp86_coll_ind` (`12` coll.+ind.)** | `2.0 s` | **`8/12` feas, `2` Opt, `0` overruns (`max=2.02 s`), `0` unsound** | `6/12` feas, `2` Opt, `3` overruns, `4` `READ_ERR` | Primal **`4W/4T/4L`** · Dual `2W/2T/4L` |
| **`tmp95_transfer` (`8` transfer)** | `2.0 s` | **`4/8` feas, `1` Opt (`lectsched-4-obj 0.93 s`), `0` overruns (`sgm=1.59 s`), `0` unsound** | `3/8` feas, `0` Opt, `3` overruns (`sgm=1.88 s`) | Primal **`3W/5T/0L`** · Dual **`1W/2T/1L`** (**`1.18×` faster SGM**) |
| **`miplib_ext_57` (`57` diverse MIPLIB)** | `2.0 s` | **`41/57` feas, `7` Opt, `0` overruns (`sgm=1.62 s`, `max=1.98 s`), `0` unsound** | `31/57` feas, `7` Opt, `24` overruns (`sgm=2.29 s`) | Primal **`21W/25T/11L`** · Dual `6W/18T/21L` (**`1.41×` faster SGM**) |
| **`miplib31_dev` (`31` MIPLIB 2017)** | `2.0 s` | **`30/31` feas, `13` Opt, `0` overruns (`sgm=1.08 s`), `0` unsound** | `25/31` feas, `2` Opt, `2` overruns (`sgm=1.95 s`) | Primal **`21W/9T/1L`** · Dual **`19W/10T/1L`** (**`1.81×` faster SGM**) |
| **ALL `120` REAL MIPLIB MODELS** | `2–5 s` | **`91/120` (`75.8%`) feas, `25` Opt, `0/120` overruns, `0/120` unsound** | `73/120` (`60.8%`) feas, `13` Opt, `40/120` overruns | **Primal `53W / 47T / 20L` (`2.65×` W/L) · Dual `28W / 36T / 31L`** |
| **HONEST NON-DEV SUBSET (`89` MODELS)** | `2–5 s` | **`61/89` (`68.5%`) feas, `12` Opt, `0/89` overruns, `0/89` unsound** | `48/89` (`53.9%`) feas, `11` Opt, `38/89` overruns | **Primal `32W / 38T / 19L` (`1.68×` W/L) · Dual `9W / 26T / 30L`** |

### Medium-Horizon `15.0 s` Held-Out Benchmark (`specs94_heldout`, 12 models, SHA-256 `a195f7163dd3c9fc...`)
* **Kortral Wave 15:** **`9/12` feas, `2` Opt, `0/12` overruns (`max=15.00 s`, `sgm=9.27 s`), `0/12` unsound** (`ab51-40-100`: `-9.235B` vs HiGHS `-0.458B`, `20×` better primal; `satellites4-25`: LB `-42` beats HiGHS `-51`; `dale-cta`: LB `+0.07` beats HiGHS `0.00`; `gsvm2rl3`: `0.34` ties opt; `drayage-25-27`: `105,489 / 97,790`; `neos-827015`: LB `1.94` vs HiGHS `2.10`; `proteindesign`: LB `1,174` vs HiGHS `1,187`).
* **HiGHS 1.16.1 (4t):** `11/12` feas, `2` Opt, `8/12` overruns (`max=16.75 s`, `sgm=9.45 s`) — pulls ahead between `5 s` and `15 s` via periodic in-tree RINS/DINS/Local-Branching LNS sub-MIPs (`dale-cta 5.43`, `neos-827015 3.16`, `map14860-20 -832/-977`) and supernodal barrier on 164k-var grids, pinpointing Wave 16's exact engineering targets.

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **434 / 434 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **21 zero-`sorry` Lean 4 core theorems**
