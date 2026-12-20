# Contributing to EdgeSolver

Thank you for your interest in contributing to **EdgeSolver**! Every improvement—whether an algorithmic breakthrough, a new benchmark failure log, a bug fix, or better documentation—is welcome.

## Core Engineering Principles

1. **Zero `unsafe` in the root crate (`#![forbid(unsafe_code)]`)**: All core optimization code under `src/` must remain 100% safe Rust with zero new external Cargo dependencies (`--locked`). Isolated FFI/GPU code lives strictly under `bindings/` and `accelerators/`.
2. **Soundness First (Zero Unsound Bounds)**: Every dual bound emitted by LP, MILP, BPC, CP, or Global MINLP must be mathematically valid under floating-point rounding (outward-rounded Neumaier–Shcherbina dual verification). A regression that produces an unsound dual bound is a release-blocking bug.
3. **DRY & SOLID Modularity**: Reuse shared mathematical primitives (`BoundBus`, `WatchedClauseDb`, `solve_relaxation_lp_4tier_warm`, `Presolve`, `TemplateBlock`, `BatchLp` GPU IPC) rather than duplicating solver infrastructure across paradigms.
4. **Measured Before vs. After**: Algorithmic changes should include before-and-after measurements on real public benchmarks (MIPLIB 2017, CVRPLIB Set A/X, JSPLIB, MiniZinc, MINLPLib, or Mittelmann LP) plus a focused regression test in `tests/`.

## Development Workflow

```bash
# 1. Clone and build
git clone https://github.com/raphaelmansuy/edgesolver.git
cd edgesolver
cargo build --locked --release

# 2. Run formatting and strict Clippy across all crates
cargo fmt --check
cargo fmt --check --manifest-path bindings/c-abi/Cargo.toml
cargo fmt --check --manifest-path accelerators/wgpu/Cargo.toml

cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --manifest-path bindings/c-abi/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --manifest-path accelerators/wgpu/Cargo.toml --all-targets -- -D warnings

# 3. Run the full release test suite (235+ unit, integration, and doc tests)
cargo test --locked --release

# 4. (Optional) Build C-ABI and test zero-copy Python NumPy CSR bindings
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
PYTHONPATH=python python3 -c "import edgesolver; print(edgesolver.__file__)"
```

## Submitting a Pull Request

1. Open an issue or discussion for major architectural changes before writing large patches.
2. Keep pull requests focused, clean, and well-tested.
3. Fill out the pull request checklist confirming formatting, Clippy, tests, and dual-bound soundness.
4. All contributions are licensed under the project's **GNU AGPL-3.0-or-later** license ([LICENSE](LICENSE)).
