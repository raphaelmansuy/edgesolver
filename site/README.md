# Kortral Town, the website

The source of <https://raphaelmansuy.github.io/kortral/>: eleven playable business problems, a modelling guide and a Studio. It is plain HTML, CSS and JavaScript. There are no npm packages, no web fonts from other servers and no tracking.

## Build and preview

You need Rust with the `wasm32-unknown-unknown` target, and Node.js 22 or newer.

```bash
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
node site/build.mjs --serve
```

Then open <http://localhost:4173/kortral/>. The result is in `site/dist/`, which Git ignores.

The build solves every game with Kortral and puts the measured numbers in the pages. It stops if a game has no answer or a link is broken.

## Test

```bash
cargo build --locked --release              # for the command-line check
node --test site/test/games.test.mjs
node --test site/test/docs.test.mjs
```

The second test checks the documents of the whole repository: links, pictures, product name, every JSON example, and whether the tool reference matches the real server.

For every game the first test:

1. moves each slider through all its values and also tries every combination of extremes;
2. solves each case with the real WebAssembly build;
3. checks that the plan keeps every rule;
4. compares the score with a separate exact method, such as trying every combination (ticket prices are compared with a fine grid);
5. runs the command-line recipe from the page and compares the answers.

## Where things are

| Path | What it holds |
|---|---|
| `src/games/*.model.js` | The rules of each game: data, scoring, rule of thumb, and the model sent to Kortral. No page code, so tests can use it. |
| `src/games/*.view.js` | How the board looks and reacts. |
| `src/games/content.js` | All the text about each problem. Also the source of `docs/business-problems.md`. |
| `src/js/game.js` | The table that every game shares: sliders, scoreboard, stars and code panel. |
| `src/js/worker.js`, `solver.js` | Kortral in a web worker, so the page never freezes. |
| `src/js/art.js` | The isometric drawing kit and all buildings, drawn in code as SVG. |
| `pages.mjs`, `guide.mjs`, `build.mjs` | Page templates, the generated guide, and the build. |

## Change the text

Edit `src/games/content.js`, then refresh the guide in the docs. The website workflow fails if you forget.

```bash
node site/build.mjs --docs
```

Keep it plain. Write for someone who runs a warehouse, not for someone who studies optimisation. Check every number against the solver, and give a source for every claim about a real company.

## Add a game

1. Write `src/games/NAME.model.js`. Copy a small one, such as `projects.model.js`. It must export `knobs`, `goal`, `scenario`, `empty`, `rule`, `score`, `request`, `decode` and `insight`.
2. Write `src/games/NAME.view.js` with `help`, `draw` and `act`.
3. Add `NAME` to `src/games/index.js`, the text to `src/games/content.js`, and a building to `src/js/art.js`.
4. Add an exact checker to `test/games.test.mjs`. If the rule of thumb is nearly as good as the best plan, the test tells you to pick better numbers.

## Redraw the pictures in the README

The diagrams in `docs/images/` are drawn by a script, in the same style as the town. It needs Google Chrome.

```bash
node site/build.mjs && node site/illustrations.mjs
```

`kortral-town.png` and `kortral-games.png` are screenshots of the site.

## Publish

`.github/workflows/pages.yml` tests, builds and publishes every push to `main`. It needs one setting, once: **Settings → Pages → Source → GitHub Actions**.

## Licences

The code is under the same licence as Kortral. The fonts Fredoka, Atkinson Hyperlegible Next and Atkinson Hyperlegible Mono are under the SIL Open Font License; the texts are in `assets/fonts/`.

## The PDF guide

`docs/kortral-ai-agent-guide.pdf` is built from `site/pdf/`. The build solves every example again and stops if the text and the results no longer agree.

```bash
cargo build --locked --release
node site/pdf/build.mjs
```

It needs Google Chrome and Python 3. With `pypdf` installed, the author and keywords are added too.
