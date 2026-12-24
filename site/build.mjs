// Builds the static site into site/dist. No npm packages needed.
//   node site/build.mjs                 build
//   node site/build.mjs --serve [port]  build, then preview at http://localhost:4173/kortral/
//   node site/build.mjs --docs          build, and refresh docs/business-problems.md
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { Kortral } from "../bindings/wasm/kortral.js";
import { guide } from "./guide.mjs";
import * as pages from "./pages.mjs";
import { CONTENT } from "./src/games/content.js";
import { GAME_IDS, defaults, gap } from "./src/games/index.js";
import { ask, solveGame } from "./src/js/engine.js";
import { JOINER } from "./src/js/joiner.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const dist = path.join(here, "dist");
const wasmPath = process.env.KORTRAL_WASM ?? path.join(here, "../target/wasm32-unknown-unknown/release/kortral_wasm.wasm");
if (!fs.existsSync(wasmPath)) {
  console.error(`Missing ${wasmPath}\nBuild it first:\n  cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown`);
  process.exit(1);
}
const wasm = fs.readFileSync(wasmPath);
const solver = await Kortral.load(wasm);
const run = async (request) => ask(solver, request);

/** Measured, not typed in: what the habit and the best plan score with each game's starting numbers. */
const facts = {};
for (const id of GAME_IDS) {
  const game = await import(`./src/games/${id}.model.js`);
  const s = game.scenario(defaults(game));
  const answer = await solveGame(game, s, run);
  if (!answer.plan) throw new Error(`${id}: no plan at the starting settings`);
  const best = game.score(s, answer.plan).value, thumb = game.score(s, game.rule(s)).value;
  const words = { rota: `${thumb} grumbles can become ${best}`, promises: `${thumb} suspects, only ${best} guilty` };
  const percent = words[id] ? null : gap(game.goal, thumb, best) * 100;
  facts[id] = { best: game.goal.format(best), thumb: game.goal.format(thumb), percent, short: words[id] ?? `The usual habit is ${percent.toFixed(0)}% worse`, patterns: game.patterns?.(s).length };
}
const joiner = await run({ action: "lp", source: JOINER });
if (joiner.status !== "Optimal") throw new Error("The example on the Learn page must be solved to proof");

fs.rmSync(dist, { recursive: true, force: true });
const write = (file, text) => { const to = path.join(dist, file); fs.mkdirSync(path.dirname(to), { recursive: true }); fs.writeFileSync(to, text); };
fs.cpSync(path.join(here, "assets"), path.join(dist, "assets"), { recursive: true });
fs.cpSync(path.join(here, "src/js"), path.join(dist, "assets/js"), { recursive: true });
for (const f of fs.readdirSync(path.join(here, "src/games"))) if (f !== "content.js") fs.cpSync(path.join(here, "src/games", f), path.join(dist, "assets/games", f));
fs.cpSync(path.join(here, "src/styles/site.css"), path.join(dist, "assets/site.css"));
fs.cpSync(path.join(here, "../bindings/wasm/kortral.js"), path.join(dist, "assets/js/kortral.js"));
fs.cpSync(path.join(here, "../docs/kortral-ai-agent-guide.pdf"), path.join(dist, "assets/kortral-ai-agent-guide.pdf"));
fs.cpSync(path.join(here, "../docs/images/kortral-guide-cover.png"), path.join(dist, "assets/kortral-guide-cover.png"));
const packed = gzipSync(wasm, { level: 9 });
write("assets/kortral_wasm.wasm.gz", packed);
const size = `${(packed.length / 1e6).toFixed(1)} MB`;

const files = { "index.html": pages.home(facts), "learn/index.html": pages.learn(facts, { ...joiner.decisions, profit: joiner.objective }), "studio/index.html": pages.studio(), "use/index.html": pages.use(size), "404.html": pages.missing(), ".nojekyll": "" };
for (const id of GAME_IDS) files[`games/${CONTENT[id].slug}/index.html`] = pages.game(id, facts);
const urls = Object.keys(files).filter((f) => f.endsWith("index.html")).map((f) => pages.SITE + f.replace("index.html", ""));
files["facts.json"] = JSON.stringify(facts, null, 2);
files["sitemap.xml"] = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.map((u) => `  <url><loc>${u}</loc></url>`).join("\n")}\n</urlset>\n`;
Object.entries(files).forEach(([f, text]) => write(f, text));

// Every internal link and asset must exist.
const broken = [];
for (const [f, html] of Object.entries(files)) {
  if (!f.endsWith(".html")) continue;
  const ids = (t) => new Set([...t.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
  for (const [, ref] of html.matchAll(/(?:href|src)="([^"]+)"/g)) {
    if (/^(https?:|data:|blob:)/.test(ref)) continue;
    const [file, hash] = ref.split("#");
    let to = file ? path.join(dist, file.startsWith("/kortral/") ? file.slice(9) : path.join(path.dirname(f), file)) : path.join(dist, f);
    if (fs.existsSync(to) && fs.statSync(to).isDirectory()) to = path.join(to, "index.html");
    if (!fs.existsSync(to)) broken.push(`${f}: ${ref}`);
    else if (hash && !to.includes(`${path.sep}studio${path.sep}`) && !ids(fs.readFileSync(to, "utf8")).has(hash)) broken.push(`${f}: ${ref} (no such section)`);
  }
}
if (broken.length) throw new Error(`Broken links:\n  ${broken.join("\n  ")}`);
console.log(`Built ${urls.length} pages into site/dist (solver ${size} compressed)`);
for (const id of GAME_IDS) console.log(`  ${CONTENT[id].title.padEnd(42)} ${facts[id].thumb.padStart(12)} -> ${facts[id].best}`);

if (process.argv.includes("--docs")) fs.writeFileSync(path.join(here, "../docs/business-problems.md"), guide(facts));

if (process.argv.includes("--serve")) {
  const port = Number(process.argv[process.argv.indexOf("--serve") + 1]) || 4173;
  const TYPES = { ".html": "text/html; charset=utf-8", ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml", ".png": "image/png", ".pdf": "application/pdf", ".woff2": "font/woff2", ".xml": "application/xml", ".gz": "application/gzip" };
  http.createServer((req, res) => {
    let file = path.join(dist, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/^\/kortral/, ""));
    if (file.startsWith(dist) && fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, "index.html");
    const ok = file.startsWith(dist) && fs.existsSync(file);
    res.writeHead(ok ? 200 : 404, { "content-type": TYPES[path.extname(ok ? file : ".html")] ?? "text/plain" });
    res.end(fs.readFileSync(ok ? file : path.join(dist, "404.html")));
  }).listen(port, "127.0.0.1", () => console.log(`Preview: http://localhost:${port}/kortral/`));
}
