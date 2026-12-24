import { COLORS as C, mix } from "../js/art.js";
import { routeLoad } from "./routes.model.js";

export const VANS = [C.coral, C.blue, C.green, C.pink, "#f0a400"];
export const help = "Pick a van, then tap the customers in the order it should visit them. Tap a stop again to take it off the route.";
export const ui = () => ({ van: 0 });
/** On a phone the map is drawn upright: swap across and down. */
const upright = () => matchMedia("(max-width: 640px)").matches;
const place = (tall) => ([x, y]) => (tall ? [y * 10 + 14, x * 10] : [x * 10, y * 10 + 14]);

export function act({ s, plan, ui, what, arg }) {
  if (what === "van") { ui.van = arg; return plan; }
  if (what === "clear") return { routes: plan.routes.with(ui.van, []) };
  if (what !== "stop") return undefined;
  const had = plan.routes[ui.van].includes(arg);
  const routes = plan.routes.map((r) => r.filter((i) => i !== arg));
  if (!had) routes[ui.van] = [...routes[ui.van], arg];
  else if (!s.coords[arg]) return undefined;
  return { routes };
}

const topVan = (c) => `<g transform="translate(-19 -11)"><rect width="38" height="22" rx="5" fill="${c}"/><rect x="26" y="2.5" width="7" height="17" rx="2.5" fill="#cdeefc"/><rect x="3" y="4" width="19" height="14" rx="2" fill="#fff" opacity=".35"/></g>`;
const house = (c) => `<path d="M-19-2 0-19 19-2z" fill="${c}"/><rect x="-14" y="-3" width="28" height="18" rx="2" fill="#fff"/><rect x="-4" y="3" width="8" height="12" rx="1.5" fill="${mix(c, C.ink, 0.35)}"/>`;

export function draw({ s, plan, locked, ui }) {
  const tall = upright(), px = place(tall);
  const owner = (i) => plan.routes.findIndex((r) => r.includes(i));
  const lines = plan.routes.map((r, v) => {
    if (!r.length) return "<g></g>";
    const pts = [0, ...r, 0].map((i) => px(s.coords[i]));
    const d = `M${pts.map((p) => p.join(" ")).join("L")}`;
    const long = r.length * 1.6 + 2.5;
    return `<g><path d="${d}" fill="none" stroke="#fff" stroke-width="13" stroke-linejoin="round" opacity=".85"/><path d="${d}" fill="none" stroke="${VANS[v]}" stroke-width="7" stroke-linejoin="round" class="${!locked && v === ui.van ? "active-route" : ""}"/><g class="motion">${topVan(VANS[v])}<animateMotion dur="${long}s" repeatCount="indefinite" rotate="auto" path="${d}"/></g></g>`;
  }).join("");
  const stops = s.coords.slice(1).map((c, k) => {
    const i = k + 1, v = owner(i), [x, y] = px(c);
    const nth = v < 0 ? "" : `, van ${v + 1}, visit ${plan.routes[v].indexOf(i) + 1}`;
    return `<g class="tap" ${locked ? "" : 'role="button" tabindex="0"'} data-do="stop" data-arg="${i}" aria-label="${s.names[i]}, ${s.demands[k]} crates${nth}" transform="translate(${x} ${y})"><circle r="46" fill="transparent"/><circle class="ring" r="33" fill="${v < 0 ? "#fff" : VANS[v]}" opacity="${v < 0 ? 0.75 : 0.3}"/>${house(v < 0 ? C.slate : VANS[v])}<g transform="translate(23 -19)"><rect x="-14" y="-14" width="28" height="28" rx="7" fill="${C.wood}" stroke="#fff" stroke-width="2.5"/><text y="7" text-anchor="middle" class="on">${s.demands[k]}</text></g><text class="place" y="41" text-anchor="middle">${s.names[i]}</text></g>`;
  }).join("");
  const [dx, dy] = px(s.coords[0]);
  return `<div class="picker vans" role="group" aria-label="Choose a van">${plan.routes.map((r, v) => {
    const load = routeLoad(s, r);
    return `<button type="button" class="van ${v === ui.van && !locked ? "on" : ""} ${load > s.capacity ? "bad" : ""}" style="--c:${VANS[v]}" data-do="van" data-arg="${v}" aria-pressed="${v === ui.van}" ${locked ? "disabled" : ""}><b>Van ${v + 1}</b><span class="meter"><i style="width:${Math.min(100, (load / s.capacity) * 100)}%"></i></span><small>${load} of ${s.capacity} crates</small></button>`;
  }).join("")}</div>
  <svg viewBox="${tall ? "0 0 720 1000" : "0 0 1000 720"}" class="map" role="group" aria-label="Delivery map">
    <g transform="${tall ? "matrix(0 1 1 0 0 0)" : ""}"><rect width="1000" height="720" fill="#a9e2a6"/>
    <path d="M-10 250C160 210 210 330 330 300S480 190 610 235s160 150 410 70v95c-240 70-290-60-420-105s-160 95-280 110S130 330-10 350z" fill="#7ccbf2"/>
    <g fill="#8fd694">${[[70, 640, 90], [620, 90, 80], [930, 660, 110], [250, 200, 60], [780, 520, 80]].map(([x, y, r]) => `<circle cx="${x}" cy="${y}" r="${r}"/>`).join("")}</g>
    <g>${[[60, 80], [95, 100], [560, 130], [600, 70], [955, 330], [930, 300], [320, 690], [560, 690], [480, 520], [520, 545], [25, 540], [740, 690], [250, 330], [620, 420]].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="17" fill="#3fae69"/><circle cx="${x - 5}" cy="${y - 5}" r="9" fill="#78cf90"/>`).join("")}</g>
    <g fill="none" stroke="#fff" stroke-width="16" opacity=".55" stroke-linecap="round"><path d="M0 170H1000M500 0V720M0 560C300 600 700 520 1000 600M200 0C240 240 160 480 230 720M860 0C820 200 900 500 850 720"/></g></g>
    ${lines}
    <g transform="translate(${dx} ${dy})"><circle r="52" fill="${C.sun}" opacity=".5"/><path d="M-34-6 0-32 34-6v32h-68z" fill="${C.ink}"/><path d="M-24 26V4h48v22" fill="${C.sun}"/><path d="M-24 11h48M-24 18h48" stroke="${C.ink}" stroke-width="2"/><text class="place" y="46" text-anchor="middle">Depot</text></g>
    ${stops}
  </svg>`;
}
