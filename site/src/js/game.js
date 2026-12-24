// The shared game table: board, sliders, scoreboard, solver and code panel for every puzzle.
import { solveGame } from "./engine.js";
import { morph } from "./morph.js";
import { recipe } from "./recipes.js";
import { run, warm } from "./solver.js";
import { defaults, feasible, gap, perfect, stars } from "../games/index.js";
import { award, best as bestStars } from "./stars.js";

const id = document.body.dataset.game;
const slug = document.body.dataset.slug;
const [game, view] = await Promise.all([import(`../games/${id}.model.js`), import(`../games/${id}.view.js`)]);
const $ = (sel) => document.querySelector(sel);
const stage = $("#stage"), side = $("#side"), knobBox = $("#knobs"), tabs = $("#plans");
const fmt = game.goal.format;
const calm = matchMedia("(prefers-reduced-motion: reduce)");

const state = { knobs: defaults(game), plan: null, shown: "mine", answer: null, asked: false, busy: false, error: "", extras: null, code: "model", solver: "loading", detail: "", won: false };
const ui = view.ui?.() ?? {};
let s = game.scenario(state.knobs);
state.plan = game.empty(s);
let ticket = 0;

const current = () => (state.shown === "kortral" && state.answer?.plan ? state.answer.plan : state.shown === "rule" ? game.rule(s) : state.plan);

function drawStage() {
  const plan = current();
  const locked = state.shown !== "mine";
  morph(stage, view.draw({ s, plan, score: game.score(s, plan), locked, ui }));
  stage.classList.toggle("locked", locked);
  const had = bestStars(id);
  morph($("#help"), locked ? `You are looking at ${state.shown === "rule" ? "the rule of thumb" : "Kortral’s plan"}. Choose “My plan” to play.` : `${view.help}${had ? ` <b class="had">Your best so far: ${had} of 3 stars.</b>` : ""}`);
  view.after?.(stage);
  if (calm.matches) stage.querySelectorAll("svg").forEach((x) => x.pauseAnimations?.());
}

const star = (on) => `<svg viewBox="0 0 24 24" class="${on ? "on" : ""}" aria-hidden="true"><path d="M12 1.8l3.2 6.6 7.2 1-5.2 5 1.3 7.2L12 18.2l-6.5 3.4 1.3-7.2-5.2-5 7.2-1z"/></svg>`;
const MARK = { ok: "✓", bad: "✕", todo: "○" };
const SAY = { ok: "kept", bad: "broken", todo: "not yet" };

function compare() {
  const { answer } = state;
  if (!answer?.plan) return "";
  const best = game.score(s, answer.plan).value;
  const mine = game.score(s, state.plan), thumb = game.score(s, game.rule(s));
  const lines = [["You", mine, "you"], ["Rule of thumb", thumb, "rule"], ["Kortral", { value: best, rules: [] }, "kortral"]];
  const top = Math.max(1e-9, ...lines.map(([, x]) => (feasible(x) ? x.value : 0)));
  return `<div class="versus">${lines.map(([name, x, cls]) => {
    const ok = feasible(x);
    return `<div class="vs ${cls} ${ok ? "" : "void"}"><span>${name}</span><div><i style="width:${ok ? Math.max(2, (x.value / top) * 100) : 0}%"></i></div><b>${ok ? fmt(x.value) : cls === "you" ? "not finished" : "breaks a rule"}</b></div>`;
  }).join("")}</div><p class="tiny">${game.goal.dir === "min" ? "Shorter bars are better." : "Longer bars are better."}</p>`;
}
function verdict() {
  const { answer } = state;
  if (!answer) return "";
  if (!answer.plan) return `<h3>No plan can keep every rule</h3><p>Kortral proved it. With these settings the rules contradict each other, so stop looking and loosen one. Move a slider and see when it becomes possible.</p>`;
  const best = game.score(s, answer.plan).value;
  const mine = game.score(s, state.plan);
  const proven = answer.status === "Optimal";
  if (!feasible(mine)) return `<h3>Kortral says ${fmt(best)}</h3><p>${game.insight(s, answer.plan)}</p>`;
  const n = stars(game.goal, mine.value, best), g = gap(game.goal, mine.value, best);
  const head = perfect(game.goal, mine.value, best) ? (proven ? "Perfect. Nobody can beat your plan." : "You match Kortral.") : n === 3 ? `So close it counts. The best is ${fmt(best)}.` : best && best > 0 && g < 3 ? `You are ${(g * 100).toFixed(g < 0.1 ? 1 : 0)}% away from the best` : `You: ${fmt(mine.value)}. Best: ${fmt(best)}`;
  return `<div class="stars" role="img" aria-label="${n} of 3 stars">${[1, 2, 3].map((k) => star(k <= n)).join("")}</div><h3>${head}</h3><p>${game.insight(s, answer.plan)}</p>`;
}

