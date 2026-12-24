# AGENTS.md — AI Agent Guide for Kortral

This file gives coding and decision agents concise, exact guidance for **using Kortral as an optimization tool** and **contributing safely to the Kortral codebase**.

## Using Kortral as an Optimization Tool

- **Built-in MCP Server (December 2026 MCP `2026-07-28` Dual-Era):**
  Run `./target/release/kortral --mcp` over stdio. Supports `server/discover` + stateless per-request `_meta` (`2026-07-28`) and legacy `initialize` (`2025-11-25`..`2024-11-05`).
- **7 MCP Tools:** `kortral_solve_model`, `kortral_diagnose_iis`, `kortral_pareto_sweep`, `kortral_solve_vrp`, `kortral_solve_text`, `kortral_check_hxm`, `kortral_capabilities`.
- **Direct CLI JSON Pipe (no MCP required):**
  `./target/release/kortral --solve-json - [--iis] [--slacks] [--duals] [--lean4-cert] [--nonzero-only] [hxTimeLimit=S]`
  `./target/release/kortral --pareto-json - [hxTimeLimit=S]`
  `./target/release/kortral --solve-vrp - [hxTimeLimit=S]`
  `./target/release/kortral --check-hxm -`
  `./target/release/kortral --capabilities`
- **Full Agent Skill:** Read [`skills/kortral/SKILL.md`](skills/kortral/SKILL.md) for the decision tree, verification protocol, and schemas.

## Engineering Rules When Editing Kortral

1. **Zero `unsafe` in root crate:** `src/` MUST keep `#![forbid(unsafe_code)]` with zero new external Cargo dependencies (`--locked`). FFI/WASM/GPU code belongs strictly in `bindings/` and `accelerators/`.
2. **WASM Portability (`wasm32-unknown-unknown`):** Inside `src/`, always use `crate::time::Instant` (never `std::time::Instant`) and `crate::parallel::scope` (never `std::thread::scope`).
3. **Soundness & Hard Deadlines:** Zero unsound dual bounds and zero hard-deadline overruns. Check `formal/kortralcert/` (33 zero-`sorry` Lean 4 theorems) when changing presolve or dual-bound math.
4. **Verification Gate before finishing:**
   - `cargo fmt --check` (root + `bindings/wasm` + `bindings/c-abi`)
   - `cargo clippy --locked --all-targets -- -D warnings`
   - `cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings`
   - `cargo test --locked --release`
   - `node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm`
