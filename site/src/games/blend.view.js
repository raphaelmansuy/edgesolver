import { COLORS as C } from "../js/art.js";
import { amount, shares } from "./blend.model.js";

const HUE = ["#ffc629", "#c98a4b", "#5fb36a", "#6f86c9", "#9a5f2e", "#ffe3a8", "#ffffff"];
export const help = "Slide to pour. Only the proportions matter, so the mix always adds up to 100%. Make the dog happy for the least money.";
export const act = ({ plan, what, arg, value }) => (what === "pour" ? { scoops: plan.scoops.with(arg, Number(value)) } : undefined);
// Kibble positions: a fixed heap, so pieces only change colour as you pour.
const HEAP = Array.from({ length: 100 }, (_, k) => {
  const row = Math.floor(k / 14), n = 14 - row, i = k % 14;
  return [60 + row * 7 + (i % Math.max(1, n + 1)) * 14.2 + (row % 2) * 5, 138 - row * 11 + ((k * 7) % 5) - 2];
});
const SCALE = { protein: 40, fat: 20, fibre: 10, calcium: 3 };

export function draw({ s, plan, score, locked }) {
  const w = shares(plan);
  const any = plan.scoops.some(Boolean);
  const happy = any && score.rules.every((r) => r.state === "ok");
  const kib = [];
  w.forEach((x, i) => { for (let n = Math.round(x * 100); n > 0; n--) kib.push(i); });
  const mixed = HEAP.map((_, k) => kib[(k * 37) % 100]);
  return `<div class="kitchen"><div class="bowlside"><svg viewBox="0 0 366 240" class="bowl ${happy ? "happy" : ""}" role="img" aria-label="${happy ? "The dog likes this recipe" : any ? "The dog is not sure about this recipe" : "Empty bowl"}">
    <rect y="196" width="366" height="44" rx="14" fill="#ffe3b0"/>
    <g>${any ? HEAP.map(([x, y], k) => `<circle cx="${x}" cy="${y}" r="7.5" fill="${HUE[mixed[k] ?? 0]}" stroke="${C.ink}" stroke-opacity=".18" stroke-width="1.5"/>`).join("") : ""}</g>
    <path d="M40 132h230l-22 72q-3 9-12 9H74q-9 0-12-9z" fill="${C.blue}"/><path d="M155 132h115l-22 72q-3 9-12 9h-81z" fill="${C.ink}" opacity=".16"/><rect x="32" y="126" width="246" height="16" rx="8" fill="#6f9bff"/>
    <g fill="#fff" transform="translate(155 178)"><rect x="-17" y="-6" width="34" height="12" rx="5"/><circle cx="-18" cy="-6" r="7"/><circle cx="-18" cy="6" r="7"/><circle cx="18" cy="-6" r="7"/><circle cx="18" cy="6" r="7"/></g>
    <g transform="translate(303 66)"><path class="wag" d="M34 92q26-6 22-32" stroke="#a9693a" stroke-width="10" fill="none" stroke-linecap="round"/><path d="M-22 132V84q0-26 28-26t30 26v48z" fill="#c98a4b"/><path d="M-6 132V98M20 132V98" stroke="#a9693a" stroke-width="3"/><circle cx="0" cy="34" r="33" fill="#c98a4b"/><path d="M-26 12q-20 4-15 40 14 2 19-22zM24 10q22 4 17 42-14 2-19-22z" fill="#7d4a26"/><ellipse cx="-4" cy="48" rx="18" ry="13" fill="#f0d0a6"/><ellipse cx="-6" cy="41" rx="6.5" ry="4.5" fill="${C.ink}"/><circle cx="-14" cy="27" r="3.6" fill="${C.ink}"/><circle cx="9" cy="27" r="3.6" fill="${C.ink}"/>${happy ? `<path d="M-14 51q8 8 17 0" stroke="${C.ink}" stroke-width="2.5" fill="none" stroke-linecap="round"/><path d="M-9 54q4 15 9 0z" fill="${C.pink}"/>` : `<path d="M-13 56q7-6 15 0" stroke="${C.ink}" stroke-width="2.5" fill="none" stroke-linecap="round"/>`}<rect x="-24" y="62" width="52" height="8" rx="4" fill="${C.coral}"/></g></svg>
    <div class="nutri">${s.limits.map((l) => {
      const a = any ? amount(s, plan, l.id) : 0, max = SCALE[l.id];
      const lo = ((l.min ?? 0) / max) * 100, hi = (Math.min(l.max ?? max, max) / max) * 100;
      const ok = any && a >= (l.min ?? 0) - 1e-6 && a <= (l.max ?? 1e9) + 1e-6;
      return `<div class="gauge ${any ? (ok ? "ok" : "bad") : ""}"><span>${l.name}</span><div><i class="band" style="left:${lo}%;width:${hi - lo}%"></i><i class="needle" style="left:${Math.min(100, (a / max) * 100)}%"></i></div><b>${a.toFixed(1)}%</b></div>`;
    }).join("")}</div></div>
  <div class="scoops">${s.foods.map((f, i) => `<label style="--c:${HUE[i]}"><span><i></i><b>${f.name}</b><small>$${f.price.toLocaleString("en-US")} a tonne</small></span><input type="range" min="0" max="100" step="0.5" value="${plan.scoops[i]}" data-input="pour" data-arg="${i}" ${locked ? "disabled" : ""}><output>${(w[i] * 100).toFixed(1)}%</output></label>`).join("")}</div></div>`;
}
