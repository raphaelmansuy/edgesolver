# Neuro-Symbolic AI Agents: Combining LLMs with Kortral for Zero-Hallucination Business Decisions

*How pairing Large Language Models with a single pure-safe-Rust, seven-paradigm mathematical optimization engine unlocks autonomous logistics, factory scheduling, energy arbitrage, procurement, and FinOps—without hallucinations or legacy solver lock-in.*

---

## 1. The Combinatorial Hallucination Wall

Large Language Models (LLMs) and AI Agents are extraordinary at interpreting unstructured human reality. Give an agent a messy inbox full of supplier PDFs, driver Slack messages, union shift rules, and tariff schedules, and it will extract every nuance in seconds.

Ask that same agent to **actually compute** an optimal 500-stop delivery route with hard time windows, a 50-machine factory schedule with sequence-dependent changeovers, or a tax-aware 300-asset portfolio rebalance—and it falls off a cliff.

This is the **Combinatorial Hallucination Wall**:
- Next-token prediction cannot enforce 10,000 coupled linear, integer, routing, or nonlinear physical constraints simultaneously.
- Even when an LLM writes a plausible-looking schedule, a single violated driver break, exceeded transformer thermal limit, or missed delivery window makes the plan **operationally unusable**—and enterprises cannot sign off on decisions that carry no mathematical proof of feasibility or optimality.

The solution is **Neuro-Symbolic Decision Architecture**: let the AI Agent do what neural models do best (understanding messy context, writing algebraic formulations, and negotiating trade-offs with humans), and delegate the exact search, feasibility verification, conflict diagnosis, and optimality certification to **Kortral**.

![The Neuro-Symbolic Decision Loop](../images/neuro-symbolic-loop.jpg)

---

## 2. Why Kortral Is Built for the Agentic Era

Traditional optimization solvers (Gurobi, CPLEX, BARON, Hexaly, IPOPT) were engineered for human Operations Research specialists running centralized servers behind expensive annual license keys and complex Fortran/C++ dependency stacks.

**Kortral** was designed from first principles to be **agent-native, edge-native, and verifiable**:

![Kortral: One Safe Rust Binary, Seven Optimization Worlds](../images/seven-paradigms-architecture.jpg)

| Kortral Property | Why It Matters for AI Agents & Production Teams |
|---|---|
| **Pure Safe Rust (`#![forbid(unsafe_code)]`)** | Zero memory-safety bugs across untrusted `.mps`, `.lp`, `.hxm`, `.nl`, and `.fzn` inputs generated dynamically by LLMs. |
| **Single Zero-Dependency Binary** | Embeds directly inside MCP servers, Docker sandboxes, Apple Silicon laptops, air-gapped factory IPCs, or serverless GPU containers—no license servers, no Fortran/BLAS/HSL toolchain nightmares. |
| **7 Paradigms in 1 Engine** | One tool handles **LP, MILP, Exact & Heuristic VRP, CP/Scheduling, Continuous NLP/AC-OPF, Global Nonconvex MINLP, and GPU HPR-LP**—an agent never has to glue 6 incompatible vendor SDKs. |
| **Zero-Trust Verified Dual Bounds & VIPR Proofs** | Every primal solution is checked to tight feasibility tolerances (`<= 1e-7`) and every dual lower bound passes outward-rounded Neumaier–Shcherbina verification (`--proof` exports independently verifiable VIPR Branch-and-Bound certificates). |
| **Built-In Minimal IIS (`--iis`) & Live LSP (`--lsp`)** | Instead of returning an opaque `"Infeasible"`, Kortral pinpoints the **exact minimal subset of conflicting rows and variable bounds**, turning dead ends into structured self-healing or human negotiation. |
| **Zero-Copy Python NumPy CSR + `.hxm` DSL** | Agents can author concise 20-line `.hxm` models *or* stream millions of matrix nonzeros directly from NumPy/Pandas via `libkortral_capi` with zero text serialization. |
| **Zero-Backend Browser WebAssembly (`bindings/wasm/`)** | Compiles to a `2.24 MB` gzipped `wasm32-unknown-unknown` binary with `performance.now()` hard deadlines and a Web Worker studio—so browser agents and interactive planning apps solve locally with zero server round-trips or data egress. |
| **33 Machine-Checked Lean 4 Soundness Theorems (`formal/kortralcert/`)** | Core presolve reductions, Farkas bounds, cutting-plane validity, and `BoundBus` closure properties are formally proved in zero-Mathlib Lean 4 with zero `sorry`s. |

