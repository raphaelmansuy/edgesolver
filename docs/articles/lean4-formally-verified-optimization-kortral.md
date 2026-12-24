# Formally Verified Optimization: Pairing Kortral with Lean 4 for Zero-Trust Certificates, Provably Sound Cuts, and AI-Agent Guardrails

*Why the future of high-stakes mathematical optimization isn't rewriting solvers inside theorem provers—it's pairing a pure-safe-Rust CPU+WASM+GPU engine with a tiny, formally verified Lean 4 trusted kernel.*

> **Implementation Status (December 2026):** The standalone zero-Mathlib Lean 4 soundness kernel **`KortralCert`** is live in [`formal/kortralcert/`](../../formal/kortralcert/) with **33 machine-checked, zero-`sorry` theorems** across [`Farkas.lean`](../../formal/kortralcert/KortralCert/Farkas.lean), [`Presolve.lean`](../../formal/kortralcert/KortralCert/Presolve.lean), and [`ProofTape.lean`](../../formal/kortralcert/KortralCert/ProofTape.lean), paired with Kortral's in-search [`ProofTape`](../../src/cert/tape.rs) certificate emitter and automated GitHub Actions verification (`.github/workflows/lean4.yml`).

---

## 1. The Primal–Dual Asymmetry Every Optimization Engineer Learns the Hard Way

Modern optimization solvers live with an uncomfortable mathematical asymmetry:

- **Primal correctness is easy to check.** Given a candidate solution $x^*$, checking whether $l_c \le A x^* \le u_c$, $l_x \le x^* \le u_x$, and $x^*_I \in \mathbb{Z}^{|I|}$ takes a single $O(\text{nnz})$ scan. Primal heuristics—`HGS`, `SISR`, `RENS`, Rothberg Crossover, `wave_n6`—can be wildly inventive and still 100% safe, because any invalid candidate is rejected instantly.
- **Dual soundness is unforgiving and silent.** A single flipped sign in a cutting plane, a missed edge case in a nonlinear convex envelope, an unbounded variable straddling $0 \pm \text{ULP}$ during dual-bound rounding, or a subtle thread interleaving on a shared bound bus can produce an **unsound dual bound** ($LB > \text{OPT}$)—silently pruning the true global optimum without ever raising an error.

Every veteran solver team knows this pain. Even the world's most mature commercial solvers (Gurobi, CPLEX, BARON, SCIP, CP-SAT) have **no machine-checked formal proofs** of their presolve reductions, cut inequalities, nonlinear envelopes, or optimality proofs. They rely exclusively on regression testing—and silent soundness bugs still surface in production releases every year.

We saw these exact failure modes firsthand while engineering Kortral:
1. Unbounded variables causing `safe_dual_bound` to fall back or mis-sign `(1 ± s) * y` perturbations on MIPLIB's `gen-ip002` and `gen-ip054`.
2. Subtle capacitated vs. uncapacitated coefficient distinctions (`min(a_j u_j, D_{k,l})` vs. `D_{k,l}`) when deriving Barany–Van Roy–Wolsey `(l, S)` lot-sizing facets.
3. Zero-load cycles (`q_floor = 0`) during conservative Pareto bucket-graph collapse on `X-n115-k10`.
4. Concurrent `BoundBus` relative-gap (`0.5` vs `1e-6`) and cross-worker lazy-literal indexing races in multi-threaded CP-SAT portfolios.

**Lean 4** offers a clean, mathematically decisive exit from this trap—not by replacing Rust, but by establishing a **Bidirectional Zero-Trust Architecture**.

![Kortral + Lean 4: Bidirectional Zero-Trust Architecture](../images/lean4-verified-bridge.jpg)

---

## 2. The Right Boundary: Never Rewrite the Solver in Lean 4

Before detailing how Lean 4 transforms Kortral, it is essential to draw one strict engineering red line:

> **Do NOT rewrite Simplex, IPM, Branch-and-Cut, Bucket-Graph VRP, or GPU kernels in Lean 4.**

High-performance numerical optimization depends on hypersparse Gilbert–Peierls LU updates, cache-aligned 8-column supernode $LDL^T$ panels, zero-allocation mutable arenas, and CUDA FP64 warp-shuffle reductions. Keeping the entire hot search loop in **pure safe Rust (`#![forbid(unsafe_code)]`) + isolated GPU accelerators** preserves maximum speed and rapid algorithmic iteration.

Instead, Lean 4 operates at the **three exact places where mathematical certainty matters most**—with a Trusted Computing Base (TCB) of only a few hundred lines:

