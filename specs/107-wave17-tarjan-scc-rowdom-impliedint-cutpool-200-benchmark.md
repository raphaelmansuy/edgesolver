# Spec 107 · Wave 17 — Exact 2-SAT Tarjan SCC Binary Implication Collapsing, Shifted Row-Domination Pruning, Implied-Integer Detection, SCIP 10.1 Cut Scoring, Global Dynamic Cut Pool, Lean 4 Theorems 23–25 & 200-Model Frozen Real MIPLIB 2017 Benchmark (`tests/phase37_wave17_tarjan_rowdom_impliedint_cutpool.rs`)

Implemented, formally verified (**441 / 441 tests PASS**, zero Clippy warnings on root + C-ABI, **25 zero-`sorry` Lean 4 core theorems**), and frozen-benchmarked **Wave 17** across an expanded **200-model real MIPLIB 2017 benchmark suite** (**169 strictly non-dev models** + 31 dev models) against 4-thread HiGHS 1.16.1 under `#![forbid(unsafe_code)]` and zero new external Cargo dependencies.

---

## 1. Commercial-SOTA First-Principles & TRIZ Innovations Implemented in Wave 17

1. **Wave 17A — Exact 2-SAT Binary Implication Graph Tarjan SCC Collapsing (`src/search/presolve/strengthen.rs::collapse_binary_implication_sccs`, Savelsbergh 1994 / Achterberg et al. 2020 §4.3 — Gurobi / SCIP 10.1 / HiGHS):**
   * Evaluates the exact 4-corner truth table `(0,0),(0,1),(1,0),(1,1)` over all alive 2-binary rows, constructs the exact directed 2-SAT implication graph, and runs iterative $O(|V| + |E|)$ Tarjan SCC: proves infeasibility (`scc[2j] == scc[2j+1]`), fixes forced single-corner binaries, and collapses arbitrary-length binary equivalence cycles (`x_1 <= x_2 <= ... <= x_L <= x_1`) via `PostRule::Subst`.
   * Added conservative catastrophic-cancellation residue absorption across all 3 binary substitution passes + `|a| > 1e-6` singleton division guard in `src/search/presolve.rs`.
2. **Wave 17B — Exact Shifted Same-Support Row-Domination Pruning + Large-Scale Column-Twin Symmetry Unlock (`src/search/presolve/strengthen.rs::prune_dominated_rows`, `src/search/presolve.rs`):**
   * Hashes sparse one-sided alive rows (`2 <= len <= 12`) with finite `lx[j]` by exact sorted column-index tuple, shifts $z_j = x_j - lx_j \ge 0$, and deletes strictly dominated same-sense rows in $O(\text{nnz})$. Unlocks Column-Twin Symmetry breaking up to `20k` vars/rows.
3. **Wave 17C — Exact Implied-Integer Detection + SCIP 10.1 Objective-Parallelism Cut Scoring (`src/search/presolve/strengthen.rs::detect_implied_integers`, `src/search/cuts.rs::filter_cuts_with_obj`, Savelsbergh 1994 / SCIP 10.1):**
   * Certifies continuous variables forced integral by unit-coefficient integral equalities (`PresolvedMip::implied_int`), feeds them into `separate_two_row_split_cuts_with_implied` for full integer MIR rounding without branching, and scores root/tree cuts by `eff * (1 + 0.08 * obj_par + 0.04 * int_sup)`.
4. **Wave 17D — Zero-Overhead Global Dynamic Cut Pool + Gated Deep-Plunging Parallel B&C (`src/search/mip.rs`):**
   * Shares globally valid cuts (`<= 64`, derived strictly from `(global_root_lx, global_root_ux)`) across parallel B&C worker epochs via `O(|pool| * cut_nnz)` replay, and activates up to 2 depth-first plunging worker slots strictly when `best_viol > 1e-7 && nodes >= 256` (preserving pure Best-Bound efficiency on compact trees while draining `plunge_stack` back into `heap` on exit for 100% sound `final_lb`).
5. **Lean 4 Theorems 23, 24 & 25 (`formal/kortralcert/KortralCert/Presolve.lean`):**
   * `implication_cycle_equiv_sound` (Thm 23), `dominated_row_prune_sound` (Thm 24), and `implied_integer_equality_sound` (Thm 25) — **25 zero-`sorry`, zero-Mathlib Lean 4 core soundness theorems**.

---

