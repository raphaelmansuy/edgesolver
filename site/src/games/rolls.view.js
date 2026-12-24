import { COLORS as C } from "../js/art.js";
import { PIECES, filled } from "./rolls.model.js";

const HUE = [C.blue, C.pink, C.green, "#e0a100"];
export const help = "Pick a product, then tap a roll to cut it there. Tap a cut piece to take it out again.";
export const ui = () => ({ piece: 0 });
export const act = ({ s, plan, ui, what, arg }) => {
  const tidy = (rolls) => { const full = rolls.filter((r) => r.length); return { rolls: [...full, []] }; };
  if (what === "piece") { ui.piece = arg; return plan; }
  if (what === "roll") {
    const rolls = plan.rolls.map((r) => [...r]);
    while (rolls.length <= arg) rolls.push([]);
    const left = PIECES[ui.piece].need - rolls.flat().filter((p) => p === ui.piece).length;
    if (left <= 0 || filled(rolls[arg]) + PIECES[ui.piece].width > s.width) return undefined;
    rolls[arg].push(ui.piece);
    if (left === 1) { const other = PIECES.findIndex((p, i) => rolls.flat().filter((x) => x === i).length < p.need); if (other >= 0) ui.piece = other; }
    return tidy(rolls);
  }
  if (what === "cut") {
    const [r, k] = String(arg).split(".").map(Number);
    ui.piece = plan.rolls[r][k];
    return tidy(plan.rolls.map((roll, i) => (i === r ? roll.filter((_, n) => n !== k) : roll)));
  }
  return undefined;
};

export function draw({ s, plan, score, locked, ui }) {
  const rolls = locked ? plan.rolls.filter((r) => r.length) : [...plan.rolls.filter((r) => r.length), []];
  return `<div class="picker" role="group" aria-label="Choose a product">${PIECES.map((p, i) => {
    const left = p.need - score.count[i];
    return `<button type="button" class="piecebtn ${ui.piece === i && !locked ? "on" : ""}" style="--c:${HUE[i]};--w:${p.width / 90}" data-do="piece" data-arg="${i}" aria-pressed="${ui.piece === i}" ${locked || left <= 0 ? "disabled" : ""}><i></i><b>${p.name}</b><small>${p.width} cm, ${left > 0 ? `${left} left` : "done"}</small></button>`;
  }).join("")}</div>
  <div class="rolls">${rolls.map((r, i) => {
    const room = s.width - filled(r);
    const fits = !locked && score.count[ui.piece] < PIECES[ui.piece].need && room >= PIECES[ui.piece].width;
    return `<div class="roll ${r.length ? "" : "fresh"}"><span class="core" aria-hidden="true"></span><div class="sheet">${r.map((p, k) => `<button type="button" class="cut pop" style="--c:${HUE[p]};width:${(PIECES[p].width * 100) / s.width}%" data-do="cut" data-arg="${i}.${k}" ${locked ? "disabled" : ""} aria-label="Remove ${PIECES[p].name} from roll ${i + 1}">${PIECES[p].width}</button>`).join("")}<button type="button" class="gap ${fits ? "fits" : ""} ${r.length ? "" : "new"}" data-do="roll" data-arg="${i}" style="width:${(Math.max(0, room) * 100) / s.width}%" ${fits ? "" : "disabled"} aria-label="${r.length ? `Roll ${i + 1}, ${room} centimetres free` : "Start a new roll"}"><span>${r.length ? (room >= 7 ? `${room}` : "") : "start a new roll"}</span></button></div></div>`;
  }).join("")}</div>
  <p class="legend"><span><i class="hatch"></i> Hatched = paper you throw away</span><span>Waste so far: <b>${(score.waste * 100).toFixed(0)}%</b></span></p>`;
}
