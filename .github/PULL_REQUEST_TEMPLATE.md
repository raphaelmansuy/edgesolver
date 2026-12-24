## Summary

- What does this change, and why?
- If it changes how Kortral solves: results **before and after** (best plan, bound, time, correctness).

## Checklist

- [ ] The core still has `#![forbid(unsafe_code)]` and no new external packages (`--locked`)
- [ ] `cargo fmt --check` passes for the root, `bindings/c-abi`, `bindings/wasm` and `accelerators/wgpu`
- [ ] `cargo clippy --locked --all-targets -- -D warnings` passes
- [ ] `cargo test --locked --release` passes
- [ ] Plans and bounds were checked independently, and no bound is wrong
- [ ] There is a test in `tests/` that fails without this change
- [ ] Documents that describe the changed behaviour are up to date