## 2. Expanded 200-Model Frozen SOTA Benchmark (`scripts/frozen_sota_bench.py --expanded --ultra`, Binary SHA-256 `17b7de1df42657a2...`, Apple M4 Max)

| Panel | Budget | Kortral Wave 17 (`441/441` tests) | HiGHS 1.16.1 (4t) | Head-to-Head (`Kortral vs. HiGHS-4t`) |
|---|---:|---|---|---|
| **`specs94_heldout` (`12` held-out)** | `5.0 s` | **`9/12` feas, `2` Opt, `0` overruns (`sgm=3.37 s`, `max=4.93 s`), `0` unsound** | `9/12` feas, `2` Opt, `5` overruns (`sgm=3.93 s`) | Primal `3W/5T/4L` · Dual `1W/3T/5L` (**`1.17×` faster SGM**) |
| **`tmp86_coll_ind` (`12` coll.+ind.)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` overruns (`max=1.99 s`), `0` unsound** | `6/12` feas, `2` Opt, `2` overruns, `4` `READ_ERR` | Primal `3W/5T/4L` · Dual `2W/3T/3L` |
| **`tmp95_transfer` (`8` transfer)** | `2.0 s` | **`4/8` feas, `1` Opt (`lectsched-4-obj`), `0` overruns (`sgm=1.75 s`), `0` unsound** | `2/8` feas, `0` Opt, `4` overruns (`sgm=2.01 s`) | Primal **`3W/5T/0L`** · Dual **`1W/2T/1L`** (**`1.15×` faster SGM**) |
| **`miplib_ext_57` (`57` diverse MIPLIB)** | `2.0 s` | **`42/57` feas, `8` Opt (`rentacar`, `blend2`, `cap6000`, ...), `0` overruns (`sgm=1.65 s`), `0` unsound** | `30/57` feas, `6` Opt, `28` overruns (`sgm=2.23 s`) | Primal **`24W/22T/11L`** · Dual `8W/16T/20L` (**`1.35×` faster SGM**) |
| **`miplib_mega_40` (`40` fresh MIPLIB)** | `2.0 s` | **`35/40` feas, `10` Opt, `0` overruns (`sgm=1.22 s`, `max=1.97 s`), `0` unsound** | `21/40` feas, `2` Opt, `11` overruns (`sgm=2.02 s`) | Primal **`30W/5T/5L`** · Dual **`13W/9T/9L`** (**`1.66×` faster SGM, `5×` Opt!**) |
| **`miplib_ultra_40` (`40` unseen MIPLIB classics)** | `2.0 s` | **`20/40` feas, `5` Opt (`decomp2 0.15 s`, `nw04 0.45 s`, `hypothyroid-k1 0.10 s`, `k1mushroom 0.24 s`, `splice1k1 0.75 s`), `0` overruns (`sgm=1.57 s`, `max=1.96 s`), `0` unsound** | `14/40` feas, `0` Opt, `28` overruns (`sgm=2.91 s`) | Primal **`15W/17T/8L`** · Dual `5W/3T/11L` (**`1.85×` faster SGM, `5` vs `0` Opt!**) |
| **`miplib31_dev` (`31` MIPLIB 2017)** | `2.0 s` | **`30/31` feas, `13` Opt, `0` overruns (`sgm=1.11 s`), `0` unsound** | `23/31` feas, `2` Opt, `2` overruns (`sgm=2.05 s`) | Primal **`23W/8T/0L`** · Dual **`15W/10T/4L`** (**`1.85×` faster SGM!**) |
| **ALL `200` REAL MIPLIB MODELS** | `2–5 s` | **`147/200` (`73.5%`) feas, `41` Opt, `0/200` overruns, `0/200` unsound** | `105/200` (`52.5%`) feas, `14` Opt, `80/200` overruns | **Primal `101W / 67T / 32L` (`3.16×` W/L!) · Dual `45W / 46T / 53L`** |
| **HONEST NON-DEV SUBSET (`169` MODELS)** | `2–5 s` | **`117/169` (`69.2%`) feas, `28` Opt, `0/169` overruns, `0/169` unsound** | `82/169` (`48.5%`) feas, `12` Opt, `78/169` overruns | **Primal `78W / 59T / 32L` (`2.44×` W/L!) · Dual `30W / 36T / 49L`** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **441 / 441 PASS** (0 failed, 3 ignored)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **25 zero-`sorry` Lean 4 core theorems**
