# Kortral — Deep First-Principles Plan to Close the Final 3 Pillars (Execution & Proof)

## Objective
Move Kortral from "extraordinary primitives + partial wins" to **end-to-end wired, deterministic, cross-platform, full-suite verified SOTA** across all three remaining structural walls:
1. **Pillar I · Real Public Suite-Driven Optimization & Verification** (running full on-disk real public suites — all 27 Augerat Set A CVRPLIB, all 7 Uchoa Set X CVRPLIB, all 12 blind MIPLIB 2017, classic + 1M-op JSPLIB, and real `.fzn`/`.nl` benchmarks — letting real solver failure logs drive every fix).
2. **Pillar II · Hot-Path Wiring, Zero Dead Primitives, Deterministic Parallelism & Cross-Platform GPU:**
   - **P2.1:** Deterministic Work-Epoch Parallel B&C (`src/search/mip.rs`) — eliminating wall-clock variance completely.
   - **P2.2:** Live `BoundBus` 3.0 Learned Unit & Binary Clause Sharing directly inside `CdclSolver::analyze` & `solve_cp_portfolio` (`src/search/cdcl.rs`).
   - **P2.3:** Live `TemplateBlock` Hot-Path Wiring inside `src/search/nlp.rs` (accelerating homogeneous `.hxm`/`.nl` constraint loops automatically via SIMD SoA reverse-AD).
   - **P2.4:** Unified Cached-Equilibration Simplex (`solve_sparse_dual_simplex_cached`) inside `src/search/minlp.rs` (eliminating per-node Ruiz matrix rebuilds in Spatial B&B).
   - **P2.5:** Real Cross-Platform `accelerators/wgpu/` Crate (`kortral-wgpu lp-bin`) executing `hpr_lp.wgsl` across Vulkan (Linux NVIDIA/AMD), Metal (macOS), and DX12 (Windows).
3. **Pillar III · Closing the Two Hardest Commercial Core Gaps:**
   - **P3.1 · MILP Core:** Dirty-Tracked PAMI Leaving-Row Candidate Pool (`sparse_simplex.rs`) + Transitive Implication-Graph Failed-Literal Probing & Clique Merging (`presolve.rs`) + Verified Automorphism Orbit Detection (`presolve.rs` + `mip.rs`).
   - **P3.2 · VRP Core:** Limited-Memory 3-Node & 5-Node Rank-1 Subset-Row Cuts (`lm-R1C`) + 3-Phase Edge Strong Branching (`vrp_cg.rs`) across all 27 Augerat CVRPLIB Set A instances + **Zero-Matrix 10k–30k-Stop Time-Window `Mega-HGS-SISR` (`solve_mega_vrptw_kd` in `vrp.rs`)**.

---

## Execution Order & Proof Standard
- Preserve `#![forbid(unsafe_code)]` and zero new dependencies in root `Cargo.toml` (`--locked`).
- Isolate `accelerators/wgpu` in its own sub-crate mirroring `accelerators/metal`.
- Every feature must be wired into live production execution, covered by end-to-end integration tests (`tests/phase20_three_pillars.rs`), and measured honestly before-vs-after on real public benchmarks (`specs/46-three-pillars-results.md`).
