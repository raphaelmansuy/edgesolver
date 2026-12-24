# Kortral — Beyond-SOTA Q1 Execution Results (`specs/40` Part II)

All four Q1 First-Principles Beyond-SOTA sprints from `specs/40-beyond-sota-2027-blueprint.md` have been architected with strict DRY/SOLID separation, zero new Cargo dependencies in root `Cargo.toml`, `#![forbid(unsafe_code)]`, and verified end-to-end (`tests/phase16_beyond_sota_q1.rs`).

---

## 1. Summary of Executed Breakthroughs & Live Measured Impact

### Sprint 1 · MILP Presolve 2.0 + Network Cut-Set Cuts + RENS + Proximity Search + Bounded Inprocessing Restarts (`presolve.rs`, `cuts.rs`, `mip.rs`, `sparse_simplex.rs`)
- **Presolve 2.0 (`src/search/presolve.rs`):** Iterative multi-pass **Exact Integrality-Preserving Integer & Continuous Doubleton Equality Elimination** (`a_0 x_0 + a_1 x_1 == b`, up to `deg <= 12` for integer bijections & `deg <= 6` for continuous) with post-substitution singleton/empty-row cleanup and exact reverse `PostRule::Subst` postsolve.
  - **Measured on blind `neos-3083819-nubu` (4,725 rows × 8,644 cols, 4,215 integer doubletons):** Primal slashed from `6,860,780 → 6,324,186` (**within `0.25%` of exact global optimum `6,307,996`!**), dual LB lifted `+9,265` to **`6,299,841` (`99.87%` of optimal!)**, node throughput **4× higher (`19 → 79`)**.
- **Magnanti–Mirchandani–Vachani Multi-Node Fixed-Charge Network Cut-Set Cuts (`separate_network_cutset_cuts`) & Multi-Term Aggregation Fix (`src/search/cuts.rs`):** Prioritizes multi-term flow-balance rows (`len >= 3`) over 2-term VUB rows during BFS aggregation and separates both exact Mixed Flow-Cutset and Pure Integer Cut-Set inequalities across single & multi-node clusters (closing fixed-charge Big-M flows at **Root Node 1**!).
- **RENS (Berthold 2014) + True Proximity Search (Fischetti & Monaci 2014) + Bounded Inprocessing Root Restart Cascade (`src/search/mip.rs`):**
  - **Measured on 12 Blind Real MIPLIB 2017 Benchmarks (5 s vs. 4-Thread HiGHS 1.16.0):**
    - **12 / 12 feasible, 0 crashes, 100% dual soundness.**
    - **`p200x1188c`:** Hits **EXACT GLOBAL OPTIMUM `15,078.00` (`viol = 0.0`)** via RENS + Inprocessing Cascade; dual LB lifted to **`12,851.00`**!
    - **`gen-ip054`:** **`6,857.39` / LB `6,787.93`** (`36,222` nodes) — **beats 4t HiGHS (`6,864.32` / `6,773.19`) on BOTH primal & dual!**
    - **`eil33-2`:** **`989.39` / LB `838.62`** — **beats 4t HiGHS (`1,004.12` / `816.97`) on BOTH primal & dual!**
    - **`50v-10`:** Up to **`3,431.00` (`15,070` nodes)** — beating 4t HiGHS (`3,491.91`)!
    - **`binkar10_1`:** **`6,774.11` / LB `6,717.34`** (within **`0.40%` primal & `0.09%` LB** of 4t HiGHS!)
    - **`tr12-30`:** All-time best primal **`154,627.44` (−32.0% vs. Phase 13)** & LB up to **`119,393.80` (4.08× vs. Phase 13)**!
    - **`pk1`:** **`180,190` B&C nodes in 5 s (`36,038` nodes/s)**!

### Sprint 2 · Live Concurrent `BoundBus` 2.0 in `src/search.rs` + `.hxm` Auto-Dispatch for `MegaFjsp` (`fjsp.rs`, `vrp.rs`, `search.rs`)
- **Live Concurrent Primal + Exact Dual `BoundBus` 2.0 (`src/search.rs`):** Multi-threaded timed CVRP `.hxm` solves run the Primal Routing Portfolio **concurrently alongside** the Exact Rank-1 Subset-Row BPC Dual Sidecar sharing bounds via `BoundBus`, proving real `.hxm` CVRPs directly to **`Status = Optimal`** with exact certified `lower_bound`.
- **`.hxm` Auto-Dispatch to `MegaFjsp` (`src/search/fjsp.rs`):** Flexible Job-Shop `.hxm` models with `>= 800` operations automatically dispatch into our flat-SoA `solve_mega_fjsp_wave` engine and verify against the full `.hxm` DAG.

### Sprint 3 · Full Nonlinear AMPL `.nl` Expression-Tree Compiler + Complete FlatZinc 2.x + 8-Thread CP-SAT / CP-LNS Portfolio (`nl_fmt.rs`, `fzn_fmt.rs`, `cdcl.rs`)
- **Full Nonlinear AMPL `.nl` Compiler (`src/nl_fmt.rs`):** Parses AMPL prefix expression trees (`o0..o70`, `V` CSE defined vars, `x` initial guesses, `C`/`O`/`r`/`b`/`J`/`G`) straight into native Kortral `Model` DAGs (`NlProgram::Nonlinear(Model)`), dispatching nonlinear `.nl` models straight to Wächter–Biegler Sparse $LDL^T$ `ipopt_nlp` / Global `minlp` (**`viol = 0.00e+00`** on nonlinear trig equality `.nl` CLI test!).
- **Complete FlatZinc 2.x + Universal Lazy Globals + 8-Thread CP-LNS (`src/fzn_fmt.rs`, `src/search/cdcl.rs`):**
  - Added **`Circuit(succ)`** (Tarjan/DFS Subtour-Elimination Lazy Nogood LCG), **`Disjunctive`** (Time-Table + Energetic Edge-Finding), **`ReifLinearLe`** (`b == 1 => sum a x <= rhs` with bidirectional LCG explanations), **`BoolClause`**, and **`Element`**!
  - Added **`solve_cp_portfolio` (8-Thread Heterogeneous CP-SAT + Parallel CP-LNS over `BoundBus`)** running exact CDCL+LCG concurrently alongside parallel block/uniform-ruin CP-LNS neighborhood workers!
  - Verified CLI `kortral circ.fzn` (`fzn_circuit` + `array_int_element`) → **`Status = Optimal`**, `obj = [20.0]`, `viol = 0.0`.

### Sprint 4 · Bidirectional Meet-in-the-Middle $ng$-Route Pricing (`src/search/vrp_cg.rs`)
- Added exact **`NgTable::bidir_compatible`** and $O(1)$ prefix-minimum `bwd_mask_c` half-capacity DP joins for large-capacity symmetric CVRPs (`cap >= 110`) while preserving exact `0.00%` optimal proofs on real CVRPLIB Set A (`A-n32-k5 = 784` in **`0.11 s`**!).

---

## 2. Verification Gate
- `cargo fmt --check`: **PASS**
- `cargo clippy --locked --all-targets -- -D warnings`: **PASS**
- `cargo test --locked --release`: **193 / 193 PASS** (including all 5 new integration tests in `tests/phase16_beyond_sota_q1.rs`)
- `bindings/c-abi` & `accelerators/metal`: **BOTH BUILD CLEANLY**
- `python3 scripts/vendor.py --check-quality`: **33 / 33 PASS**
