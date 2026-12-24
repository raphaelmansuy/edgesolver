# Security

## Report a problem

Please do not open a public issue for a security problem. Use **Report a vulnerability** on the [Security page](https://github.com/raphaelmansuy/kortral/security) of the repository. Only the maintainers can see it.

Include the smallest file or command that shows the problem, what you expected, and what happened. We aim to answer within 48 hours.

Examples of what we want to hear about:

- a model file that crashes the program or makes it use endless memory
- a way to read or write memory through the C library
- a way around the access token of the shared MCP server

A wrong answer from the solver is serious too, but it is not a secret. Please report it as a [normal bug](https://github.com/raphaelmansuy/kortral/issues/new/choose).

## Supported versions

| Version | Gets fixes |
|---|---|
| 0.2.x and `main` | Yes |
| Older | No |

## What protects you

- The core of Kortral contains no `unsafe` Rust. The compiler refuses to build it otherwise. This rules out a large class of memory errors, also when it reads files from strangers.
- The few places that need `unsafe` code are kept apart: the C library in `bindings/c-abi`, the browser version in `bindings/wasm`, and the graphics card programs in `accelerators/`.

## What you should do yourself

- **Limit time and memory** if strangers can send models. A small file can describe a very large problem. Set a time limit, and run Kortral where the system can stop it.
- **Protect the shared server.** `kortral --mcp-http` does not encrypt. Set `--auth-token`, keep it on a private address, and put a web server with HTTPS in front of it.
- **Treat HXM files as programs.** They can contain loops. Run only files you trust, or run them in isolation.
