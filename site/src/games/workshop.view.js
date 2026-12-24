import { COLORS as C } from "../js/art.js";
import { RESOURCES, TOYS, used } from "./workshop.model.js";

const INK = C.ink;
export const TOY_ART = {
  trains: `<rect x="6" y="24" width="24" height="16" rx="4" fill="${C.coral}"/><rect x="28" y="14" width="16" height="26" rx="4" fill="${C.blue}"/><rect x="32" y="18" width="8" height="8" rx="1.5" fill="#fff3d9"/><rect x="11" y="14" width="7" height="11" rx="2" fill="${INK}"/><circle cx="14" cy="42" r="5.5" fill="${C.sun}" stroke="${INK}" stroke-width="2.5"/><circle cx="27" cy="42" r="5.5" fill="${C.sun}" stroke="${INK}" stroke-width="2.5"/><circle cx="39" cy="42" r="5.5" fill="${C.sun}" stroke="${INK}" stroke-width="2.5"/>`,
  robots: `<path d="M25 4v7" stroke="${INK}" stroke-width="2.5"/><circle cx="25" cy="4" r="3" fill="${C.coral}"/><rect x="13" y="10" width="24" height="16" rx="5" fill="${C.green}"/><circle cx="20" cy="18" r="3" fill="#fff"/><circle cx="30" cy="18" r="3" fill="#fff"/><rect x="15" y="28" width="20" height="13" rx="4" fill="${C.sun}"/><path d="M12 31v7M38 31v7M20 41v6M30 41v6" stroke="${INK}" stroke-width="4" stroke-linecap="round"/>`,
  houses: `<path d="M5 24 25 6l20 18z" fill="${C.pink}"/><rect x="10" y="24" width="30" height="22" fill="#fff3d9"/><rect x="21" y="32" width="8" height="14" rx="1" fill="${C.blue}"/><rect x="13" y="28" width="6" height="6" fill="#7ccbf2"/><rect x="31" y="28" width="6" height="6" fill="#7ccbf2"/>`,
  kites: `<path d="M26 4 42 20 24 38 10 18z" fill="${C.sun}"/><path d="M26 4 24 38 10 18z" fill="${C.coral}"/><path d="M24 38q-8 4-3 8t-6 4" fill="none" stroke="${C.blue}" stroke-width="2.5" stroke-linecap="round"/>`,
};
const icon = (id) => `<svg viewBox="0 0 50 50" aria-hidden="true">${TOY_ART[id]}</svg>`;
export const help = "Use + and − to choose how many of each toy to make. Watch the three stores: when one is empty, you are stuck.";
export const act = ({ plan, what, arg, value }) => {
  if (what === "more" || what === "less") return { make: plan.make.with(arg, Math.max(0, Math.min(TOYS[arg].max, plan.make[arg] + (what === "more" ? 1 : -1)))) };
  if (what === "set") return { make: plan.make.with(arg, Number(value)) };
  return undefined;
};
const TINT = { wood: C.wood, paint: C.pink, hours: C.blue };

export function draw({ s, plan, locked }) {
  const off = locked ? "disabled" : "";
  return `<div class="tanks">${RESOURCES.map((r) => {
    const u = used(plan, r.id), left = s.stock[r.id] - u;
    return `<div class="tank ${left < 0 ? "bad" : ""}" style="--c:${TINT[r.id]}"><div class="glass"><i style="height:${Math.max(0, Math.min(100, (left / s.stock[r.id]) * 100))}%"></i></div><p><b>${r.name}</b><span>${left < 0 ? `${-left} ${r.unit} short` : `${left} of ${s.stock[r.id]} ${r.unit} left`}</span></p></div>`;
  }).join("")}</div>
  <div class="toys">${TOYS.map((t, i) => `<div class="toy"><div class="shelf" aria-hidden="true">${Array.from({ length: Math.min(plan.make[i], 40) }, (_, k) => `<span style="--k:${k}">${icon(t.id)}</span>`).join("") || `<em>none yet</em>`}</div>
    <div class="toyhead">${icon(t.id)}<div><b>${t.name}</b><strong>$${t.profit} profit</strong></div></div>
    <p class="needs">${t.wood} planks, ${t.paint} tins, ${t.hours} hours</p>
    <div class="stepper"><button type="button" data-do="less" data-arg="${i}" aria-label="One ${t.name.toLowerCase()} fewer" ${off}>−</button><output>${plan.make[i]}</output><button type="button" data-do="more" data-arg="${i}" aria-label="One ${t.name.toLowerCase()} more" ${off}>+</button></div>
    <input type="range" min="0" max="${t.max}" value="${plan.make[i]}" data-input="set" data-arg="${i}" aria-label="How many: ${t.name}" ${off}><small>Shops will buy up to ${t.max}</small></div>`).join("")}</div>`;
}
