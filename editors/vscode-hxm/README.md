# Editor support for HXM files

[Documentation index](../../docs/README.md) · [HXM guide](../../skills/kortral/references/hxm-guide.md)

HXM is the language for Kortral models with formulas and curves. Two parts help you write it:

- **This folder** is a VS Code extension with colours for `.hxm` files.
- **`kortral --lsp`** is a language server. It is part of the `kortral` program and works with any editor that supports language servers.

The server gives you:

- mistakes marked while you type, with line and column
- a short explanation when you point at a word such as `bool`, `list` or `cumulative`
- suggestions as you type
- an outline of the parts of a file, such as `input()` and `model()`

## Set it up

**VS Code.** Install the extension from the folder `editors/vscode-hxm`. For the language server you also need an extension that can start any language server. Set its command to `kortral --lsp` for `.hxm` files.

**Neovim, Helix, Zed.** Add a language server for `.hxm` files with the command `["kortral", "--lsp"]`.

If the editor cannot find `kortral`, use the full path, such as `/path/to/kortral/target/release/kortral`.
