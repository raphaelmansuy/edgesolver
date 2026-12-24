# Contributing

Thank you for helping. A slow model, a confusing sentence and a new algorithm are all welcome.

## Good ways to start

- **Send a model that Kortral solves badly.** Use the [benchmark form](https://github.com/raphaelmansuy/kortral/issues/new/choose). These reports help most.
- **Report a mistake**, with the smallest file that shows it.
- **Improve a document or a game.** See the [website guide](site/README.md).
- **Ask or suggest** in [Discussions](https://github.com/raphaelmansuy/kortral/discussions).

Before you write a large change, open an issue so that we can agree on the direction.

## Rules for the code

1. **No `unsafe` in the core.** Everything in `src/` is safe Rust, with no new external packages. Code for C, the browser and graphics cards lives in `bindings/` and `accelerators/`.
2. **Correct before fast.** A bound that is too good, or a solve that runs past its time limit, blocks a release.
3. **Everything in `src/` must run in the browser.** Use `crate::time::Instant` and `crate::parallel::scope`, not the versions from `std`.
4. **Reuse what is there.** The engines share limits, memory of dead ends, simplification and the linear solver. See [Architecture](docs/architecture.md).
5. **Measure before and after.** If you change how Kortral solves, show results on public models, and add a test that fails without your change.

## Set up and check

```bash
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
cargo build --locked --release
```

Run these before you open a pull request:

```bash
# Formatting
cargo fmt --check
cargo fmt --check --manifest-path bindings/c-abi/Cargo.toml
cargo fmt --check --manifest-path bindings/wasm/Cargo.toml
cargo fmt --check --manifest-path accelerators/wgpu/Cargo.toml

# Warnings count as errors
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --manifest-path bindings/c-abi/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path accelerators/wgpu/Cargo.toml --all-targets -- -D warnings

# Tests
cargo test --locked --release

# The browser version
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm
```

Only if you changed these parts:

```bash
# The website, a document, or an output format
node --test site/test/games.test.mjs
node --test site/test/docs.test.mjs
node site/build.mjs --docs

# The C or Python library
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
PYTHONPATH=python python3 -c "import kortral; print(kortral.__file__)"

# The proofs
cd formal/kortralcert && lake build
```

## Rules for the documents

- Write plain English, for someone who has never used a solver.
- Run every command and example you publish.
- Report losses as well as wins, and say how you measured.

## Pull requests

Keep each one about one thing, and fill in the checklist. Your contribution is accepted under the [AGPL](LICENSE), as described in [Licensing](LICENSING.md). Everyone here follows the [Code of Conduct](CODE_OF_CONDUCT.md).