function drawSide() {
  const plan = current(), sc = game.score(s, plan);
  const { answer } = state;
  const whose = { mine: "Your plan", rule: "The rule of thumb", kortral: "Kortral’s plan" }[state.shown];
  const started = JSON.stringify(state.plan) !== JSON.stringify(game.empty(s));
  const legal = sc.rules.filter((r) => !r.soft).every((r) => r.state !== "bad");
  morph(side, `<div class="big ${legal ? "" : "warn"}"><span>${whose}</span><output aria-live="polite">${fmt(sc.value)}</output><small>${game.goal.label}, ${game.goal.dir === "min" ? "lower" : "higher"} is better</small></div>
    <ul class="rules">${sc.rules.map((r) => `<li class="${r.state}"><i aria-hidden="true">${MARK[r.state]}</i><span>${r.text}<span class="sr"> (${SAY[r.state]})</span></span><small>${r.note ?? ""}</small></li>`).join("")}</ul>
    <div class="row"><button type="button" class="btn go" data-ask ${state.busy || state.solver === "failed" ? "disabled" : ""}>${state.busy ? (state.solver === "loading" ? "Waking the solver…" : "Kortral is thinking…") : answer ? "Ask Kortral again" : "Ask Kortral for the best plan"}</button><button type="button" class="btn ghost" data-reset ${started ? "" : "disabled"}>Start again</button></div>
    ${state.error ? `<p class="oops" role="alert">${state.error}</p>` : state.solver === "failed" ? `<p class="oops" role="alert">The solver could not start: ${state.detail} You can still play. Reload the page to try again.</p>` : "<p hidden></p>"}
    <div class="result ${state.busy ? "stale" : ""}" aria-live="polite">${verdict()}${compare()}${answer ? `<p class="stamp-line"><b class="${answer.status === "Optimal" || !answer.plan ? "proof" : ""}">${!answer.plan ? "Proven impossible" : answer.status === "Optimal" ? "Proven best" : "Good plan, no proof"}</b> ${answer.ms !== undefined ? `Solved in ${answer.ms < 1 ? "under 1" : Math.round(answer.ms)} ms, on your device.` : "Solved on your device."}</p>` : ""}${quick()}${extras()}</div>`);
  const opts = [["mine", "My plan"], ["rule", "Rule of thumb"], ["kortral", "Kortral’s plan"]];
  morph(tabs, opts.map(([k, label]) => `<button type="button" data-show="${k}" aria-pressed="${state.shown === k}" ${k === "kortral" && !answer?.plan ? "disabled" : ""}>${label}</button>`).join(""));
}
/** The van game asks twice: a fast engine first, then an exact model. Show what each one found. */
function quick() {
  const plan = state.answer?.proof?.quickPlan;
  if (!plan || !state.answer.plan) return "";
  const a = game.score(s, plan).value, b = game.score(s, state.answer.plan).value;
  return `<p class="tiny quick">The fast routing engine found ${fmt(a)}. ${a - b > 0.05 ? `The exact model then improved it to ${fmt(b)}.` : "The exact model then proved that nothing is shorter."}</p>`;
}
function extras() {
  if (!state.extras?.items.length) return "";
  return `<div class="extras"><h4>${state.extras.title}</h4><ul>${state.extras.items.map((x) => `<li><span>${x.label}</span><b class="${x.zero ? "zero" : ""}">${x.effect}</b></li>`).join("")}</ul></div>`;
}

