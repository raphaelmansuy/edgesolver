import { defaults } from "../games/index.js";
import { JOINER } from "./joiner.js";
import { run, stop, warm } from "./solver.js";

const $ = (s) => document.querySelector(s);
const editor = $("#editor"), format = $("#format"), example = $("#example"), out = $("#out"), go = $("#run"), halt = $("#halt");
const PLAIN = {
  Optimal: ["Proven best", "No plan that keeps your rules can beat this one."],
  Feasible: ["Good, not proven", "This plan keeps every rule. Kortral ran out of time, or used a method that cannot prove nothing better exists."],
  Infeasible: ["Impossible", "Your rules contradict each other. No plan can satisfy them all."],
  Unbounded: ["No limit", "The goal can grow forever. A rule or an upper limit is probably missing."],
  Unknown: ["No answer yet", "Time ran out before Kortral found a plan. Give it longer or simplify the model."],
};
const esc = (t) => String(t).replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);
const num = (x) => (typeof x === "number" ? Number(x.toFixed(4)).toLocaleString("en-US", { maximumFractionDigits: 4 }) : esc(JSON.stringify(x)));

async function load(id, knobs = {}) {
  if (id === "joiner") { editor.value = JOINER; format.value = "lp"; example.value = id; return; }
  const game = await import(`../games/${id}.model.js`);
  const base = defaults(game);
  for (const k of Object.keys(base)) if (knobs[k] !== undefined && Number.isFinite(Number(knobs[k]))) base[k] = Math.min(game.knobs.find((x) => x.id === k).max, Math.max(game.knobs.find((x) => x.id === k).min, Number(knobs[k])));
  const request = game.request(game.scenario(base));
  editor.value = request.source;
  format.value = request.action;
  example.value = id;
}
function show(r) {
  const status = r.status ?? (r.verified ? "Feasible" : r.verified_minimal ? "Conflict" : "Done");
  const [head, text] = status === "NoIisFound" ? ["No conflict", "These rules can all be true together."] : status === "Conflict" ? ["Smallest conflict found", `Rules number ${r.rows.map((x) => x + 1).join(", ")} cannot all be true together. Drop any one and this conflict is gone.`] : PLAIN[status] ?? [status, ""];
  const value = r.objective ?? r.objectives?.[0] ?? r.total_distance;
  const table = r.decisions ?? r.values ?? (r.routes && Object.fromEntries(r.routes.map((x, i) => [`van ${i + 1}`, x.join(" → ")])));
  const all = table ? (Array.isArray(table) ? table.map((v, i) => [`#${i + 1}`, v]) : Object.entries(table)) : [];
  const used = all.filter(([, v]) => typeof v !== "number" || Math.abs(v) > 1e-9);
  out.innerHTML = `<div class="answer s-${esc(status)}"><h2>${esc(head)}</h2><p>${esc(text)}</p></div>
    <dl class="figures">${value !== undefined && value !== null ? `<div><dt>Score</dt><dd>${num(value)}</dd></div>` : ""}${r.dual_bound !== undefined && r.dual_bound !== null ? `<div><dt>Nothing can beat</dt><dd>${num(r.dual_bound)}</dd></div>` : ""}<div><dt>Time</dt><dd>${r.wall_ms === undefined ? "instant" : `${r.wall_ms < 1 ? "<1" : Math.round(r.wall_ms)} ms`}</dd></div></dl>
    ${used.length ? `<h3>Decisions that are not zero <small>${used.length} of ${all.length}</small></h3><div class="scroll short"><table class="plain"><tbody>${used.slice(0, 400).map(([k, v]) => `<tr><th scope="row">${esc(k)}</th><td>${typeof v === "string" ? esc(v) : num(v)}</td></tr>`).join("")}</tbody></table></div>` : ""}
    <details><summary>Full reply (JSON)</summary><pre class="code"><code>${esc(JSON.stringify(r, null, 2)).slice(0, 60000)}</code></pre></details>`;
}
async function solve() {
  go.disabled = true;
  halt.hidden = false;
  out.innerHTML = `<p class="wait">Kortral is working on it…</p>`;
  try {
    const ms = Math.min(120, Math.max(0.05, Number($("#seconds").value) || 5)) * 1000;
    show(await run({ action: format.value, source: editor.value, timeLimitMs: ms }));
  } catch (e) {
    out.innerHTML = e.message === "Stopped." ? `<p class="wait">Stopped.</p>` : `<div class="answer s-Infeasible"><h2>Kortral could not read this</h2><p>${esc(e.message)}</p><p>Check that the format matches the text, then look near the spot the message mentions.</p></div>`;
  } finally {
    go.disabled = false;
    halt.hidden = true;
  }
}
go.addEventListener("click", solve);
halt.addEventListener("click", () => { stop(); warm(); });
example.addEventListener("change", () => load(example.value));
editor.addEventListener("keydown", (e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); solve(); } });
const EXT = { lp: "lp", mps: "mps", hxm: "hxm", fzn: "fzn", nl: "nl" };
async function open(file) {
  if (!file) return;
  editor.value = await file.text();
  const ext = file.name.split(".").pop().toLowerCase();
  format.value = EXT[ext] ?? (/"coords"/.test(editor.value) ? "vrp-json" : "json-model");
}
$("#file").addEventListener("change", (e) => open(e.target.files[0]));
editor.addEventListener("dragover", (e) => e.preventDefault());
editor.addEventListener("drop", (e) => { if (e.dataTransfer.files.length) { e.preventDefault(); open(e.dataTransfer.files[0]); } });

warm((what, detail) => { $("#ready").textContent = what === "ready" ? `Kortral ${detail.version} is ready, running on your device` : `The solver could not start: ${detail}`; });
const [id, query] = location.hash.slice(1).split("?");
await load([...example.options].some((o) => o.value === id) ? id : "joiner", Object.fromEntries(new URLSearchParams(query)));
