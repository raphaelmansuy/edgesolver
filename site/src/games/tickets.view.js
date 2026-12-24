import { COLORS as C, mix } from "../js/art.js";
import { STAND_PLACES, TICKETS, room } from "./tickets.model.js";

const HUE = [C.green, C.blue, C.pink];
export const help = "Set three prices and decide whether to hire the extra stand. Each figure stands for 10 people. Too cheap and the field overflows, too dear and it stays empty.";
export const act = ({ plan, what, arg, value }) => {
  if (what === "price") return { ...plan, price: plan.price.with(arg, Number(value)) };
  if (what === "stand") return { ...plan, stand: !plan.stand };
  return undefined;
};
const spots = (n, cols, x0, y0, dx, dy) => Array.from({ length: n }, (_, k) => [x0 + (k % cols) * dx + (Math.floor(k / cols) % 2) * (dx / 2), y0 + Math.floor(k / cols) * dy]);

export function draw({ s, plan, score, locked }) {
  const seats = Math.round(s.places / 10), extra = STAND_PLACES / 10;
  const queue = [];
  score.demand.forEach((d, i) => { for (let k = Math.round(d / 10); k > 0; k--) queue.push(i); });
  queue.sort((a, b) => b - a);
  const field = spots(seats, 26, 140, 212, 28, 34);
  const stand = plan.stand ? spots(extra, 5, 895, 226, 22, 34) : [];
  const all = [...field, ...stand];
  const over = Math.max(0, queue.length - all.length);
  const dot = ([x, y], k) => { const c = queue[k]; return c === undefined ? `<circle cx="${x}" cy="${y}" r="5" fill="#fff" opacity=".45"/>` : `<g class="fan" style="--d:${(k % 9) * -0.11}s"><path d="M${x} ${y + 9}v-7" stroke="${HUE[c]}" stroke-width="13" stroke-linecap="round"/><circle cx="${x}" cy="${y - 8}" r="6.5" fill="${["#e9b48a", "#8d5a3b", "#f2cda6", "#c98a5e"][k % 4]}"/></g>`; };
  const rows = Math.ceil(seats / 26);
  const h = 262 + Math.max(rows, 5) * 34;
  return `<svg class="map field" viewBox="0 0 1040 ${h}" role="img" aria-label="${Math.round(score.crowd)} people want to come, there is room for ${room(s, plan)}">
    <rect width="1040" height="${h}" rx="22" fill="#a9e2a6"/><rect x="118" y="186" width="748" height="${rows * 34 + 22}" rx="16" fill="#93d495"/>
    <path d="M250 150 200 20h640l-50 130z" fill="${C.ink}"/><path d="M285 140 250 38h540l-35 102z" fill="${C.pink}"/><circle class="beam" cx="520" cy="90" r="38" fill="${C.sun}"/><path d="M390 150 330 40M650 150 710 40" stroke="${C.sun}" stroke-width="10" opacity=".6"/><rect x="220" y="140" width="600" height="28" rx="6" fill="${C.wood}"/><rect x="236" y="80" width="42" height="68" rx="6" fill="${mix(C.ink, "#ffffff", 0.15)}"/><rect x="762" y="80" width="42" height="68" rx="6" fill="${mix(C.ink, "#ffffff", 0.15)}"/><circle cx="257" cy="122" r="13" fill="${C.slate}"/><circle cx="783" cy="122" r="13" fill="${C.slate}"/>
    ${plan.stand ? `<g><path d="M880 206h124v190H880z" fill="${C.sun}" rx="10"/><path d="M880 206h124l14-26H866z" fill="${C.coral}"/></g>` : `<g><rect x="880" y="206" width="124" height="190" rx="12" fill="none" stroke="${C.ink}" stroke-width="3" stroke-dasharray="9 8" opacity=".5"/><text x="942" y="296" text-anchor="middle" class="place">space for</text><text x="942" y="320" text-anchor="middle" class="place">a stand</text></g>`}
    <g>${all.map(dot).join("")}</g>
    ${over ? `<g><rect x="14" y="196" width="90" height="116" rx="14" fill="#d8202f"/><text x="59" y="244" text-anchor="middle" class="big on">+${over * 10}</text><text x="59" y="270" text-anchor="middle" class="on">no room</text><text x="59" y="292" text-anchor="middle" class="on">left</text></g>` : "<g></g>"}
  </svg>
  <div class="prices">${TICKETS.map((t, i) => `<label style="--c:${HUE[i]}"><span><b>${t.name}</b><small>${Math.round(score.demand[i]).toLocaleString("en-US")} buyers</small></span><output>$${plan.price[i].toFixed(plan.price[i] % 1 ? 2 : 0)}</output><input type="range" min="${t.min}" max="${t.max}" step="1" value="${plan.price[i]}" data-input="price" data-arg="${i}" ${locked ? "disabled" : ""} aria-label="${t.name} price"></label>`).join("")}
  <button type="button" class="toggle ${plan.stand ? "on" : ""}" data-do="stand" aria-pressed="${plan.stand}" ${locked ? "disabled" : ""}><i></i><span><b>Extra stand</b><small>+${STAND_PLACES} places for $${s.stand.toLocaleString("en-US")}</small></span></button></div>`;
}