const esc = (t) => t.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);
export const paint = (t) => esc(t).split("\n").map((l) => (/^\s*(\\|%|#|\/\/)/.test(l) ? `<i>${l}</i>` : l)).join("\n");
function drawCode() {
  const request = game.request(s), r = recipe(slug, s, request);
  const answer = state.answer ? JSON.stringify(state.answer.result, null, 1).replace(/\n\s+(?=-?[\d\]"])/g, (m) => (m.length > 3 ? " " : m)) : "Press “Ask Kortral for the best plan” first. The raw reply will appear here.";
  const text = { model: r.file.text, js: r.js, cli: r.cli, answer }[state.code];
  $("#code").innerHTML = paint(text.length > 9000 ? `${text.slice(0, 9000)}\n… (${(text.length - 9000).toLocaleString("en-US")} more characters in the full file)` : text);
  $("#codename").textContent = { model: `${r.file.name} (${request.language})`, js: "your-page.js", cli: "terminal", answer: "answer.json" }[state.code];
  document.querySelectorAll("[data-code]").forEach((b) => b.setAttribute("aria-selected", b.dataset.code === state.code));
  $("#copy").onclick = async () => { await navigator.clipboard.writeText(text); $("#copy").textContent = "Copied"; setTimeout(() => ($("#copy").textContent = "Copy"), 1400); };
  $("#save").href = URL.createObjectURL(new Blob([r.file.text], { type: "text/plain" }));
  $("#save").download = r.file.name;
  $("#studio").href = `../../studio/#${id}?${new URLSearchParams(state.knobs)}`;
}
/** "$ per km" and "$k" wrap around the number; every other unit simply follows it. */
const amount = (v, unit) => {
  const n = v.toLocaleString("en-US");
  return unit.startsWith("$") ? `$${n}${unit[1] === " " ? "" : unit.slice(1)} <small>${unit[1] === " " ? unit.slice(2) : ""}</small>` : `${n} <small>${unit}</small>`;
};
function drawKnobs() {
  morph(knobBox, game.knobs.map((k) => `<label class="knob"><span>${k.label}</span><input type="range" min="${k.min}" max="${k.max}" step="${k.step}" value="${state.knobs[k.id]}" data-knob="${k.id}"><output>${amount(state.knobs[k.id], k.unit)}</output></label>`).join(""));
}
function celebrate() {
  if (!state.answer?.plan || state.answer.status !== "Optimal") return;
  const mine = game.score(s, state.plan);
  if (!feasible(mine)) return;
  const n = stars(game.goal, mine.value, game.score(s, state.answer.plan).value);
  award(id, n);
  if (n === 3 && !state.won && !calm.matches) {
    const burst = document.createElement("div");
    burst.className = "confetti";
    burst.innerHTML = Array.from({ length: 44 }, (_, i) => `<i style="--x:${(i * 53) % 100}%;--c:${["#ff6a4d", "#ffc629", "#2f6bf0", "#12a07c", "#ec4f93"][i % 5]};--t:${(i % 9) * 0.07}s;--r:${(i * 97) % 360}deg"></i>`).join("");
    stage.parentElement.append(burst);
    setTimeout(() => burst.remove(), 2800);
  }
  state.won = n === 3;
}
function draw() { drawKnobs(); drawStage(); drawSide(); drawCode(); }

async function followUp(mark) {
  const { plan } = state.answer;
  const base = game.score(s, plan).value;
  let out = null;
  if (game.repair) {
    const items = [];
    for (const [i, on] of plan.accused.entries()) {
      if (!on) continue;
      const p = s.promises[i], give = (await run(game.repair(s, i))).objective;
      items.push({ label: `Ask ${p.who} to give way`, effect: `${p.op === ">=" ? "accept" : "allow"} ${Math.ceil(give - 1e-6).toLocaleString("en-US")} ${p.op === ">=" ? "fewer" : "more"} ${p.unit}` });
    }
    out = { title: "Any one of these would fix it", items };
  } else if (game.extras) {
    const items = [];
    for (const x of game.extras(s)) {
      const a = await solveGame(game, x.scenario, run);
      const d = a.plan ? game.score(x.scenario, a.plan).value - base : 0;
      items.push({ label: x.label, effect: Math.abs(d) < 0.5 ? "worth nothing" : `worth ${fmt(Math.abs(d))}`, zero: Math.abs(d) < 0.5 });
    }
    out = { title: "What would help most?", items };
  }
  if (mark === ticket && out) { state.extras = out; drawSide(); }
}
async function ask(show = true) {
  const mark = ++ticket;
  state.busy = true;
  state.asked = true;
  state.error = "";
  drawSide();
  try {
    const answer = await solveGame(game, s, run);
    if (mark !== ticket) return;
    state.answer = answer;
    state.extras = null;
    if (!answer.plan && state.shown === "kortral") state.shown = "mine";
    if (answer.plan && show && !feasible(game.score(s, state.plan))) state.shown = "kortral";
    state.busy = false;
    draw();
    celebrate();
    if (answer.plan) await followUp(mark);
  } catch (e) {
    if (mark !== ticket) return;
    state.busy = false;
    state.error = `Kortral could not answer: ${e.message}`;
    drawSide();
  }
}
let timer = 0;
/** A slider moved. Once Kortral has been asked, it re-plans live; the old answer stays up until the new one lands. */
function turn(knob, value) {
  state.knobs = { ...state.knobs, [knob]: Number(value) };
  s = game.scenario(state.knobs);
  ticket++;
  clearTimeout(timer);
  Object.assign(state, { won: false, busy: false, extras: null, error: "" });
  if (game.freshStart) Object.assign(state, { plan: game.empty(s), answer: null, asked: false, shown: "mine" });
  if (state.asked) {
    state.busy = true;
    timer = setTimeout(() => ask(false), 90);
  }
  draw();
}

function tap(target) {
  const el = target.closest("[data-do]");
  if (!el || el.disabled) return;
  if (state.shown !== "mine") return;
  const arg = /^\d+$/.test(el.dataset.arg ?? "") ? Number(el.dataset.arg) : el.dataset.arg;
  move({ what: el.dataset.do, arg });
}
function move(m) {
  const next = view.act({ s, plan: state.plan, ui, ...m });
  if (!next) return;
  state.plan = next;
  drawStage();
  drawSide();
  celebrate();
}
stage.addEventListener("click", (e) => tap(e.target));
stage.addEventListener("keydown", (e) => { if ((e.key === "Enter" || e.key === " ") && e.target.getAttribute("role") === "button") { e.preventDefault(); tap(e.target); } });
stage.addEventListener("input", (e) => { if (e.target.dataset.input && state.shown === "mine") move({ what: e.target.dataset.input, arg: Number(e.target.dataset.arg), value: e.target.value }); });
knobBox.addEventListener("input", (e) => turn(e.target.dataset.knob, e.target.value));
side.addEventListener("click", (e) => {
  if (e.target.closest("[data-ask]")) ask();
  if (e.target.closest("[data-reset]")) { state.plan = game.empty(s); state.shown = "mine"; state.won = false; draw(); }
});
tabs.addEventListener("click", (e) => { const b = e.target.closest("[data-show]"); if (b && !b.disabled) { state.shown = b.dataset.show; draw(); } });
document.querySelectorAll("[data-code]").forEach((b) => b.addEventListener("click", () => { state.code = b.dataset.code; drawCode(); }));
addEventListener("resize", () => view.after?.(stage));
matchMedia("(max-width: 640px)").addEventListener("change", drawStage);
document.fonts?.ready.then(() => view.after?.(stage));

warm((what, detail) => { state.solver = what; state.detail = what === "failed" ? detail : ""; drawSide(); });
draw();
