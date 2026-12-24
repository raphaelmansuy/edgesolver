# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `0.2.x` (`main`) | Yes |

## Memory Safety & Architecture

- The root `kortral` crate enforces `#![forbid(unsafe_code)]`, eliminating memory-safety vulnerabilities across all parsers (`.hxm`, `.mps`, `.lp`, `.nl`, `.fzn`), IR evaluation, simplex, IPM, branch-and-cut, routing, CDCL, and MINLP engines—both natively and inside WebAssembly (`wasm32-unknown-unknown`).
- Minimal `unsafe` FFI code is strictly isolated inside `bindings/c-abi` (pointer boundary validation), `bindings/wasm` (linear-memory marshaling & `env.kortral_now_ms` host clock import), and GPU accelerators under `accelerators/`.

## Reporting a Vulnerability

If you discover a security issue (such as a denial-of-service parser panic on untrusted input, C-ABI memory safety issue, or LSP server vulnerability):

1. **Please do not open a public issue** for exploitable security flaws.
2. Use **GitHub Private Vulnerability Reporting** under the **Security** tab of [`raphaelmansuy/kortral`](https://github.com/raphaelmansuy/kortral/security).
3. Include a minimal reproduction file (`.mps`, `.lp`, `.hxm`, `.nl`, `.fzn`, or C-ABI call) and expected vs. observed behavior.

We aim to acknowledge reports within 48 hours and release a fix promptly.
