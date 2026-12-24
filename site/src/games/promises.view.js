import { face } from "../js/art.js";

export const help = "Tap the promises you think are fighting each other. The board tells you at once whether your suspects really clash. Accuse as few as you can.";
export const act = ({ plan, what, arg }) => (what === "card" ? { accused: plan.accused.with(arg, !plan.accused[arg]) } : undefined);

export function draw({ s, plan, score, locked }) {
  const verdict = !score.value ? ["", "Who is fighting whom?"] : score.clash ? ["clash", "Clash! These cannot all be true."] : ["calm", "No clash. These promises can live together."];
  return `<div class="corkboard ${verdict[0]}"><header><h2>${s.title}</h2><p>${s.story}</p></header><svg class="string" aria-hidden="true"><path d=""/></svg>
  <div class="notes">${s.promises.map((p, i) => `<button type="button" class="note ${plan.accused[i] ? "on" : ""}" style="--r:${((i * 37) % 5) - 2}deg" data-do="card" data-arg="${i}" aria-pressed="${plan.accused[i]}" ${locked ? "disabled" : ""}><i class="pin"></i><span class="from">${face(i, plan.accused[i] ? (score.clash ? -1 : 0) : 1)}<b>${p.who}</b></span><q>${p.text}</q></button>`).join("")}</div>
  <p class="verdict" role="status">${verdict[1]}</p></div>`;
}
/** Red string between the accused, drawn once the cards have a place on screen. */
export function after(stage) {
  const board = stage.querySelector(".corkboard"), svg = stage.querySelector(".string");
  if (!board || !svg) return;
  const base = board.getBoundingClientRect();
  svg.setAttribute("viewBox", `0 0 ${board.clientWidth} ${board.clientHeight}`);
  const pts = [...board.querySelectorAll(".note.on .pin")].map((p) => { const b = p.getBoundingClientRect(); return [b.x + b.width / 2 - base.x - board.clientLeft, b.y + b.height / 2 - base.y - board.clientTop]; });
  // Each length of string sags a little, so it is clear which cards it joins.
  svg.firstElementChild.setAttribute("d", pts.map(([x, y], i) => (i ? `Q${(x + pts[i - 1][0]) / 2} ${Math.max(y, pts[i - 1][1]) + 46} ${x} ${y}` : `M${x} ${y}`)).join(""));
}
