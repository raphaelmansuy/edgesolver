import { face } from "../js/art.js";
import { DAY, DAYS, NIGHT, OFF, TEAM, grumble } from "./rota.model.js";

export const help = "Tap a square to switch it between off, day shift and night shift. The small marks show what people asked for.";
export const act = ({ plan, what, arg }) => {
  if (what !== "cell") return undefined;
  const [p, d] = String(arg).split(".").map(Number);
  return { grid: plan.grid.with(p, plan.grid[p].with(d, (plan.grid[p][d] + 1) % 3)) };
};
const SUN = `<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="5" fill="#fff"/><path d="M12 1.5v3.5M12 19v3.5M1.5 12H5M19 12h3.5M4.600 4.600l2.400 2.400M17 17l2.400 2.400M19.400 4.600 17 7M7 17l-2.400 2.4" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/></svg>`;
const MOON = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z" fill="#fff"/></svg>`;
const NAMES = { [OFF]: "off", [DAY]: "day shift", [NIGHT]: "night shift" };

export function draw({ s, plan, locked }) {
  const g = plan.grid;
  const count = (d, k) => g.filter((r) => r[d] === k).length;
  return `<div class="scroll" tabindex="0" role="group" aria-label="The rota, scroll sideways to see the whole week"><table class="rota"><thead><tr><th><span class="sr">Nurse</span></th>${DAYS.map((d) => `<th scope="col">${d}</th>`).join("")}<th scope="col">Shifts</th></tr></thead><tbody>${TEAM.map((t, p) => {
    const sad = g[p].reduce((n, x, d) => n + grumble(p, d, x), 0);
    const n = g[p].filter(Boolean).length;
    return `<tr><th scope="row"><span class="who">${face(p, sad === 0 ? 1 : sad > 3 ? -1 : 0)}<span>${t.name}${sad ? `<small>−${sad}</small>` : "<small class=\"glad\">happy</small>"}</span></span></th>${DAYS.map((day, d) => {
      const x = g[p][d], wish = t.wishes.find((w) => w[0] === d), hurt = grumble(p, d, x), tired = d > 0 && x === DAY && g[p][d - 1] === NIGHT;
      return `<td><button type="button" class="cell k${x} ${hurt ? "hurt" : ""} ${tired ? "tired" : ""}" data-do="cell" data-arg="${p}.${d}" ${locked ? "disabled" : ""} aria-label="${t.name}, ${day}: ${NAMES[x]}${wish ? `. Asked for ${wish[1] === "off" ? "the day off" : "no night shift"}, ${wish[2]} points` : ""}">${x === DAY ? SUN : x === NIGHT ? MOON : "<span></span>"}${wish ? `<em class="${wish[1]}">${wish[1] === "off" ? "off please" : "no night"}</em>` : ""}</button></td>`;
    }).join("")}<td class="n ${n > s.most ? "bad" : ""}">${n}<small>/${s.most}</small></td></tr>`;
  }).join("")}</tbody><tfoot><tr><th scope="row">Day team</th>${DAYS.map((_, d) => `<td class="${count(d, DAY) < s.cover ? "low" : "full"}">${count(d, DAY)}/${s.cover}</td>`).join("")}<td></td></tr><tr><th scope="row">Night team</th>${DAYS.map((_, d) => `<td class="${count(d, NIGHT) < 1 ? "low" : "full"}">${count(d, NIGHT)}/1</td>`).join("")}<td></td></tr></tfoot></table></div>`;
}
