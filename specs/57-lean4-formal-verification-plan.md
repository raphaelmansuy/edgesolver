# Spec 57 · Lean 4 Formal Verification, Certified Proof Checking & Tactic Oracle Plan (`formal/`)

This engineering plan specifies how to integrate **Lean 4** cleanly alongside EdgeSolver's pure-safe-Rust core (`#![forbid(unsafe_code)]`, zero new root Cargo dependencies) to deliver:
1. A **machine-checked Lean 4 exact-rational ($\mathbb{Q}$) verifier** for EdgeSolver's Farkas LP, VIPR 1.0 MILP, and DRAT/LRAT CP-SAT certificates (`formal/edgecert/`).
2. A **machine-checked Lean 4 + Mathlib soundness theorem suite** proving EdgeSolver's highest-risk cuts, nonlinear envelopes, rounding rules, pricing relaxations, and `BoundBus` concurrency invariants (`formal/theorems/`).
3. An **open-source Lean 4 Lake tactic package** (`formal/lean-edgesolver/`) calling `libedgesolver_capi` via C FFI as a zero-trust certifying LP/MILP/SOS oracle inside Lean 4.
4. Reference **compiled Lean 4 Policy Guardrails** (`formal/policy-guardrails/`) for the 3-layer Neuro-Symbolic AI Agent stack.

Companion editorial article: [`docs/articles/lean4-formally-verified-optimization-edgesolver.md`](../docs/articles/lean4-formally-verified-optimization-edgesolver.md).

---

## 1. Architectural Invariants & Isolation Boundaries

1. **Zero Root-Crate Pollution:** Root `Cargo.toml` keeps zero new external dependencies and `#![forbid(unsafe_code)]`. All Lean 4 code lives strictly under `formal/` (mirroring `bindings/` and `accelerators/`).
2. **Zero Trust in Search:** Rust CPU + CUDA/WGPU/Metal solvers remain untrusted witness generators; Lean 4's kernel (and verified checkers compiled from Lean 4) forms the entire Trusted Computing Base (~400–600 lines).
3. **Exact Rational ($\mathbb{Q}$) Verification Bridge:** Floating-point witnesses (`f64` duals `y` or cut multipliers) emitted by Rust are rationalized via bounded continued-fraction approximation (`|p/q - y_i| <= 1e-12`, `q <= 10^9`) and repaired via exact rational slack adjustment before passing to Lean 4, ensuring zero floating-point rounding ambiguity inside the trusted kernel.

---

## 2. Target Repository Layout (`formal/`)

```text
formal/
├── edgecert/                      # Phase L1: Formally verified VIPR / Farkas / DRAT checker
│   ├── lakefile.toml
│   ├── lean-toolchain
│   ├── EdgeCert/
│   │   ├── RationalLp.lean        # Exact Q LP/MILP definitions & feasibility semantics
│   │   ├── Farkas.lean            # `checkFarkas` + `checkFarkas_sound` theorem
│   │   ├── Vipr.lean              # Recursive B&B + CG/Split + Assumption tree verifier + soundness proof
│   │   ├── Drat.lean              # RUP/DRAT clause check kernel for `cdcl.rs` proofs
│   │   └── Main.lean              # Standalone CLI `edgecert-lean --vipr model.vipr`
├── theorems/                      # Phase L2: Machine-checked proofs of EdgeSolver dual math
│   ├── lakefile.toml
│   ├── EdgeTheorems/
│   │   ├── FlowCover.lean         # Generalized Flow-Cover (shared y_j, shifted l_j, Mode A & B)
│   │   ├── LotSizingLS.lean       # Barany–Van Roy–Wolsey (l, S) capacitated & uncapacitated chains
│   │   ├── MinlpEnvelopes.lean    # Meyer–Floudas trilinear, odd-cube x³, EvenPow x⁴/x⁶, trig hulls
│   │   ├── MarginalRC.lean        # Ryoo–Sahinidis reduced-cost range reduction + zero_dual_bound
│   │   ├── BucketGraphVrp.lean    # Bidirectional Q/2 half-way join + conservative collapse soundness
│   │   └── BoundBusSafety.lean    # Concurrent BoundBus monotonicity, closure tol & static_vars safety
├── lean-edgesolver/               # Phase L3: Lake tactic package calling `libedgesolver_capi`
│   ├── lakefile.toml
│   ├── c/edgesolver_lean_shim.c   # Thin Lean4 `lean_object*` <-> `libedgesolver_capi` FFI shim
│   └── EdgeSolver/
│       ├── Ffi.lean               # `@[extern "..."]` bindings to `edgesolver_solve_csr_f64` & witness API
│       ├── Rationalize.lean       # Exact continued-fraction f64 -> Q dual witness lifter
│       └── Tactic.lean            # `edgesolver_linarith`, `edgesolver_mip`, `edgesolver_sos` tactics
└── policy-guardrails/             # Phase L4: Reference Lean 4 AI-Agent execution guardrails
    ├── FleetSlaPolicy.lean        # Driver hours, vehicle capacity, mandatory time-window invariant
    ├── ShiftLegalityPolicy.lean   # DFA no-consecutive-nights & weekly hours invariant
    └── PortfolioCompliance.lean   # Wash-sale, concentration cap, tax-gain ceiling invariant
```

---

## 3. Minimal Rust C-ABI Extensions (`bindings/c-abi/src/lib.rs`)