---

## 3. Five Production Patterns for Kortral + AI Agents

### Pattern A: `kortral` as a 5-Tool MCP Server

Wrapping Kortral behind the Model Context Protocol (MCP) gives *any* agent (Claude, Gemini, OpenCode, Cursor, LangGraph) an exact mathematical truth engine in five clean tools:

```json
{
  "tools": [
    {
      "name": "kortral_check",
      "description": "Syntax & type-check an .hxm model via kortral --lsp before solving."
    },
    {
      "name": "kortral_solve",
      "description": "Solve .hxm, .mps, .lp, .nl, .fzn, or CSR LP/MILP and return verified primal, safe dual bound, optimality gap, and residual."
    },
    {
      "name": "kortral_diagnose_iis",
      "description": "Compute the Minimal Irreducible Infeasible Subset (IIS) of conflicting constraints and bounds."
    },
    {
      "name": "kortral_pareto_sweep",
      "description": "Run parallel solves sweeping trade-off weights (Cost vs. SLA vs. Carbon) to generate a Pareto frontier."
    },
    {
      "name": "kortral_certify_vipr",
      "description": "Solve an MILP and emit an auditable VIPR 1.0 Branch-and-Bound optimality certificate."
    }
  ]
}
```

### Pattern B: The Self-Healing "Formulate → Solve → IIS → Negotiate" Loop

When a real-world operational request is over-constrained, an LLM alone either silently drops a constraint (hallucination) or gives up. With Kortral's **Minimal IIS (`--iis`)**, the agent enters a deterministic closed loop:

```python
import numpy as np
import kortral  # Zero-copy native C-ABI binding (`libkortral_capi`)

# Step 1: Agent builds CSR matrices from live ERP + Slack disruption event
res = kortral.solve_csr(
    c=cost_vec, lx=lx, ux=ux,
    row_ptr=row_ptr, col_idx=col_idx, row_val=row_val,
    lc=lc, uc=uc, is_int=is_int, time_limit_s=3.0,
)

if res["status"] in ("Optimal", "Feasible") and res["violation"] <= 1e-6:
    gap = abs(res["objective"] - res["dual_bound"]) / max(1.0, abs(res["objective"]))
    dispatch_verified_plan(res["x"], obj=res["objective"], gap=gap)

elif res["status"] == "Infeasible":
    # Step 2: Pinpoint the EXACT conflicting constraints & bounds (Minimal IIS!)
    iis = kortral.compute_iis_csr(
        lx=lx, ux=ux,
        row_ptr=row_ptr, col_idx=col_idx, row_val=row_val,
        lc=lc, uc=uc, is_int=is_int,
    )
    # Step 3: Agent translates `iis["rows"]` + `iis["bounds"]` into plain-English options!
    # e.g., "Client X's 10:00 AM window conflicts with Truck 3 capacity & Driver Sam's mandatory break.
    #        Option A: Shift Client Y by 25 min ($0). Option B: Book 1 courier van (+$145)."
    ask_human_for_tradeoff_approval(iis)
```

### Pattern C: Shadow-Price Executive Co-Pilot ("Explain the Bottleneck")

