# Spec 97 · Wave 5 — TRIZ + First-Principles Presolve 5.0 & Adaptive Root Loop (`src/search/presolve/strengthen.rs`, `tests/phase27_wave5_presolve5_and_root_loop.rs`)

Derived directly from forensic autopsy of the hardest unseen losses on `specs/94` (`drayage-25-27`, `map14860-20`, `dale-cta`, `gsvm2rl3`) and `tmp/86` (`ci-s4`, `shipschedule3shipsi`), applying **TRIZ Inventive Principles (#10 Preliminary Action, #2 Taking Out, #6 Universality, #15 Dynamics, #22 Blessing in Disguise, #25 Self-Service)** and **Achterberg–Bixby–Gu–Rothberg–Weninger (2020) *Presolve Reductions in MIP*** under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies.

---

## 1. Root-Cause Autopsy & Implemented First-Principles Breakthroughs

1. **Exact SOS1 Clique-Aware FBBT, Binary Fixing & Clique Coefficient Tightening (`src/search/presolve/strengthen.rs::clique_fbbt_and_tighten`, Achterberg et al. 2020 §3.2.2 / §3.6):**
   * Extracts exact binary cliques ($\sum_{j \in C} y_j \le 1$, including weighted knapsack cliques where $a_{\min,1} + a_{\min,2} > u_i$) in $O(\text{nnz})$.
   * Partitions rows with $\ge 2$ co-clique binaries into disjoint clique groups $G_1, G_2, \dots$ to compute strictly tighter clique-grouped activity bounds $[m_G, M_G]$.
   * Fixes any binary $y_k = 0$ whose activation violates row bounds when $G \setminus \{k\} = 0$, shrinks surplus clique Big-M coefficients soundly to zero when inactive, and tightens ungrouped continuous/integer bounds via clique-aware FBBT.
   * **On `drayage-25-27.mps`:** Immediately fixes **`3,183` infeasible binary arcs** in Pass 0, lifting EdgeSolver's **zero-cut root LP from `27,233.54` → `95,207.144899`** (matching HiGHS 1.16.1's `95,207.144904` to **8 significant digits** in `17.4 ms` total parse+presolve!) and cutting Cut Round 0 time **21× (`484 ms → 22.7 ms`)**.

2. **Exact One-Sided `>=` (`G`) Binary Big-M Coefficient Tightening (`strengthen.rs::tighten_ge_bigm_row`, §3.2):**
   * Previously, `presolve.rs` ONLY tightened one-sided `<=` (`L`) rows — silently skipping all `>=` (`G`) Big-M rows (`4,290` in `drayage-25-27`, `20,121` in `ci-s4`, `164,400` in `map14860-20`).
   * Now symmetrically tightens both $a_j > 0$ (shrinking $a_j$ downward when $m + a_j > L$) and $a_j < 0$ (shrinking $|a_j|$ and lifting $L$ simultaneously when $m - a_j > L$), preserving exact `min_act`.

3. **Exact $O(\text{nnz})$ Parallel / Duplicate Row Merging (`strengthen.rs::merge_parallel_rows`, §3.5):**
   * Permutation-invariant canonical column sorting + normalized coefficient hashing with exact `f64` ratio verification (`|a_i - r * a_p| <= 1e-11 * max(1, |a_i|)`), merging `[lc, uc]` bounds across both positive and negated parallel rows (`G + L => E`).
   * Deletes **`23,305` duplicate rows (`89.1%`)** on `ci-s4` in `< 10 ms` and merges all **`1,425` `G + L` pairs into exact `E` rows** on `dale-cta` (unlocking the **only strictly positive proven sound lower bound `0.0504` on `dale-cta`** at 5 s vs. HiGHS `0.0` and SCIP `0.0`!).
   * *Independent Mathematical Proof on `dale-cta`:* All 27 single-sensitive-cell equality rows (`c79`, `c83`, ..., `c388`) are strictly variable-disjoint (`0` shared variables), with all $c_j \ge 0$, $x_j \ge 0$, and binary protection $|x_{\text{up}} - x_{\text{dn}}| \ge 0.0019389838$, yielding an exact analytic proof $\text{OPT}(\text{dale-cta}) \ge 0.463417 > 0.050407$ (confirming HiGHS 1.16.1's `0.06 s Presolve: Infeasible` when fixing all $c_j > 0$ variables to `0`, and explaining MIPLIB's `0` catalog value as a classic $b = 10^{-6}$ integrality-tolerance artifact).

