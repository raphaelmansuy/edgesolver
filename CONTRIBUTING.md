# Contributing to Kortral

Thank you for your interest in contributing to **Kortral**! Every improvement—whether an algorithmic breakthrough, a new benchmark failure log, a bug fix, a Lean 4 soundness theorem, or better documentation—is welcome.

## Core Engineering Principles

1. **Zero `unsafe` in the root crate (`#![forbid(unsafe_code)]`)**: All core optimization code under `src/` must remain 100% safe Rust with zero new external Cargo dependencies (`--locked`). Isolated FFI/WASM/GPU code lives strictly under `bindings/` and `accelerators/`.
2. **Soundness First (Zero Unsound Bounds & Zero Hard-Deadline Overruns)**: Every dual bound emitted by LP, MILP, BPC, CP, or Global MINLP must be mathematically valid under floating-point rounding (outward-rounded Neumaier–Shcherbina dual verification + `KortralCert` Lean 4 soundness theorems). A regression that produces an unsound dual bound or misses hard deadlines is a release-blocking bug.
3. **WASM Portability**: Always use `crate::time::Instant` (never `std::time::Instant`) and `crate::parallel::scope` (never `std::thread::scope`) inside `src/` so `wasm32-unknown-unknown` builds and runs cleanly with zero panics.
4. **DRY & SOLID Modularity**: Reuse shared mathematical primitives (`BoundBus`, `WatchedClauseDb`, `solve_relaxation_lp_4tier_warm`, `Presolve`, `TemplateBlock`, `BatchLp` GPU IPC) rather than duplicating solver infrastructure across paradigms.
5. **Measured Before vs. After**: Algorithmic changes should include before-and-after measurements on real public benchmarks (MIPLIB 2017 via `scripts/frozen_sota_bench.py`, CVRPLIB Set A/X, JSPLIB, MiniZinc, MINLPLib, or Mittelmann LP) plus a focused regression test in `tests/`.

## Development Workflow

```bash
# 1. Clone and build
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
cargo build --locked --release

# 2. Run formatting and strict Clippy across native, C-ABI, WASM, and WebGPU crates
cargo fmt --check
cargo fmt --check --manifest-path bindings/c-abi/Cargo.toml
cargo fmt --check --manifest-path bindings/wasm/Cargo.toml
cargo fmt --check --manifest-path accelerators/wgpu/Cargo.toml

cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --manifest-path bindings/c-abi/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path accelerators/wgpu/Cargo.toml --all-targets -- -D warnings

# 3. Run the full release test suite (457 unit, integration, MCP, and doc tests)
cargo test --locked --release

# 4. Build WebAssembly & run real V8 WebAssembly tests
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm

# 5. (Optional) Build C-ABI and test native Python NumPy CSR bindings
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
PYTHONPATH=python python3 -c "import kortral; print(kortral.__file__)"

# 6. (Optional) Verify the Lean 4 formal soundness kernel (33 zero-sorry theorems)
cd formal/kortralcert && lake build
```

## Submitting a Pull Request

1. Open an issue or discussion for major architectural changes before writing large patches.
2. Keep pull requests focused, clean, and well-tested.
3. Fill out the pull request checklist confirming formatting, Clippy (native + `wasm32`), tests, and dual-bound soundness.
4. All contributions are licensed under the project's **GNU AGPL-3.0-or-later** license ([LICENSE](LICENSE)).
