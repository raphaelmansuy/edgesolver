// Builds the PDF guide "From messy emails to the best plan".
//   cargo build --locked --release && node site/pdf/build.mjs
// Needs Google Chrome (or CHROME=/path) and Python 3. Every figure is solved or scored again while building.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { css } from "./style.mjs";
import { pages } from "./pages.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, "../..");
const out = path.join(root, "docs/kortral-ai-agent-guide.pdf");
const cli = process.env.KORTRAL_CLI ?? path.join(root, "target/release/kortral");
const run = (cmd, args, input) => {
  const r = spawnSync(cmd, args, { encoding: "utf8", input, maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(" ")}: ${r.stderr}`);
  return r.stdout;
};
const load = (name) => JSON.parse(fs.readFileSync(path.join(root, `examples/agents/${name}.json`), "utf8"));
const solve = (model, ...flags) => JSON.parse(run(cli, ["--solve-json", "-", ...flags], JSON.stringify(model)));
const best = (model) => { const r = solve(model); if (r.status !== "Optimal") throw new Error(`expected a proven plan, got ${r.status}`); return r; };

// ---- the battery shortage
const base = load("shortage");
const change = (edit) => { const m = structuredClone(base); edit(m); return m; };
const row = (m, name) => m.constraints.find((c) => c.name === name);
const plan = best(base);
const dealers = [0.1, 0.2, 0.3, 0.4, 0.5].map((share) => ({ share, cost: plan.objective - best(change((m) => m.constraints.push({ name: "dealers", terms: { dealers_city: 1, dealers_trekking: 1 }, sense: ">=", rhs: 2000 * share }))).objective }));
const hours = best(change((m) => { row(m, "factory_hours").rhs += 100; })).objective - plan.objective;
const without = best(change((m) => { m.variables.find((v) => v.name === "use_second_source").ub = 0; })).objective;
const clash = solve(load("shortage-no-second-source"));
if (clash.status !== "Infeasible") throw new Error("the clash should be impossible");
const possible = (edit) => { const m = load("shortage-no-second-source"); edit(m); return solve(m).status === "Optimal"; };
if (!possible((m) => { row(m, "battery_packs").rhs = 6120; }) || possible((m) => { row(m, "battery_packs").rhs = 6119; })) throw new Error("120 packs should be exactly enough");

// Habits: fill the orders in some sequence while packs and hours last, then buy packs and hours in the best way for that plan.
const PACKS = { city: 1, trekking: 1, cargo: 2 }, HOURS = { city: 2.2, trekking: 3, cargo: 5.5 };
const orders = base.variables.filter((v) => /_(city|trekking|cargo)$/.test(v.name)).map((v) => { const [who, bike] = v.name.split("_"); return { name: v.name, who, bike, ordered: v.ub, margin: base.objective.terms[v.name] }; });
const size = (who) => orders.filter((o) => o.who === who).reduce((s, o) => s + o.ordered, 0);
const score = (sent) => best(change((m) => {
  m.constraints = m.constraints.filter((c) => !["nordic_at_most_800", "bikeshare_all_or_nothing"].includes(c.name));
  m.constraints.push({ name: "bikeshare", terms: { bikeshare_city: 1, keep_bikeshare: -1600 }, sense: ">=", rhs: 0 });
  for (const o of orders) m.constraints.push({ name: `fix_${o.name}`, terms: { [o.name]: 1 }, sense: "=", rhs: sent[o.name] });
})).objective;
const fill = (sorted) => { let p = 7500, h = 19000; const sent = {}; for (const o of sorted) { const n = Math.floor(Math.min(o.ordered, p / PACKS[o.bike], h / HOURS[o.bike]) + 1e-9); sent[o.name] = n; p -= n * PACKS[o.bike]; h -= n * HOURS[o.bike]; } return sent; };
const total = (table) => orders.reduce((s, o) => s + o.ordered * table[o.bike], 0);
const share = Math.min(7500 / total(PACKS), 19000 / total(HOURS));
const habits = {
  margin: score(fill([...orders].sort((a, b) => b.margin - a.margin))),
  largest: score(fill([...orders].sort((a, b) => size(b.who) - size(a.who) || b.margin - a.margin))),
  same: score(Object.fromEntries(orders.map((o) => [o.name, Math.floor(o.ordered * share)]))),
};

const facts = { plan, dealers, hours: hours / 100, without, habits, orders, withDealers: best(load("shortage-dealers")), book: best(load("orderbook")), trials: JSON.parse(run("python3", [path.join(root, "examples/agents/check_trials.py"), "--json"])) };

// Typographic apostrophes in the text, but not in code or tags.
const curly = (s) => s.split(/(<pre>[\s\S]*?<\/pre>|<code>[\s\S]*?<\/code>|<[^>]*>)/).map((part, i) => (i % 2 ? part : part.replace(/(\p{L})'/gu, "$1’"))).join("");
const font = (f) => `url(data:font/woff2;base64,${fs.readFileSync(path.join(here, "../assets/fonts", f)).toString("base64")})`;
const photo = `data:image/jpeg;base64,${fs.readFileSync(path.join(here, "raphael.jpg")).toString("base64")}`;
const qr = fs.readFileSync(path.join(here, "linkedin-qr.svg"), "utf8");
const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>From messy emails to the best plan: using Kortral with AI agents</title><style>${css(font)}</style></head><body>${curly(pages(facts, { photo, qr }))}</body></html>`;

const chrome = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"].find((p) => p && fs.existsSync(p));
if (!chrome) throw new Error("Chrome not found. Set CHROME=/path/to/chrome.");
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "kortral-pdf-"));
try {
  const page = path.join(tmp, "guide.html"), raw = path.join(tmp, "guide.pdf");
  fs.writeFileSync(page, html);
  if (process.env.KEEP_HTML) fs.writeFileSync(process.env.KEEP_HTML, html);
  spawnSync(chrome, ["--headless=new", "--disable-gpu", "--no-pdf-header-footer", "--generate-pdf-document-outline", `--user-data-dir=${path.join(tmp, "profile")}`, "--virtual-time-budget=4000", `--print-to-pdf=${raw}`, `file://${page}`], { timeout: 120000 });
  if (!fs.existsSync(raw)) throw new Error("Chrome did not write the PDF");
  // Chrome drops the space where a heading wraps, so the bookmarks get their full titles back here.
  const headings = [...html.matchAll(/<h[1-3][^>]*>([\s\S]*?)<\/h[1-3]>/g)].map((m) => m[1].replace(/<[^>]*>/g, "").trim());
  // Author, subject and keywords need pypdf. Without it the PDF is complete but has only a title.
  const meta = `import json, re, sys\nfrom pypdf import PdfWriter\nfrom pypdf.generic import NameObject, TextStringObject\nw=PdfWriter(clone_from=sys.argv[1])\nnames={re.sub(r'\\s','',n):n for n in json.loads(sys.argv[3])}\ndef fix(o):\n  while o is not None:\n    o=o.get_object()\n    k=re.sub(r'\\s','',str(o.get('/Title','')))\n    if k in names: o[NameObject('/Title')]=TextStringObject(names[k])\n    if '/First' in o: fix(o['/First'])\n    o=o.get('/Next')\nfix(w._root_object['/Outlines'].get('/First'))\nw.add_metadata({"/Title":"From messy emails to the best plan","/Author":"Raphael Mansuy","/Subject":"How to use Kortral with ChatGPT, Claude, Pi, Grok and other AI agents","/Keywords":"Kortral, optimisation, AI agents, MCP, ChatGPT, Claude, Pi, Grok, planning"})\nw.write(sys.argv[2])`;
  if (spawnSync("python3", ["-c", meta, raw, out, JSON.stringify(headings)]).status !== 0) { fs.copyFileSync(raw, out); console.warn("pypdf not found: author and keywords are missing"); }
  console.log(`${path.relative(root, out)}  ${(fs.statSync(out).size / 1024).toFixed(0)} KB`);
} finally {
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
}