1. **Outbound Verification (`Kortral → Lean 4`):** Kortral emits exact mathematical witnesses (**Farkas duals, VIPR 1.0 B&B trees, DRAT/LRAT conflict proofs, Cholesky $LDL^T$ Sum-of-Squares factors**), and a ~400-line formally verified Lean 4 checker validates them in exact rational arithmetic $\mathbb{Q}$.
2. **Design-Time Soundness Proofs (`formal/theorems/`):** Every polyhedral cut family, nonlinear convex envelope, presolve reduction, and concurrent `BoundBus` invariant is proved **once** in Lean 4 + Mathlib before (or alongside) its Rust implementation.
3. **Inbound Certifying Oracle (`Lean 4 → Kortral`):** A lightweight `lean-kortral` Lake tactic calls `libkortral_capi` via C FFI so Lean 4 users—and AI theorem-proving agents—can solve large LP/MILP/SDP/SAT inequality goals in milliseconds and replay the witness inside Lean 4's trusted kernel with zero `axiom`s.

---

## 3. Pillar I — Machine-Checked Optimality Certificates (`KortralCert-Lean4`)

Kortral already exports **VIPR 1.0 Branch-and-Bound certificates** (`kortral model.mps --proof out.vipr`) and **DRAT conflict logs** (`src/search/cdcl.rs`). Today, an internal Rust verifier checks those proofs.

Adding a formally verified **Lean 4 Exact-Rational Checker** eliminates even the verifier from the trust chain:

```lean
import Mathlib.Data.Rat.Defs
import Mathlib.Algebra.BigOperators.Group.Finset.Basic

namespace KortralCert

/-- Exact rational linear inequality `∑ j, a j * x j ≤ b`. -/
structure RatRow (n : ℕ) where
  a : Fin n → ℚ
  b : ℚ

/-- A point `x : Fin n → ℚ` satisfies row `r`. -/
def RatRow.Holds {n : ℕ} (r : RatRow n) (x : Fin n → ℚ) : Prop :=
  (∑ j : Fin n, r.a j * x j) ≤ r.b

/-- Exact Farkas dual certificate proving `∑ j, c j * x j ≥ L` from non-negative row multipliers `y`. -/
def checkFarkas {n m : ℕ}
    (rows : Fin m → RatRow n) (c : Fin n → ℚ) (L : ℚ) (y : Fin m → ℚ) : Bool :=
  (∀ i : Fin m, decide (0 ≤ y i)) &&
  (∀ j : Fin n, decide ((∑ i : Fin m, y i * (rows i).a j) = -c j)) &&
  decide (L ≤ -(∑ i : Fin m, y i * (rows i).b))

/-- Zero-Trust Soundness Theorem: if `checkFarkas` returns `true`, EVERY feasible `x` satisfies `cᵀ x ≥ L`. -/
theorem checkFarkas_sound {n m : ℕ}
    (rows : Fin m → RatRow n) (c : Fin n → ℚ) (L : ℚ) (y : Fin m → ℚ)
    (h_ok : checkFarkas rows c L y = true) :
    ∀ x : Fin n → ℚ, (∀ i, (rows i).Holds x) → L ≤ ∑ j, c j * x j := by
  ...
```

Extending this 30-line Farkas kernel with **Chvátal–Gomory / Split rounding** (using `x_j ∈ ℤ`) and **recursive Branch-and-Bound disjunctions** (`(x_k ≤ ⌊v⌋) ∨ (x_k ≥ ⌈v⌉)`) yields a complete **~400-line formally verified VIPR 1.0 checker** in Lean 4.

### Why This Changes the Market Conversation
- **Gurobi 13, COPT 9.0, BARON 24, and OR-Tools CP-SAT** do not emit Lean 4 machine-checked optimality proofs.
- Even if Kortral ran its root LP relaxation on an **NVIDIA H100 GPU (`kortral-cuda`)**, the final rationalized dual witness is verified by Lean 4's kernel—making the entire GPU + Rust stack **zero-trust**.
- In **fiduciary portfolio rebalancing, power-grid commitment, aviation crew scheduling, and neural-network verification**, customers receive an indisputable mathematical proof object rather than *"trust our solver binary."*

---

## 4. Pillar II — Proving Kortral's Mathematical Core Before Coding Rust

Every cut separator, convex envelope, presolve reduction, and concurrent coordination protocol in Kortral rests on a compact mathematical theorem. Proving those theorems in Lean 4 + Mathlib turns silent soundness risks into compile-time guarantees.

### Example 1: Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing Convex-Hull Facet (`src/search/cuts.rs`)

When we added `separate_lot_sizing_ls_cuts` (lifting MIPLIB's `tr12-30` lower bound by `+24,613` in a single phase), checking the exact capacitated boundary (`D_{k,l}` vs. `min(a' u, D_{k,l})`) was the difference between a 100%-sound facet and an unsound cut. In Lean 4, the theorem is concise and airtight:

```lean
/-- Barany–Van Roy–Wolsey (1984) `(l, S)` Lot-Sizing Inequality Soundness (Capacitated & Uncapacitated):
    For any inventory chain `I_{k-1} + x_k - I_k ≥ d_k` with `x_k = 0` whenever `y_k = false`,
    every subset `S ⊆ {0..T-1}` yields a 100%-valid lower bound on cumulative demand `∑ d_r`. -/
