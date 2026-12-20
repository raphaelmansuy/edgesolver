# ZZ Solver — Hexaly Modeler (`.hxm`) IDE & LSP Support

ZZ Solver ships a built-in, zero-dependency Language Server Protocol (LSP 3.17) server directly inside the main binary:

```bash
edgesolver --lsp
```

## Capabilities
- **Live Parse & Semantic Diagnostics** (`textDocument/publishDiagnostics`) directly from ZZ's real `.hxm` compiler (`src/hxm/`).
- **Hover Documentation** (`textDocument/hover`) for all decision types (`bool`, `int`, `float`, `list`, `set`, `interval`), lifted structural constraints (`partition`, `disjoint`, `cover`, `distinct`, `cumulative`), reductions, and standard modules (`math`, `json`, `string`, `io`).
- **Autocompletion** (`textDocument/completion`) & **Document Symbols** (`textDocument/documentSymbol`) for `input()`, `model()`, `param()`, `output()`, and user helpers.

## Editor Integration
- **VS Code**: Install `editors/vscode-hxm` (grammar + language configuration) and point any generic LSP client (`edgesolver --lsp`) to `.hxm` files.
- **Neovim / Helix / Zed**: Register `["edgesolver", "--lsp"]` as the language server for `.hxm`.