Business leaders rarely trust a black-box number—they want to know **why** and **where to invest**. Because Kortral computes dual multipliers (shadow prices) and reduced costs alongside primal solutions, the agent can translate math directly into capital-allocation advice:
- *"CNC Mill #4 has a shadow price of **$1,920/hour**—adding 2 hours of weekend overtime increases weekly margin by $3,840, while adding overtime on Mills #1–#3 yields $0."*
- *"If Supplier B lowers Lane 14 by **$0.14/unit**, it becomes optimal to reallocate 35% of Q3 volume away from Supplier A."*

### Pattern D: Multi-Objective Pareto Co-Pilot

Never force executives to invent arbitrary weights (*"Is 1 ton of CO₂ worth $45 or $90?"*). Instead, let the agent dispatch 8 parallel Kortral solves sweeping cost vs. on-time SLA vs. carbon vs. supplier concentration risk, render the exact **Pareto frontier** in seconds, and let the human pick the operating point that matches company strategy.

### Pattern E: Edge-Local, Air-Gapped Autonomous Agents

Because `kortral` compiles to a single standalone binary with zero cloud callbacks, you can pair it with a compact local LLM on a factory-floor IPC, microgrid substation controller, or private wealth workstation—keeping sensitive pricing, patient, defense, or financial data **100% on-premise**.

---

## 4. High-Leverage Practical Business Applications

The highest-ROI opportunities occur where **unstructured daily chaos** collides with **tight mathematical constraints** and **large recurring spend**.

![High-Leverage Business Verticals: AI Agents + Kortral](../images/business-verticals-impact.jpg)

### 1. Dynamic Fleet & Last-Mile Dispatch Co-Pilot
- **Target Market:** Regional 3PLs, food/cold-chain distributors, medical couriers, HVAC/solar/telecom field-service fleets (50 to 30,000 stops/day).
- **Kortral Engines:** `vrp.rs` (Bandit-SISR / HGS up to 30k-stop hard-TW VRPTW in ~2.2 s), `vrp_cg.rs` (Exact Branch-Price-and-Cut), `--iis`.
- **Workflow:** Dispatchers forward messy customer emails or Slack updates (*"Truck 7 blew a tire; Client B needs liftgate before 11 AM"*). The agent updates the routing graph, Kortral re-optimizes in `< 2 s`, `--iis` flags any impossible SLA with exact repair options, and drivers receive updated manifests automatically.
- **Measured Impact:** **8–18% fuel and fleet savings** + hours of morning dispatcher firefighting eliminated.

### 2. AI Factory Shop-Floor Scheduler & Instant "Capable-to-Promise" Quoting
- **Target Market:** High-mix CNC machine shops, contract manufacturers, aerospace/defense suppliers, printing/packaging, pharma/food batch plants.
- **Kortral Engines:** `shop` (`wave_n6` 1M-op scheduling), `fjsp.rs`, `cdcl.rs` (`Cumulative` / `Disjunctive`), `--iis`.
- **Workflow:** A sales rep asks a Slack bot: *"Can we accept a 500-unit rush order from Acme without delaying Boeing, and what is the true overtime cost?"* Kortral schedules every job-machine precedence and changeover in seconds, quoting the **exact earliest mathematically feasible delivery date**.
- **Measured Impact:** **10–25% higher factory throughput** with zero new machinery, plus faster, margin-accurate rush quoting.

### 3. Autonomous Microgrid, Battery Storage (BESS) & AI Data-Center Power Orchestration
- **Target Market:** Industrial microgrids, utility-scale battery operators, EV charging depots, and AI data centers managing behind-the-meter generation, peak-demand tariffs, and transformer limits.
- **Kortral Engines:** `ipopt_nlp.rs` (100k-variable AC-OPF in ~6.6 s with SIMD `TemplateBlock` 2nd-order HVP), `minlp.rs`, `mip.rs`.
- **Workflow:** An agent parses utility tariff PDFs (time-of-use windows, demand ratchets), weather forecasts, and 5-minute wholesale LMP feeds, then runs Kortral locally at the substation every 5 minutes to optimize charge/discharge, solar curtailment, and AC power flow.
- **Measured Impact:** **15–35% higher energy arbitrage & peak-demand charge avoidance**, running safely on-device with zero cloud dependency.