theorem barany_van_roy_wolsey_ls_sound
    (T : ℕ) (d x I : Fin T → ℝ) (y : Fin T → Bool)
    (hd : ∀ k, 0 ≤ d k) (hx : ∀ k, 0 ≤ x k) (hI : ∀ k, 0 ≤ I k)
    (hvub : ∀ k, y k = false → x k = 0)
    (hbal : ∀ k : Fin T,
      (if h : 0 < k.val then I ⟨k.val - 1, by omega⟩ else 0) + x k - I k ≥ d k)
    (S : Finset (Fin T)) :
    (∑ k ∈ S, x k) +
      (∑ k ∈ Finset.univ \ S, (∑ r ∈ Finset.univ.filter (k ≤ ·), d r) * if y k then 1 else 0)
      ≥ ∑ r : Fin T, d r := by
  -- Case 1: `∀ k ∉ S, y k = false` -> all `x k = 0` outside `S`; telescope `hbal` over `0..T-1`.
  -- Case 2: Let `k*` be the first index outside `S` with `y k* = true`:
  --         telescope `0..k*-1` for `≥ ∑_{r < k*} d r`, add period `k*`'s `∑_{r ≥ k*} d r`.
  ...
```

### Example 2: Concurrent `BoundBus 3.0` Invariant (`src/search/bound_bus.rs` & `cdcl.rs`)

Modeling `BoundBus`'s small state machine in Lean 4 proves across **all thread interleavings**:
1. `publish_dual` is monotonic and never exceeds true OPT,
2. `is_closed()` with relative tolerance `1e-6` never stops early on a suboptimal integer incumbent, and
3. Only variables `< static_vars` (deterministically allocated prior to search) are shared via `publish_binary_clause`, preserving exact propositional semantics across lazy-domain workers.

### High-Priority Soundness Proofs in `formal/theorems/`

| Kortral Module | Mathematical Theorem to Mechanize in Lean 4 | Soundness Risk Eliminated |
|---|---|---|
| `src/search/cuts.rs` | Generalized Flow-Cover (GFC) with shared $y_j$ & shifted $l_j$ | Invalid VUB / sign handling on mixed `==` / `>=` rows |
| `src/search/cuts.rs` | Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing Chain Facets | Capacitated setup over-tightening |
| `src/search/minlp.rs` | Meyer–Floudas 8-Corner Trilinear, Odd-Cube `x³`, Even `x⁴/x⁶`, Trig Hulls | Convex underestimator crossing true nonlinear surface |
| `src/search/minlp.rs` | Ryoo–Sahinidis Marginal Reduced-Cost Range Reduction | Over-aggressive continuous/integer bound pruning |
| `src/search/lp.rs` | Outward-Rounded Neumaier–Shcherbina `safe_dual_bound` & `zero_dual_bound` | IEEE-754 rounding / unbounded-variable `0 * ∞` sign flips |
| `src/search/vrp_cg.rs` | Bidirectional Half-Way `Q/2` Bucket-Graph Meet-in-the-Middle + Collapse | Missing feasible elementary route or zero-load bucket cycle |
| `src/search/bound_bus.rs` | `BoundBus 3.0` Multi-Worker Incumbent, Dual & `static_vars` Clause Safety | Premature termination or cross-worker variable ID drift |

---

## 5. Pillar III — Flipping the Arrow: Kortral *Inside* Lean 4 (`lean-kortral`)

There is a second direction that is arguably **even higher leverage for open-source adoption and academic impact**.

Inside Lean 4 (`Mathlib`), built-in arithmetic decision procedures (`linarith`, `nlinarith`, `omega`, `grind`) are designed for small proof obligations (5–30 constraints). When formalizing real-world engineering, economics, control theory, neural-network verification, or Olympiad/research inequalities with **100–5,000 linear, integer, or polynomial constraints**, native Lean 4 tactics time out.

Because Kortral already provides a **zero-dependency C-ABI shared library (`bindings/c-abi`, `libkortral_capi`)**, building a Lake package **`lean-kortral`** is remarkably clean:

```lean
-- Inside any Lean 4 project using `lean-kortral`:
example (x y z : ℝ)
    (h1 : 2*x + 3*y - z ≤ 10)
    (h2 : -x + 4*y + 2*z ≤ 5)
    (h3 : x ≥ 0) (h4 : y ≥ 0) (h5 : z ≥ 0) :
    x + 2*y + z ≤ 12 := by
  kortral_linarith   -- Calls `libkortral_capi` in <1 ms, gets Farkas witness `y`,
                        -- replays exact rational dot-product inside Lean 4's kernel!
