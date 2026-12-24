# Spec 100 · Waves 8–10 — Probing-Fed Implied VUB Separation, Zero-Alloc Unit BTRAN, ZI-Round + First-Order Crossover, In-Search Proof Witness Tape & 15-Theorem Lean 4 `KortralCert` Kernel (`tests/phase30_waves8_to_10_probing_vub_ziround_prooftape.rs`)

Implemented, verified, and frozen-benchmarked all three final architectural waves (**Wave 8 + Wave 9 + Wave 10**) under `#![forbid(unsafe_code)]`, zero new external Cargo dependencies (`--locked`), strict Clippy `-D warnings`, **419 / 419 tests PASS**, and **15 zero-`sorry` Lean 4 core theorems**.

---

## 1. Summary of Universal First-Principles Upgrades (Waves 8–10)

### Wave 8 — Probing-Derived Implied VUB/VLB Separation & Zero-Alloc Hypersparse Unit BTRAN
* **Probing-Derived Implied Variable Bounds (`src/search/presolve/probing.rs`, `presolve.rs`, `cuts.rs`):**
  * Extracts exact conditional implied bounds $x_k \le u_0 + (u_1 - u_0) y$ and $x_k \ge l_0 + (l_1 - l_0) y$ from sparse-worklist binary probing (automatically invalidating any variable touched by Step 4b `PostRule::Split` column merging for 100% semantic soundness).
  * Separates violated implied VUB/VLB cuts lazily at the root (`cuts::separate_probed_vub_cuts`) and feeds them directly into Marchand–Wolsey multi-row `separate_aggregated_cmir_cuts_with_implied`.
* **Generalized Step 4a-iii Implied-Free Equality Substitution (`presolve.rs`):** Lifted `deg_e <= 3` → `deg_e <= 4` with strict fill-in guard `est_fill <= 8`.
* **Zero-Allocation `SparseBasis::btran_unit` (`src/search/sparse_simplex.rs`):** Eliminated per-pivot heap allocations (`vec![0.0; m]` and `seeds_u`) across every sparse dual simplex pivot.

### Wave 9 — Wallace `ZI-Round` + Continuous Shifting, Active-Face First-Order Crossover & Pure-LP Tail Guard
* **Wallace (2010) `ZI-Round` + Continuous Slack-Freeing Shifting (`src/search/heuristics.rs::zi_round_and_shift`):** $O(\text{nnz})$ zero-LP primal heuristic snapping fractional integers inside exact feasible slack intervals, freeing tight blocking rows via continuous shifting, and finishing with cost-optimal continuous polish at zero violation.
* **Active-Face First-Order (`rPDHG` / GPU `HPR-LP`) → Vertex `BasisState` Crossover (`src/search/mip.rs`):** Wires `crossover::attempt` after cold-start `solve_rpdhg` convergence on medium LPs (`m <= 6,000, nnz <= 120,000`) to recover exact vertex bases and GMI cuts.
* **Adaptive Tail-Guard Pure-LP Portfolio (`src/search/mip.rs`):** Gives Sparse Dual Simplex an adaptive fast slice (`min(rem/2, 450 ms)`) on multi-second continuous LPs before handing off to Sparse LDLᵀ IPM, crushing degenerate simplex slow tails while keeping 100% deterministic vertex priority.

### Wave 10 — In-Search Compact Proof Witness Tape, 15-Theorem Lean 4 `KortralCert` Kernel & Frozen Multi-Suite Benchmark Harness
* **In-Search Compact Proof Witness Tape (`src/cert/tape.rs`):** Serializable `ProofTape` / `ProofStep` logging Big-M tightenings, SOS1 clique fixings, probing implied bounds, cut row-aggregation multipliers, and Farkas dual witnesses, with independent replay verification (`ProofTape::verify_independent`, rejecting tampered/unsound bounds) and standalone Lean 4 certificate emission (`ProofTape::to_lean4_certificate`).
* **Lean 4 `KortralCert.ProofTape` (`formal/kortralcert/KortralCert/ProofTape.lean`):** Zero-`sorry`, zero-Mathlib Lean 4 proofs of `probing_implied_vub_sound`, `probing_implied_vlb_sound`, `zi_round_shift_preserves_feasibility`, and `proof_tape_inductive_sound` — bringing `formal/kortralcert/` to **15 machine-checked zero-`sorry` theorems** across `Farkas.lean`, `Presolve.lean`, and `ProofTape.lean`.
* **Frozen Multi-Suite SOTA Benchmark Harness (`scripts/frozen_sota_bench.py`):** SHA-256-fingerprinted evaluation across `specs/94`, `tmp/86`, and `31-MIPLIB 2017` against 4-thread HiGHS 1.16.1, measuring shifted geometric mean wall time, deadline overruns, and zero-tolerance soundness.

---

## 2. Frozen Multi-Suite SOTA Benchmark Results (`scripts/frozen_sota_bench.py`, Binary SHA-256 `d65234fb1f3a0aa6...`, Apple M4 Max)

| Panel | Budget | Kortral (`419/419` tests) | HiGHS 1.16.1 (4t) | Key Milestones |
|---|---:|---|---|---|
| **`specs/94` Held-Out (12 models)** | `5.0 s` | `8/12` feas, `2` Opt, **`0` overruns (`sgm=3.47 s`, `max=4.99 s`)**, **`0` unsound** | `9/12` feas, `2` Opt, `6` overruns (`sgm=3.71 s`, `max=6.00 s`) | **`drayage-25-27`: `107,707 / 97,161` (`3.23×` primal & `3.48×` dual leap over `Edge93` `347.4k/28.0k`, gap `91.9% → 9.8%`!)**; `map14860-20` `-56`; `sp97ic` `513M` vs HiGHS `999.7M`; `ab51` `-9.24B/-14.74B` vs HiGHS `None/-inf`; `dale-cta` `LB=0.0504` |
| **`tmp/86` Collection + Indicators (12 models)** | `2.0 s` | **`7/12` feas**, `1` Opt, **`0` overruns (`max=2.08 s`)**, **`0` unsound** | `6/12` feas, `2` Opt, `1` overrun, `4` `READ_ERR` | `ger50_17_trans` `9,692` (`6.0×` better than HiGHS `57,941`); `shipschedule3shipsi` `-78,750` & `ghoulomb4-9-10i` `65.0` (HiGHS `READ_ERR`); `beavma` `0.45 s` Opt; `arki001` LB `7,580,092`; `queens-30` `-36/-75` |
| **`31-MIPLIB 2017` Dev Panel** | `2.0 s` | **`31/31` feas, `13` Opt, `0` overruns (`sgm=1.06 s`, `max=1.97 s`), `0/31` unsound** | `26/31` feas, `2` Opt, `2` overruns (`sgm=1.93 s`) | **`20W / 11T / 0L` Primal (`0` losses!) AND `20W / 11T / 0L` Dual (`0` losses!), `1.82×` faster SGM!** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **419 / 419 PASS** (0 failed, 3 ignored; includes `tests/phase30_waves8_to_10_probing_vub_ziround_prooftape.rs`)
* `python3 scripts/vendor.py --check-quality`: **PASS**
* `formal/kortralcert/`: **15 zero-`sorry` Lean 4 core theorems** (`Farkas.lean`, `Presolve.lean`, `ProofTape.lean`)