Only **two** thin, strictly scoped C-ABI additions are needed in `bindings/c-abi/src/lib.rs` (zero changes to root `Cargo.toml`):

1. **`edgesolver_solve_csr_with_duals_f64(...)`** — identical to `edgesolver_solve_csr_f64`, plus optional output buffer `y_out: *mut f64` (`len = m`) returning the certified dual vector `y` directly to `lean-edgesolver` for instant Farkas witness replay.
2. **`edgesolver_export_vipr_csr_json(...)`** — runs `mip::solve_mip_with_vipr` over raw CSR buffers and returns the VIPR 1.0 certificate text for direct streaming into `formal/edgecert/`.

---

## 4. Phased Implementation Plan & Measurable Exit Gates

### Phase L1 — Verified Exact-Rational VIPR & Farkas Checker (`formal/edgecert/`)
- **Deliverables:**
  - Implement `RationalLp.lean`, `Farkas.lean`, and `Vipr.lean` in Lean 4 + Mathlib with **zero `sorry`** and **zero custom `axiom`s** (`#print axioms EdgeCert.checkVipr_sound` prints only `[propext, Classical.choice, Quot.sound]` or pure constructive axioms).
  - Compile standalone `edgecert-lean` binary via `lake build`.
  - Add Rust-side rational witness polishing helper in `src/cert.rs` (converting `f64` Farkas/VIPR multipliers to exact `i128`/`i64` fractions when `--proof` is requested).
- **Exit Gate (Measured):**
  - `edgecert-lean` verifies 100% of EdgeSolver's `--proof` VIPR outputs on `tests/phase18_five_walls.rs`, `flugpl.mps`, and 20 synthetic + real compact MIPLIB instances (`0` false accepts on mutated/corrupted VIPR certificates!).

### Phase L2 — Machine-Checked Core Soundness Theorem Suite (`formal/theorems/`)
- **Deliverables:**
  - Complete zero-`sorry` Lean 4 proofs for all 6 theorem modules (`FlowCover`, `LotSizingLS`, `MinlpEnvelopes`, `MarginalRC`, `BucketGraphVrp`, `BoundBusSafety`).
  - Document exact Rust file/line correspondence in each `.lean` header so any future Rust edit to `cuts.rs`, `minlp.rs`, `lp.rs`, `vrp_cg.rs`, or `bound_bus.rs` knows its exact formal theorem contract.
- **Exit Gate (Measured):**
  - `lake build` compiles all 6 modules with **0 warnings, 0 `sorry`, 0 custom axioms**.
  - Cross-check every Rust cut/envelope precondition against its Lean 4 theorem hypotheses; fix any Rust guard found weaker than the proven Lean 4 hypothesis.

### Phase L3 — `lean-edgesolver` Certifying Oracle Tactic (`formal/lean-edgesolver/`)
- **Deliverables:**
  - Build C shim `c/edgesolver_lean_shim.c` linking `libedgesolver_capi` cleanly on Linux and macOS.
  - Implement `edgesolver_linarith` (Farkas LP witness replay) and `edgesolver_sos` (Shor/Cholesky $L D L^T$ PSD witness replay) tactics with **full Lean 4 kernel verification**.
  - Benchmark on 50-, 200-, and 1,000-constraint linear & quadratic inequality proof obligations vs. native `linarith` / `nlinarith`.
- **Exit Gate (Measured):**
  - All tactic proof terms pass `#print axioms` with zero unverified axioms.
  - Verified **≥ 20× speedup** over native `linarith` on ≥ 100-variable dense/sparse linear inequality goals.

### Phase L4 — 3-Layer Verified AI-Agent Guardrails & CI Integration (`formal/policy-guardrails/`, `.github/workflows/lean4.yml`)
- **Deliverables:**
  - Reference compiled Lean 4 policy checkers (`FleetSlaPolicy`, `ShiftLegalityPolicy`, `PortfolioCompliance`) consuming EdgeSolver JSON outputs via stdin and returning `{verified: true | false, violated_theorem: ...}`.
  - Add an independent GitHub Actions workflow `.github/workflows/lean4.yml` (triggered on changes to `formal/**`, `src/cert.rs`, or `bindings/c-abi/**`) running `lake build` + `edgecert-lean` verification + `sorry`-freedom check.
- **Exit Gate (Measured):**
  - End-to-end demo script: AI Agent → EdgeSolver (`solve_csr` / `--iis`) → Compiled Lean 4 Policy Guardrail rejects deliberately corrupted plans with exact theorem names and approves valid optimal plans in `< 5 ms`.

---

## 5. Risks & Mitigations

| Risk | Mitigation |
|---|---|
| **Float-to-Rational (`f64 → ℚ`) rounding gaps break exact Farkas equality** | Use bounded continued-fraction rationalization + exact rational residual absorption on slack/bound variables (standard Gleixner–Steffy exact MILP certification technique) and fall back cleanly to safe outward-rounded interval inequalities. |
| **Slow Mathlib builds in CI** | Use `lake exe cache get` (Mathlib precompiled `.olean` cache) in `.github/workflows/lean4.yml` so CI runs in `< 90 s` instead of rebuilding Mathlib from source. |
| **Lean 4 version churn** | Pin an explicit `lean-toolchain` release matching current Mathlib and keep `formal/` strictly decoupled from root `Cargo.toml` CI (`ci.yml`). |