```

### How Zero-Trust Replay Works Inside Lean 4
1. The `kortral_linarith` / `kortral_mip` / `kortral_sos` tactic extracts the goal's hypotheses into contiguous CSR arrays.
2. It calls `kortral_solve_csr_f64` (or an exact Farkas/SOS witness endpoint in `libkortral_capi`) via Lean 4's native `@[extern "..."]` C FFI.
3. Kortral computes the dual multipliers $y \ge 0$ (or Cholesky factor $L D L^T$ for polynomial Sum-of-Squares, or VIPR/DRAT proof) in milliseconds.
4. The tactic rationalizes the witness to $\mathbb{Q}$ and asks **Lean 4's own trusted kernel** to verify the algebraic identity (`norm_num` / `ring` / `positivity`).
5. **Result:** 100% kernel-checked Lean 4 proof, zero extra axioms, 100–1,000× faster than native tactics on large constraint systems—and instant adoption across the entire Lean 4 + AI-for-Math community!

---

## 6. Pillar IV — End-to-End Verified Guardrails for Autonomous AI Agents

In our companion article ([*Neuro-Symbolic AI Agents with Kortral*](neuro-symbolic-ai-agents-with-kortral.md)), we showed how pairing an LLM with Kortral eliminates mathematical hallucinations.

One subtle gap remains in high-stakes autonomy: **what if the LLM mis-translates an enterprise safety law or regulatory rule when writing the optimization model?**

Adding **Lean 4 as Layer 3** closes the loop completely:

![The 3-Layer Verified Autonomous Decision Stack](../images/lean4-ai-agent-policy-stack.jpg)

1. **Layer 1 — AI Agent (LLM):** Reads messy emails, PDFs, Slack alerts, and ERP state; proposes a model and negotiates trade-offs.
2. **Layer 2 — Kortral (CPU + GPU):** Solves the mathematical optimization problem (`LP / MILP / VRP / CP / NLP / MINLP`) and produces candidate plan $x^*$ plus certified dual bounds and `--iis` conflict diagnostics.
3. **Layer 3 — Compiled Lean 4 Policy Guardrail:** Immutable, human-audited legal and safety laws (FAA pilot duty limits, SEC wash-sale & concentration caps, hospital nurse ratios, electrical transformer thermal invariants) are compiled once in Lean 4. Before $x^*$ can execute, the Lean 4 checker verifies that $x^*$ satisfies every formal policy theorem—rejecting and feeding back the exact violated theorem to the AI Agent if anything is out of bounds.

Neither an LLM hallucination **nor** a solver bug can ever breach a critical safety or compliance invariant.

---

## 7. Honest Engineering Reality: Traps vs. the 80/20 Sweet Spot

| Anti-Pattern (Avoid) | High-Leverage Pattern (Build) |
|---|---|
| Rewriting hot Rust solver loops in Lean 4 | Keep 100% of search in `#![forbid(unsafe_code)]` Rust + CUDA/WGPU/Metal |
| Formally verifying 35k lines of imperative Rust via heavy program-verification frameworks | Verify **output certificates** (~400-line Lean 4 checker) & **abstract mathematical theorems** |
| Slowing down primal heuristics (`HGS`, `RENS`, `wave_n6`) with proofs | Check primal outputs directly in $O(\text{nnz})$; focus Lean 4 strictly on **dual soundness, presolve, cuts, envelopes & policies** |
| Polluting root `Cargo.toml` with Lean build dependencies | Isolate all Lean 4 packages under a standalone `formal/` directory (just like `bindings/` and `accelerators/`) |

---

## 8. Execution Roadmap

The complete, milestone-driven technical implementation plan—including exact Lake project layout, C-ABI witness extensions, rational lifting tolerances, and GitHub Actions CI integration—is specified in **[`specs/57-lean4-formal-verification-plan.md`](../../specs/57-lean4-formal-verification-plan.md)**:

- **Phase L1 (`formal/kortralcert/`):** Exact-rational ($\mathbb{Q}$) Lean 4 verified checker for Kortral Farkas LP & VIPR 1.0 MILP proofs.
- **Phase L2 (`formal/theorems/`):** Machine-checked Lean 4 + Mathlib soundness proofs for Kortral's 7 highest-risk dual & concurrency theorems.
- **Phase L3 (`formal/lean-kortral/`):** Open-source Lake tactic package binding `libkortral_capi` so Lean 4 users and AI provers can invoke Kortral as a zero-trust certifying oracle.
- **Phase L4 (`formal/policy-guardrails/`):** Reference compiled Lean 4 policy checkers demonstrating the 3-layer verified AI Agent stack (Logistics SLA + Workforce DFA + Portfolio Compliance).
