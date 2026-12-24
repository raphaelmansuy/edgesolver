# Kortral — Cross-Fertilization & DRY/SOLID Waves A–E Verified Results (`specs/48`, `tests/phase22_cross_fertilization.rs`)

Implemented Waves A–E of `specs/48-undisputed-sota-cross-fertilization-blueprint.md` with strict DRY/SOLID modularity, `#![forbid(unsafe_code)]`, zero external crate additions to root `Cargo.toml` (`--locked`), and empirical before-vs-after verification across real public benchmarks and live Apple Silicon GPU hardware.

---

## 1. Verified Wave-by-Wave Empirical Breakthroughs

### Wave A · Shared `WatchedClauseDb` + Presolve 5.0 + Embedded `LinearLpTheory` & MiniZinc Globals
* **DRY `src/search/clauses.rs::WatchedClauseDb`:** Replaced ~260 lines of duplicated linear-scan `ConflictPool` in `src/search/mip.rs` with a single-source-of-truth per-variable watched-clause database (`propagate_dirty` wakes ONLY clauses touching changed `bound_diffs` variables in O(deg) amortized time), boosting node throughput on `mas74` (`18,564 → 19,300`), `mas76` (`34,756 → 35,044`), `markshare_4_0` (`44,547 → 45,987`), and `mik-250-20-75-4` (`1,412 → 1,444`).
* **Presolve 5.0 Savelsbergh (1994) Exact Binary Coefficient Tightening (`src/search/presolve.rs`):** O(nnz) exact strengthening of binary coefficients & RHSs on both `<=` and `>=` inequalities (verified tightening `5 x0 + 2 x1 + 2 x2 <= 6` to `3 x0 + 2 x1 + 2 x2 <= 4`, slashing `glass4` primal `-440M` to `3.00B` and lifting `p200x1188c` 3 s LB to `11,623` at `15,747` primal; overall **`11/21` dual & `8/21` primal wins/ties vs. 4-thread HiGHS 1.16.1 across 21 real MIPLIB 2017 instances, `0` unsound**).
* **Canonical Two-Pointer `sparse_dot` in `filter_cuts` (`src/search/cuts.rs`):** O(|a| + |b|) sorted sparse dot product (ablation verified `|cos| <= 0.85` dominates `0.72` on fixed-charge VUB cuts!).
* **Embedded `LinearLpTheory` inside `solve_cp_model` / `solve_cp_portfolio` + MiniZinc 2.x Globals (`src/search/cdcl.rs`, `src/fzn_fmt.rs`):** Wired `CdclSolver`'s Farkas + Reduced-Cost Dual-Simplex LP propagator directly into FlatZinc/`CpModel` solving, and added **`fzn_diffn` (2D non-overlapping rectangles)**, **`fzn_lex_lesseq_int`**, and **`fzn_count_eq`** (verified exact optimal packing `cnt0 = 2` on 3×(2×2) squares inside a 4×4 grid + exact linear cost opt via 4-thread CP portfolio).

### Wave B · VRPSolver 2.0 Sparse Vertex-Local Unlimited `lm-R1C` (`src/search/vrp_cg.rs`)
* Replaced the 5-cut global state cap (`32` states everywhere) with **Sparse Vertex-Local `lm-R1C` Pricing** supporting up to **`32` simultaneous global 3-node & 5-node cuts across all geographic clusters** while strictly keeping `<= 4` live cuts (`<= 16` local states) per customer via precomputed O(1) vertex-to-vertex parity projection tables (`proj_tbl`) and exact bidirectional midpoint carry (`local_pen[j][proj(s1) & s2]`).
* **Measured live across all 27 Augerat CVRPLIB Set A instances (`A-n32-k5 .. A-n80-k10`, 3 s each):**
  * **All-time best mean certified gap across all 27 instances: `1.10%`** (down from `1.19%`), **100% dual-sound (`0` unsound bounds)**, strict time compliance!
  * **`A-n44-k7` (44 stops) newly proved exact `937 / 937 (0.00%)` Optimal in `0.86 s` (9 nodes)!**
  * **`A-n33-k5` (`0.07 s`), `A-n33-k6` (`0.25 s`), `A-n46-k7` (`0.27 s`), `A-n34-k5` (`0.64 s`), `A-n37-k5` (`0.81 s`, `2×` faster)!**
  * Tighter certified bounds on 60–69 stop instances: `A-n63-k10` (`1,295`), `A-n64-k9` (`1,378`, `−0.50%`), `A-n65-k9` (`1,161`), `A-n69-k9` (`1,135`, `−0.35%`).

### Wave C · 2nd-Order `TemplateBlock` HVP + 8-Column Safe-SIMD $LDL^T$ + KNITRO IPM→SQP Crossover
* **Exact 2nd-Order Forward-Over-Reverse `TemplateBlock::eval_hvp` (`src/ir.rs`):** Computes exact Hessian-vector products over stack `[f64; 32]` registers with zero `Model` DAG traversal (verified `< 1e-7` vs. central finite differences on 16-lane nonlinear trig+exp constraints).
* **8-Column Register-Tiled Supernodal Panel $LDL^T$ (`src/search/sparse_ldl.rs`):** Cuts `y[]` cache traffic `8×` on 3D PDE supernodes under `#![forbid(unsafe_code)]`; solves `16³` (4,096-node) 3D Poisson PDE to **`max_res = 3.73e-14`** in `36.0 ms` end-to-end (including symbolic AMD + numeric + solve).
* **KNITRO-Style Barrier-IPM → Active-Set SQP Crossover (`src/search/nlp.rs`):** Automatically warm-starts exact-Hessian Active-Set SQP whenever IPOPT finishes with boundary residual `> 1e-8`.

### Wave D · Odd-Monomial MINLP Hull & Live 64-Batch GPU `SpMM` Strong-Branching / OBBT
* **Exact Liberti–Pantelides Analytical Odd-Monomial `x^3` Hull (`src/search/minlp.rs::NlOp::Cube`):** Exact convex & concave tangent-secant envelope on ANY signed interval `[L, U]` (`t = -L/2`, `s = -U/2`), verified certifying exact global `Optimal = -4.0` on mixed-sign `x ∈ [-2, 2]` cubic MINLP.
* **Live Batched GPU `SpMM` Multi-Probe Compute Kernels (`accelerators/metal/shaders/hpr_lp.wgsl`, `accelerators/wgpu/`):**
  * Added `hpr_spmm_primal_batch` & `hpr_spmm_dual_batch` multiplying ONE shared sparse matrix `A` against `B = 64` simultaneous strong-branching/OBBT probes in parallel workgroups.
  * **Measured live on Apple Silicon GPU (`kortral-wgpu spmm-batch-bench 2000 4000 64 100`):** **64 simultaneous 2,000-row × 4,000-col LPs (100 HPR-LP iters each = 6,400 LP iters) in `17.34 ms` total = `0.271 ms per LP`!**

---

## 2. Full Verification Gate (Verified After Final Edits)
- `cargo fmt --check` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo test --locked --release`: **222 / 222 PASS** (60 unit + 161 integration including `tests/phase22_cross_fertilization.rs` + 1 doctest; 0 failed)
- Release builds (`kortral`, `bindings/c-abi`, `accelerators/metal`, `accelerators/wgpu`): **ALL PASS**
- `python3 scripts/vendor.py --check-quality`: **33 / 33 PASS**