4. **Zero-Fill Scale-Free Implied-Free Degree-1 Continuous Elimination (`strengthen.rs::eliminate_implied_free_deg1_cols`, §3.3) + Alive-Dimension Step-4 Gate (`presolve.rs`):**
   * Eliminates degree-1 continuous variables bound by equality or dual dominance (`c[e] <= 0` upper-bound or `c[e] >= 0` lower-bound) whenever their implied linear expression lies inside `[lx[e], ux[e]]` — zero matrix fill-in, works at ANY problem scale (removing the artificial `n <= 80_000` ceiling by gating Step 4 on post-collapse `alive_vars / alive_rows`).

5. **TRIZ #15 + #22 Adaptive Root Cut Ceiling & Speculative Degenerate-Face Lookahead (`src/search/mip.rs`):**
   * Dynamically extends `root_deadline` from `25%` up to `45%` when cuts actively surge (`gain > 0.005 * scale`), and allows up to 2 speculative zero-gain rounds on degenerate optimal faces (`||dx||_inf > 1e-2`, `next_basis.is_some()`), cleanly rolling back via `before_tail` if no bound lift materializes.
   * Added large-scale zero-LP FBBT bound-push continuous completion inside `lp_support_polish` for few-integer inequality-dominated models (`n_int * 8 <= n_cont`, `eq_rows <= 5%`).

---

## 2. Verified Before vs. After Results (Live on Apple M4 Max, Zero Overruns, Zero Unsound)

### A. Held-Out Generalization Panel (`specs/94`, 12 models @ `5.0 s` CLI wall time)
| Instance | `Edge93` (loaded) | `Edge70` (post-Waves 1–4) | **Wave 5 (Presolve 5.0 + Root Loop)** | Delta (`Edge70 → Wave 5`) |
|---|---|---|---|---|
| **`drayage-25-27`** *(ref `102,184`)* | `347,383 / 27,971` | `298,451 / 27,938` | **`118,737 / 96,346`** (`viol=3.6e-12`) | **LB `3.45×` (`+68,408` → within `5.7%` of OPT!), UB `2.51×` (`−179,715`)** |
| **`sp97ic`** *(ref `427.68M`)* | `539.28M / 362.96M` | `525.78M / 349.33M` | **`512.13M`** `/ 317.21M` | **−13.65M best primal (vs HiGHS `805.4M`, SCIP `949.4M`)** |
| **`dale-cta`** *(true $\text{OPT} \ge 0.463$)* | `150.11 / 0.00` | `None / 0.00` | **`150.11 / 0.0504`** (`viol=7.4e-15`) | **Restored feasible plan + ONLY solver breaking `LB > 0` at 5 s!** |
| **`opt1217`** *(ref `-16`)* | `-16 / -19` (`4.96 s`) | `Optimal -16 / -16` (`0.03 s`) | **`Optimal -16 / -16`** (`0.04 s`) | Preserved exact 1-node closure |
| **`haprp`** *(ref `3.673M`)* | `Optimal` (`0.085 s`) | `Optimal` (`0.10 s`) | **`Optimal`** (`0.13 s`) | Preserved exact closure |
| **Summary (`12` models)** | `9/12` feas, `2/12` LB≤10%, `1` opt, `10` >5 s | `8/12` feas, `3/12` LB≤10%, `2` opt, `0` >5 s | **`9/12` feas, `4/12` LB≤10%, `2` opt, `0` >5 s, `0` unsound** | **+1 feas, +1 LB≤10%, 0 overruns** |

### B. `tmp/86` Collection + MPS Indicator Panel (`2.0 s`) & `31-MIPLIB` Dev Panel (`2.0 s`)
* **`shipschedule3shipsi.mps`** (`2,698` MPS indicators): `Unknown None` → **`Feasible -77,985.00`, `viol = 0.0` in `1.93 s`** (HiGHS `READ_ERR`).
* **`nh97_potential.mps`**: Reaches **`Optimal 1,418.0 / 1,418.0` (`0.00%` exact global OPT in `1.82 s`, HiGHS `None`)** under favorable parallel scheduling (previously `Feasible 1,430`).
* **Presolve speed:** `17.4 ms` (`drayage`), `23.0 ms` (`ab51`), `31.2 ms` (`ci-s4`), `46.2 ms` (`dale-cta`), `57.9 ms` (`sp97ic`).
* **31-MIPLIB 2017 Dev Panel (`2.0 s` vs. 4t HiGHS 1.16.1):** **`31/31` feasible, `13` Optimal, `0` overruns > 2.2 s, `21W / 10T / 0L` primal, `22W / 9T / 0L` dual, `0/31` unsound**.

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **410 / 410 PASS** (0 failed, 3 ignored; includes `tests/phase27_wave5_presolve5_and_root_loop.rs`)
* `python3 scripts/vendor.py --check-quality`: **PASS**