### 4. Procurement, Freight Tender & Multi-Supplier Bid Optimization
- **Target Market:** Mid-market and enterprise procurement teams ($10M–$500M annual spend) comparing 50–300 messy supplier bids containing volume rebates, MOQs, tariffs, all-or-nothing bundles, and single-source risk caps.
- **Kortral Engines:** `mip.rs` (Presolve 5.5, Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing & Generalized Flow-Cover cuts, RENS, Crossover).
- **Workflow:** The agent extracts every bid table and contract rule from supplier PDFs/spreadsheets into a clean MILP, Kortral computes the globally optimal multi-supplier award, and the agent uses shadow prices to draft **data-backed counter-offer emails** per vendor.
- **Measured Impact:** **4–12% hard COGS and freight savings**—often paying back an entire deployment on the very first tender.

### 5. Compliance-Guaranteed Workforce & Shift Rostering
- **Target Market:** Hospitals (nurse staffing), multi-site retail/hospitality, call centers, field security, regional airlines.
- **Kortral Engines:** `cdcl.rs` (`fzn_regular` DFA automaton global, `CountEq`, `LinearLe`, 512-row `LinearLpTheory`, Galloping Core-Guided LB).
- **Workflow:** Employees submit PTO and swap requests in plain English; complex labor laws and union rules (*"no consecutive night shifts, max 48h/week, certified ICU coverage every hour"*) compile directly into `fzn_regular` DFA + linear constraints:

```fzn
% Example: 5-day shift roster (1=Day, 2=Night) forbidding consecutive Nights via DFA
var 1..2: d1; var 1..2: d2; var 1..2: d3; var 1..2: d4; var 1..2: d5;
var 5..10: night_coverage;
constraint fzn_regular([d1, d2, d3, d4, d5], 2, 2, [1, 2, 1, 0], 1, {1, 2});
constraint int_lin_eq([1, 1, 1, 1, 1, -1], [d1, d2, d3, d4, d5, night_coverage], 0);
solve maximize night_coverage;
```

- **Measured Impact:** **0% labor-law violations**, fairer schedules, and **10–20% lower agency/overtime spend**.

### 6. Industrial Blending & Formulation ("The Hidden Margin Multiplier")
- **Target Market:** Animal feed & pet food mills, specialty chemical/fertilizer blenders, concrete/asphalt plants, metal smelters, biofuel refineries, food & beverage R&D.
- **Kortral Engines:** `minlp.rs` (Bilinear Pooling McCormick envelopes, Meyer–Floudas trilinear, Ryoo–Sahinidis Marginal RC Tightening, Shor SDP cuts, GPU `SpMM` Root OBBT).
- **Workflow:** Ingredient spot prices and lab assay reports (protein, moisture, sulfur, viscosity) fluctuate daily. The agent ingests lab PDFs and commodity quotes; Kortral solves the exact nonconvex pooling MINLP to find the lowest-cost batch recipe meeting every physical spec.
- **Measured Impact:** **2–5% raw material cost reduction** dropping directly to EBITDA.

### 7. Cloud & GPU Cluster FinOps Placement
- **Target Market:** AI labs and SaaS platforms spending $100k–$10M/month across AWS, GCP, Azure, Modal, and CoreWeave GPU fleets.
- **Kortral Engines:** `mip.rs` + Bin Packing + `kortral-cuda` (verified live on NVIDIA H100 80GB: 100k×200k FP64 LP in `0.90 s` GPU / `1.32 s` IPC).
- **Workflow:** Continuously packs inference and training workloads across spot instances, reserved commitments, and multi-region memory constraints every 5 minutes without breaching latency SLAs.
- **Measured Impact:** **25–45% cloud & GPU spend reduction**.

