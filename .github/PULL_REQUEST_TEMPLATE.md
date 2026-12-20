## Summary

- What does this PR change and why?
- If algorithmic, include measured **before vs. after** benchmark results (primal UB, dual LB, time, nodes, soundness).

## Verification Checklist

- [ ] Root crate remains `#![forbid(unsafe_code)]` with zero new external Cargo dependencies (`--locked`)
- [ ] `cargo fmt --check` passes across root, `bindings/c-abi`, and `accelerators/wgpu`
- [ ] `cargo clippy --locked --all-targets -- -D warnings` passes with zero warnings
- [ ] `cargo test --locked --release` passes (`0` failures)
- [ ] Dual bounds and primal feasibility independently verified (`0` unsound bounds)
- [ ] Added/updated focused regression tests under `tests/`
