// Draws the illustrations used in the README and docs, in the same style as the site.
//   node site/build.mjs && node site/illustrations.mjs [name ...]
// Needs Google Chrome or Chromium. Set CHROME=/path/to/chrome if it is not found.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { agentCss, agentPictures } from "./illustrations-agents.mjs";
import { lot } from "./src/js/art.js";
import { CONTENT } from "./src/games/content.js";
import { GAME_IDS } from "./src/games/index.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, "../docs/images");
const factsFile = path.join(here, "dist/facts.json");
if (!fs.existsSync(factsFile)) throw new Error("Run node site/build.mjs first.");
const facts = JSON.parse(fs.readFileSync(factsFile, "utf8"));
const chrome = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"].find((p) => p && fs.existsSync(p));
if (!chrome) throw new Error("Chrome not found. Set CHROME=/path/to/chrome.");
const font = (f) => `url(data:font/woff2;base64,${fs.readFileSync(path.join(here, "assets/fonts", f)).toString("base64")})`;

const cube = `<svg viewBox="0 0 40 40" class="cube"><path d="M20 3 35 11.5 20 20 5 11.5z" fill="#ffc629"/><path d="M5 11.5 20 20v17L5 28.5z" fill="#ff6a4d"/><path d="M35 11.5 20 20v17l15-8.5z" fill="#2f6bf0"/></svg>`;
const arrow = `<svg viewBox="0 0 60 40" class="arrow"><path d="M4 20h46M36 6l15 14-15 14" fill="none" stroke="#1b2245" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

const PICTURES = {
  "how-it-works": [1280, 520, `<div class="how"><div class="ask">
      <section class="sun"><h2>What can you decide?</h2><p>How many tables and chairs to make</p></section>
      <section class="blue"><h2>What do you want?</h2><p>The most profit</p></section>
      <section class="ink"><h2>What must be true?</h2><p>At most 100 hours and 80 planks</p></section></div>
    ${arrow}<div class="solver">${cube}<b>Kortral</b></div>${arrow}
    <div class="reply"><span>Proven best</span><b>20 tables</b><b>60 chairs</b><strong>$2,600</strong></div></div>`],
  "habit-or-solver": [1280, 640, (() => {
    const rows = GAME_IDS.filter((id) => facts[id].percent !== null).sort((a, b) => facts[b].percent - facts[a].percent);
    const top = facts[rows[0]].percent;
    return `<div class="bars"><h1>How far a sensible habit falls short of the best plan</h1>${rows.map((id) => `<div class="v-${CONTENT[id].value}">${lot(id, { tile: true })}<b>${CONTENT[id].title}</b><i><u style="width:${(facts[id].percent / top) * 100}%"></u></i><strong>${facts[id].percent.toFixed(0)}%</strong><small>${facts[id].thumb} instead of ${facts[id].best}</small></div>`).join("")}</div>`;
  })()],
  engines: [1280, 770, `<div class="engines">${[
    ["blend", "Amounts", "Linear programming", ".lp  .mps  JSON"],
    ["depots", "Yes or no, whole numbers", "Mixed-integer programming", ".lp  .mps  JSON"],
    ["routes", "Vehicles and stops", "Routing engines", "routing JSON  Rust"],
    ["factory", "Order and time", "Constraint programming", ".fzn  .hxm"],
    ["battery", "Smooth curves", "Nonlinear programming", ".nl  .hxm"],
    ["tickets", "Hills and valleys", "Global optimisation", ".hxm"],
    ["promises", "Rules that clash", "Conflict finding", "--iis"],
  ].map(([id, shape, engine, write]) => `<div>${lot(id)}<h2>${shape}</h2><p>${engine}</p><code>${write}</code></div>`).join("")}<div class="core">${cube}<h2>One program</h2><p>Safe Rust, no other solver needed</p></div></div>`],
  "head-to-head": [1280, 620, (() => {
    // From docs/comparison.md. "none" are models where one side had nothing to compare.
    const rows = [
      ["Factory schedules", "CP-SAT 9.15", 11, 5, 0, 0], ["Delivery routes", "PyVRP 0.14.1", 73, 1, 26, 0],
      ["Whole numbers: best plan", "HiGHS 1.16.1", 89, 71, 40, 0], ["Whole numbers: best bound", "HiGHS 1.16.1", 43, 49, 55, 53], ["Linear models: speed", "HiGHS 1.16.1", 10, 0, 18, 0],
    ];
    const part = (n, all, cls) => (n ? `<u class="${cls}" style="width:${(n / all) * 100}%">${n / all < 0.02 ? "" : n}</u>` : "");
    return `<div class="duel"><h1>Kortral against other solvers</h1><p class="key"><span class="win">Kortral better</span><span class="tie">Same result</span><span class="loss">Other solver better</span><span class="none">Not comparable</span></p>${rows.map(([name, who, w, d, l, n]) => { const all = w + d + l + n; return `<div><b>${name}<small>against ${who}, ${all} cases</small></b><i>${part(w, all, "win")}${part(d, all, "tie")}${part(l, all, "loss")}${part(n, all, "none")}</i></div>`; }).join("")}<p class="foot">Short tests run by the Kortral project, December 2026. Mostly 1 to 5 seconds. In routing the average difference was only 0.13%.</p></div>`;
  })()],
  "proof-check": [1280, 480, `<div class="loop short"><section class="blue"><h2>Kortral searches</h2><p>Fast and clever. It may use any trick.</p></section>${arrow}<section><h2>A record</h2><p>The plan, and the numbers behind the claim “nothing is better”</p></section>${arrow}<section class="ink"><h2>A small checker</h2><p>Slow and simple. It trusts nothing and says yes or no.</p></section></div>`],
  ...agentPictures(path.join(here, "..")),
};
const css = `@font-face{font-family:Fredoka;src:${font("fredoka.woff2")};font-weight:500 700}@font-face{font-family:Atkinson;src:${font("atkinson.woff2")};font-weight:400 700}@font-face{font-family:Mono;src:${font("atkinson-mono.woff2")};font-weight:400 700}
*{box-sizing:border-box;margin:0;animation:none!important}.smoke{display:none}body{background:#d9eefc;color:#1b2245;font:400 21px/1.35 Atkinson;overflow:hidden}h1,h2,b,strong{font-family:Fredoka;font-weight:600;line-height:1.15}
.how{height:100vh;display:flex;align-items:center;justify-content:center;gap:26px;padding:0 44px}.ask{display:grid;gap:16px;width:440px}.ask section{border-radius:20px;padding:20px 26px}.ask h2{font-size:29px}.ask p{font-size:22px;margin-top:5px}.sun{background:#ffc629}.blue{background:#1f56d0;color:#fff}.ink{background:#1b2245;color:#fff}.arrow{width:66px;flex:none}.solver{text-align:center;width:210px;flex:none}.solver .cube{width:190px}.solver b{font-size:40px}.reply{background:#fff;border:4px solid #1b2245;border-radius:24px;box-shadow:0 9px 0 #1b2245;padding:26px 30px;width:286px;display:grid;gap:4px}.reply b{font-size:37px}.reply strong{font-size:54px;color:#0b7a5e;margin-top:6px}.reply span{font:600 20px Fredoka;color:#fff;background:#0b7a5e;border-radius:9px;padding:4px 13px;justify-self:start;margin-bottom:8px}
.bars{padding:28px 48px 0}.bars h1{font-size:35px;margin-bottom:14px}.bars>div{display:grid;grid-template-columns:64px 292px 1fr 74px 262px;gap:16px;align-items:center;height:58px}.bars .lot{width:64px}.bars b{font-size:21px}.bars i{display:block;background:#fff;border-radius:10px;height:30px}.bars u{display:block;height:30px;border-radius:10px;background:var(--v)}.bars strong{font-size:28px}.bars small{font-size:19px;color:#3d466d}.v-save{--v:#0b7a5e}.v-earn{--v:#2456cc}.v-waste{--v:#b8325f}.v-keep{--v:#b5421f}
.engines{height:100vh;padding:30px 34px;display:grid;grid-template-columns:repeat(4,1fr);grid-template-rows:1fr 1fr;gap:20px}.engines>div{background:#fff;border-radius:22px;padding:10px 14px 16px;text-align:center;display:flex;flex-direction:column;align-items:center}.engines .lot{width:160px;margin-bottom:6px}.engines h2{font-size:24px}.engines p{font-size:19px;color:#3d466d;margin:3px 0 6px}.engines code{font:600 17px Mono;color:#1d4fc4;white-space:pre}.engines .core{background:#1b2245;color:#fff;justify-content:center}.duel{padding:30px 48px 0}.duel h1{font-size:38px}.duel .key{display:flex;gap:26px;margin:14px 0 20px;font-size:19px}.key span::before{content:"";display:inline-block;width:20px;height:20px;border-radius:6px;margin-right:8px;vertical-align:-3px;background:var(--k)}.win{--k:#0b7a5e}.tie{--k:#a9b6d8}.loss{--k:#d9502f}.none{--k:#fff}.duel>div{display:grid;grid-template-columns:355px 1fr;gap:20px;align-items:center;height:78px}.duel b{font-size:24px}.duel small{display:block;font:400 18px Atkinson;color:#3d466d}.duel i{display:flex;height:46px;border-radius:12px;overflow:hidden}.duel u{background:var(--k);color:#fff;text-decoration:none;font:600 22px/46px Fredoka;text-align:center;font-style:normal}.duel u.tie,.duel u.none{color:#1b2245}.duel .foot{font-size:18px;color:#3d466d;margin-top:14px}
.loop{display:flex;align-items:center;justify-content:center;gap:22px;padding:44px 44px 0}.loop section{flex:1;height:350px;background:#fff;border-radius:26px;padding:24px;text-align:center;display:flex;flex-direction:column;align-items:center;justify-content:flex-end}.loop section.blue{background:#1f56d0}.loop section.ink{background:#1b2245}.loop .lot{width:180px}.loop .cube{width:138px;margin-bottom:26px}.loop h2{font-size:33px;margin-bottom:8px}.loop p{font-size:22px;min-height:60px}.bubble{background:#ffc629;color:#1b2245;border-radius:22px 22px 22px 4px;font:600 24px Fredoka;padding:22px;margin-bottom:44px}.back{position:relative;margin:14px 200px 0;height:92px}.back svg{width:100%;height:62px}.back span{position:absolute;left:0;right:0;top:40px;text-align:center}.back span{font:600 22px Fredoka}.back b{background:#d9eefc;padding:0 18px;font-size:23px}.back{text-align:center}.loop.short{height:100vh;padding-top:0}.loop.short section{height:290px;justify-content:center}.loop.short p{font-size:23px}
.core .cube{width:128px;margin-bottom:12px}.engines .core p{color:#dbe5fb}` + agentCss;

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "kortral-art-"));
try {
  const wanted = process.argv.slice(2);
  for (const [name, [w, h, body]] of Object.entries(PICTURES)) {
    if (wanted.length && !wanted.includes(name)) continue;
    const page = path.join(tmp, `${name}.html`), png = path.join(out, `${name}.png`);
    fs.writeFileSync(page, `<!doctype html><meta charset="utf-8"><style>${css}</style>${body}`);
    fs.rmSync(png, { force: true });
    spawnSync(chrome, ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1.5", `--user-data-dir=${path.join(tmp, "profile")}`, `--window-size=${w},${h}`, "--virtual-time-budget=1500", `--screenshot=${png}`, `file://${page}`], { timeout: 60000 });
    if (!fs.existsSync(png)) throw new Error(`Chrome did not draw ${name}.png`);
    console.log(`docs/images/${name}.png`);
  }
} finally {
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
}