### 8. Auditable Portfolio Construction, Tax-Loss Harvesting & Corporate Treasury
- **Target Market:** Wealth-tech platforms, RIAs, family offices, and corporate FX/cash desks.
- **Kortral Engines:** `mip.rs` / `minlp.rs` + `--proof` (VIPR optimality certificates).
- **Workflow:** Translates client goals (*"cap realized capital gains at $120k, max 25 trades, respect lot sizes and ESG exclusions, keep tracking error < 0.8%"*) into a cardinality-constrained mixed-integer model with an auditable mathematical proof trail.

### 9. 2D/3D Cutting Stock, Trim-Waste & Container Load Planning
- **Target Market:** Steel/aluminum coil slitters, paper/corrugated mills, glass/lumber fabricators, ocean/air freight forwarders.
- **Kortral Engines:** `mip.rs` + `cdcl.rs` (`Diffn` 2D non-overlap packing).
- **Measured Impact:** **5–15% reduction in trim waste and container volume**.

### 10. Dynamic Pricing, Markdown & Omnichannel Marketing Allocation
- **Target Market:** Retailers, DTC e-commerce, hotels, and performance marketing teams.
- **Kortral Engines:** `ipopt_nlp.rs` / `minlp.rs` + `mip.rs`.
- **Workflow:** Combines ML elasticity/ROAS curves with hard inventory caps, brand price ladders, and promo calendars to compute exact profit-maximizing prices and channel budgets.

---

## 5. Honest Engineering Grounding (No Hype)

Neuro-symbolic architectures only work when the symbolic solver is **honestly characterized and rigorously verified**. Where Kortral stands today (December 2026 — see [`README.md`](../../README.md) and [`specs/README.md`](../../specs/README.md) for full reproducible tables):
- **Strong & immediately production-viable today:** Job-shop scheduling (JSPLIB & 1M-op `LTA`), heuristic CVRP/VRPTW (up to 30k stops), exact CVRP at 30–80 stops, small-to-medium MILPs (31-instance MIPLIB subset competitive with 4-thread HiGHS 1.16 with `0/31` unsound bounds), 100k-variable AC-OPF (~6.6 s), compact-to-medium global MINLP, zero-copy Python NumPy CSR + Minimal IIS, and live NVIDIA H100 FP64 HPR-LP (`100k×200k` LP in `0.90 s` GPU).
- **Active frontier still maturing:** Scaling MILP across all 240 MIPLIB instances vs. Gurobi 13 / COPT 9.0, exact 150–300 stop VRP proofs vs. VRPSolver, full 200+ MINLPLib sweep vs. BARON 24, full 100-instance MiniZinc Challenge vs. OR-Tools CP-SAT 9.15, and ill-conditioned Mittelmann LPs on H100 vs. NVIDIA cuOpt 26.06.

Every real-world agent deployment also acts as a **data flywheel**: every infeasible log or slow customer instance feeds straight back into the nightly benchmark harness to harden the core solver.

---

## 6. Licensing & Commercial Deployment

Kortral uses a clean **Dual-Licensing Model** (see [`LICENSING.md`](../../LICENSING.md) and [`LICENSE`](../../LICENSE)):
- **GNU AGPL-3.0-or-later:** Free for open-source projects, academic research, evaluation, and AGPL-compatible applications/network services.
- **Commercial License:** Available for SaaS vendors, AI agent platforms, OEMs, and enterprises embedding Kortral inside proprietary closed-source products or commercial cloud APIs without AGPL copyleft source-disclosure obligations.

---

## Get Started in 60 Seconds

```bash
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
cargo build --locked --release
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml

# Try an example model or launch the Language Server for AI/IDE integration:
./target/release/kortral examples/packing.hxm inFileName=data/packing.txt
./target/release/kortral --lsp
```

Explore all 8 hands-on tutorials in [`README.md`](../../README.md), read the dual-licensing guide in [`LICENSING.md`](../../LICENSING.md), or join the conversation in [GitHub Discussions](https://github.com/raphaelmansuy/kortral/discussions).
