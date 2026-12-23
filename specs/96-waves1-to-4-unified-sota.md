# Spec 96 · Waves 1–4 Unified First-Principles & TRIZ Implementation — Verified Results (`tests/phase26_waves1_to_4_unified_sota.rs`)

Implemented, wired live, and independently measured all four waves of the First-Principles + TRIZ unification roadmap under `#![forbid(unsafe_code)]`, zero new root Cargo dependencies (`--locked`), strict DRY/SOLID module boundaries, and full regression verification (**407 / 407 tests passing**, **37 / 37 vendor checks passing**).

---

## 1. Wave-by-Wave Verified Measurements (Before vs. After)

### Wave 1 — MPS `INDICATORS` Interoperability & Hard Library Deadline Reserve (`src/mps.rs`, `src/search/lp.rs`)
* **Exact Finite-Activity Big-M Indicator Linearization (`IF row bin_col 0|1`):** Handles both `0` and `1` triggers, one-sided (`L`/`G`) and two-sided (`E`/ranged) rows, and explicitly rejects non-binary indicators, duplicate row indicators, or infinite inactive activities (never silently dropping constraints).
* **Hard Library Deadline Reserve (`make_deadline`):** Reserves `min(40 ms, 3%)` on budgets `>= 500 ms` across CLI, Rust library, and C-ABI.
* **Measured on all 4 real MIPLIB indicator files from `specs/86` (`hxTimeLimit=2.0`, previously 4/4 rejected at parse time by both EdgeSolver and HiGHS 1.16.1):**
  * `shipschedule3shipsi.mps` (2,698 indicators): Parsed & solved cleanly in **`1.92 s`** (`LB = -265,650.0`)
  * `ghoulomb4-9-10i.mps` (12,248 indicators): Parsed & found **zero-violation feasible solution (`obj = 65.0`, `LB = 9.0`, `viol = 0.00e+00`) in `1.89 s`**!
  * `oocsp-racks030e6cci.mps` (11,460 indicators): Parsed & ran cleanly in **`1.87 s`**
  * `amaze22012-03-15i.mps` (31,210 indicators): Parsed & ran cleanly in **`1.87 s`**
  * **Zero deadline overruns (`4 / 4 <= 1.92 s`)**.

