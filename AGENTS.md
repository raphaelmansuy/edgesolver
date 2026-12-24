# Guide for AI agents

Two parts: how to **use** Kortral to solve problems, and how to **change** its code safely.

## Use Kortral

Read [`skills/kortral/SKILL.md`](skills/kortral/SKILL.md) first. It tells you which tool to choose and how to check an answer.

- **Over MCP:** `./target/release/kortral --mcp`. For a shared server: `./target/release/kortral --mcp-http --bind 127.0.0.1:8080 --auth-token TOKEN`.
- **Tools:** `kortral_solve_model`, `kortral_diagnose_iis`, `kortral_pareto_sweep`, `kortral_solve_vrp`, `kortral_solve_text`, `kortral_check_hxm`, `kortral_capabilities`.
- **On the command line:** use a file name, or `-` for standard input.

```bash
./target/release/kortral --solve-json - [--iis] [--slacks] [--duals] [--lean4-cert] [--nonzero-only] [hxTimeLimit=S]
./target/release/kortral --pareto-json - [hxTimeLimit=S]
./target/release/kortral --solve-vrp - [hxTimeLimit=S]
./target/release/kortral --check-hxm -
./target/release/kortral --capabilities
```

- **Every input and output field:** [`skills/kortral/references/schemas.md`](skills/kortral/references/schemas.md)
- **Complete models to copy from:** [`docs/business-problems.md`](docs/business-problems.md)
- **Settings for each assistant:** [`docs/ai-agents.md`](docs/ai-agents.md)

MCP versions: `2026-07-28` (with `server/discover`, per-request `_meta`, and tasks for long solves) and older clients that begin with `initialize`.

## Change the code

1. **No `unsafe` in the core.** `src/` keeps `#![forbid(unsafe_code)]` and gets no new external packages. Always build with `--locked`. Code for C, the browser and graphics cards belongs in `bindings/` and `accelerators/`.
2. **Everything in `src/` must run in the browser.** Use `crate::time::Instant`, never `std::time::Instant`. Use `crate::parallel::scope`, never `std::thread::scope`.
3. **Never report a wrong bound and never overrun a time limit.** If you change simplification or bounds, read the related theorems in `formal/kortralcert/`.
4. **Run these checks before you finish:**

```bash
cargo fmt --check
cargo fmt --check --manifest-path bindings/wasm/Cargo.toml
cargo fmt --check --manifest-path bindings/c-abi/Cargo.toml
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
cargo test --locked --release
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm
```

5. **If you change the website, the browser version or an output format,** also run:

```bash
node --test site/test/games.test.mjs
node --test site/test/docs.test.mjs
node site/build.mjs --docs
```

`docs/business-problems.md` is generated from `site/src/games/content.js`. Never edit it by hand. See [`site/README.md`](site/README.md).

## Change the documents

- Write for someone who runs a warehouse, not for someone who studies optimisation. Short sentences. Explain a technical word the first time, or leave it out.
- Run every command and example before you publish it.
- Do not claim more than was measured. Say what was compared, with which version, and for how long. Report losses as well as wins.
- If you change a tool field in `src/agent.rs` or `src/mcp.rs`, update [`schemas.md`](skills/kortral/references/schemas.md) in the same change.
- The product is called **Kortral**. Raw records in `specs/` may show earlier names. Leave those as they are.