### Wave 2 — Canonical Permutation-Invariant Hypergraph IR, rPDHG Interior-Point Diving & FLOP-Aware Refactorization (`src/search/mip/hypergraph.rs`, `heuristics.rs`, `mip.rs`, `sparse_simplex.rs`)
* **SOLID `HypergraphIr` (`src/search/mip/hypergraph.rs`, TRIZ #6 Universality):** Single $O(\text{nnz})$ pass extracting `SOS1 == 1`, `SOS1 <= 1`, VUB gates, and continuous conservation rows strictly from incidence/signs/bounds — verified **bit-for-bit invariant under arbitrary row permutations, column permutations, and positive row rescaling** (`tests/phase26_waves1_to_4_unified_sota.rs`).
* **First-Order Interior-Point Guided Diving + Continuous Recourse (`hpr_guided_dive_and_recourse`, TRIZ #13 + #25):** Blends 180-iter rPDHG interior point with root LP + Hypergraph SOS1 categorical commitments + gate propagation (`y=0 => x<=0`) + exact continuous LP recourse with exact integer snapping.
* **FLOP-Aware Adaptive Forrest–Tomlin Refactorization (`sparse_simplex.rs`, TRIZ #15):** Triggers clean Markowitz LU whenever `row_eta_nnz > (2 * base_lu_nnz).clamp(4*m, 16*m)` instead of static `16*m`.
* **Measured Before vs. After (2.0 s hard budget on 9 unseen `tmp/86/` & tail LP models):**

| Instance | Before Wave 2 (`status`, `obj / LB`, `nodes`, `wall`) | After Wave 2 (`status`, `obj / LB`, `nodes`, `wall`) | Delta |
|---|---|---|---|
| `qnet1.mps` | `Feasible`, `17,947.1 / 15,902.4`, `183n`, `1.87 s` | **`Optimal`, `16,029.69 / 16,029.69`**, `184n`, **`1.74 s`** | **Closed 11.4% gap → exact `0.00%` OPT** |
| `ger50_17_trans.mps` | `Feasible`, `9,645.43 / 6,850.54`, `2n`, `1.89 s` | `Feasible`, **`9,349.50`** `/ 6,850.54`, `2n`, `1.89 s` | **−295.93 primal improvement** |
| `arki001.mps` | `Unknown`, `None / 7,579,838.07`, `35n`, `1.93 s` | `Unknown`, `None / 7,579,839.21`, **`55n`**, `1.92 s` | **+57% node throughput** |
| `nh97_potential.mps` | `Feasible`, `1,430.0 / 1,418.0`, `207n`, `1.73 s` | `Feasible`, `1,430.0 / 1,418.0`, **`259n`**, `1.72 s` | **+25% node throughput** |
| `neos-3083819-nubu.mps` | `Feasible`, `6,309,107 / 6,305,945`, `136n`, `1.93 s` | `Feasible`, `6,310,255 / 6,305,858`, **`221n`**, `1.92 s` | **+62.5% node throughput** |
| `beavma.mps` | `Optimal`, `383,285.0`, `11n`, `0.46 s` | `Optimal`, `383,285.0`, `11n`, **`0.42 s`** | **Faster exact OPT** |
| `neos-1456979.mps` | `Optimal`, `176.0`, `0n`, `0.17 s` | `Optimal`, `176.0`, `0n`, **`0.15 s`** | **Faster exact OPT** |
| `queens-30.mps` | `Feasible`, `-36.0 / -74.0`, `1n`, `0.97 s` | `Feasible`, `-35.0 /` **`-73.0`**, `2n`, `1.95 s` | Tighter LB (`+1.0`), slight primal noise |
| `ci-s4.mps` | `Unknown`, `None / 61.81`, `195n`, `1.86 s` | `Unknown`, `None / 61.81`, `195n`, `1.86 s` | Unchanged (still requires deeper cut/repair work) |

### Wave 3 — Hard-Deadline VRP, Adaptive BPC Smoothing, Convex OA MINLP & CUDA Graph HPR-LP (`vrp.rs`, `vrp_cg.rs`, `minlp.rs`, `accelerators/cuda/hpr_lp.cu`)
* **Hard-Deadline `SolutionVrp::educate(..., hard_dl)` (`src/search/vrp.rs`):** Measured on all 7 Uchoa Set X instances (`X-n101-k25` .. `X-n129-k18`, `hxTimeLimit=1.0`, full CLI wall time): **all 7 finished in `1.030–1.054 s`** with `viol = 0.0` (hitting `X-n115-k10 = 12,750` within `0.02%` of BKS `12,747`, `X-n106-k14 = 26,393` within `0.12%` of BKS `26,362`, eliminating the `4.8 s` tail overruns noted in `specs/86`).
* **Adaptive Pessoa–Sadykov–Uchoa Dual-Price Smoothing (`src/search/vrp_cg.rs`):** Enabled on large instances (`n > 60 || use_bucket_graph`) while retaining fast compact closure (`A-n44-k7` exact `937 = 937` verified!).
* **Exact Convex/Concave Outer-Approximation Tangent Separator (`minlp.rs::separate_convex_oa_cuts`):** Wired live alongside Shor SDP & MILP cuts; verified proving global `Status::Optimal` on nonconvex `exp(x) >= 4 - 2y` + `x^2 + 5y` MINLP (`(ln 4)^2 ≈ 1.921812`).
* **CUDA Graph 200-Iter Epoch Capture (`accelerators/cuda/hpr_lp.cu`):** Captured 200 consecutive FP64 HPR-LP iterations + warp-reduced KKT check into one reusable `cudaGraphExec_t` (reduces 80,000 host kernel launches to 200 `cudaGraphLaunch` calls; ready for Modal H100 measurement once network connectivity resumes).

### Wave 4 — Lifted VIPR Ceiling, Zero-Copy C-ABI Dual Witness & Lean 4 `EdgeCert` Kernel (`src/search/mip.rs`, `bindings/c-abi/src/lib.rs`, `python/edgesolver/__init__.py`, `formal/edgecert/`, `.github/workflows/lean4.yml`)
* **VIPR Proof Export (`mip.rs::solve_mip_with_vipr`):** Raised row ceiling `2,000 → 12,000`, leaf cap `2,048 → 8,192`, and added 25% proof budget reserve. `flugpl.mps` exports a complete `220,418`-byte VIPR 1.0 proof in `0.08 s`; `beavma.mps` and `qnet1.mps` honestly decline incomplete proof export (highlighting in-search presolve+cut derivation logging as the next proof milestone).
* **Zero-Copy C-ABI Dual Witness (`edgesolver_solve_lp_duals_csr_f64` & `python/edgesolver::solve_lp_with_duals_csr`):** Independently verified live in Python via exact Farkas replay (`farkas_lb = -10.000000000 == primal = -10.000000000`, `y = [-2.0]`, `viol = 0.0`).
* **Pure Lean 4 Zero-`sorry` Formal Verification Kernel (`formal/edgecert/EdgeCert/Farkas.lean` + `.github/workflows/lean4.yml`):** Zero-dependency Lean 4 (`v4.14.0`) proofs of `zero_dual_bound_sound`, `farkas_single_row_sound`, `lot_sizing_two_period_sound`, and `bound_bus_exact_closure`, verified automatically by GitHub Actions CI.

---

## 2. Full Verification Gate
- `cargo fmt --check` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
- `cargo test --locked --release`: **407 / 407 PASS** (0 failed, 3 ignored; includes `tests/phase26_waves1_to_4_unified_sota.rs`)
- Release builds (`edgesolver`, `edgesolver-capi`) + live Python `solve_lp_with_duals_csr` Farkas verification: **PASS**
- `python3 scripts/vendor.py --check-quality`: **PASS**
