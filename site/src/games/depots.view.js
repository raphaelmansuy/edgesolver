import { COLORS as C } from "../js/art.js";
import { driving, serve } from "./depots.model.js";

const HUES = [C.blue, C.coral, "#8c6bd8", C.green, C.pink, "#d98a00", "#0b93b8"];
export const help = "Tap a site to open or close a depot. Every town is then served from its nearest open depot.";
export const act = ({ plan, what, arg }) => (what === "site" ? { open: plan.open.with(arg, !plan.open[arg]) } : undefined);
/** On a phone the map is drawn upright: swap across and down. */
const upright = () => matchMedia("(max-width: 640px)").matches;
const place = (tall) => ({ x, y }) => (tall ? [y * 10 + 14, x * 10] : [x * 10, y * 10 + 14]);

export function draw({ s, plan, locked }) {
  const tall = upright(), px = place(tall);
  const by = serve(s, plan.open);
  const roads = by.map((d, t) => {
    if (d < 0) return "<g></g>";
    const [a, b] = px(s.towns[t]), [c, e] = px(s.sites[d]);
    const bad = s.km[t][d] > s.reach;
    return `<g><path d="M${a} ${b}L${c} ${e}" stroke="#fff" stroke-width="${8 + s.towns[t].trips / 6}" stroke-linecap="round" opacity=".7"/><path d="M${a} ${b}L${c} ${e}" stroke="${bad ? "#d8202f" : HUES[d]}" stroke-width="${2 + s.towns[t].trips / 7}" stroke-linecap="round" ${bad ? 'stroke-dasharray="4 14"' : ""}/></g>`;
  }).join("");
  const towns = s.towns.map((t, i) => {
    const [x, y] = px(t), r = 13 + t.trips / 4, d = by[i];
    return `<g transform="translate(${x} ${y})"><circle r="${r}" fill="${d < 0 ? "#fff" : HUES[d]}" stroke="#fff" stroke-width="4"/><text y="7" text-anchor="middle" class="on" fill="${d < 0 ? C.ink : "#fff"}">${t.trips}</text><text class="place" y="${r + 21}" text-anchor="middle">${t.name}</text></g>`;
  }).join("");
  const sites = s.sites.map((d, i) => {
    const [x, y] = px(d), on = plan.open[i];
    const bill = by.reduce((n, k, t) => n + (k === i ? driving(s, t, i) : 0), 0);
    return `<g class="tap" ${locked ? "" : 'role="button" tabindex="0"'} data-do="site" data-arg="${i}" aria-pressed="${on}" aria-label="${d.name}, rent $${d.rent} a month, ${on ? "open" : "closed"}" transform="translate(${x} ${y})">${on ? `<circle r="${s.reach * 10}" fill="${HUES[i]}" opacity=".07"/>` : "<g></g>"}<rect x="-62" y="-46" width="124" height="96" rx="14" fill="${on ? HUES[i] : "#fff"}" ${on ? 'stroke="#fff" stroke-width="5"' : `stroke="${C.ink}" stroke-width="3" stroke-dasharray="8 7"`}/><g transform="translate(0 -18)" fill="${on ? "#fff" : "#a9b4d6"}"><path d="M-30-4-10-17v13L10-17v13L30-17v29h-60z"/></g><text y="20" text-anchor="middle" class="site-name" fill="${on ? "#fff" : C.ink}">${d.name}</text><text y="40" text-anchor="middle" class="site-rent" fill="${on ? "#fff" : C.ink}">$${(d.rent / 1000).toFixed(1)}k rent</text>${on && bill ? `<g transform="translate(0 66)"><rect x="-58" y="-14" width="116" height="28" rx="9" fill="${C.ink}"/><text y="7" text-anchor="middle" class="site-rent" fill="#fff">+$${(bill / 1000).toFixed(1)}k fuel</text></g>` : "<g></g>"}</g>`;
  }).join("");
  return `<svg viewBox="${tall ? "-20 -40 800 1080" : "-40 -20 1080 800"}" class="map" role="group" aria-label="Region map with depot sites and towns">
    <g transform="${tall ? "matrix(0 1 1 0 0 0)" : ""}"><rect x="-40" y="-20" width="1080" height="800" fill="#a9e2a6"/><path d="M-40 640C120 560 200 700 380 690s240-50 420 10 180 40 240 20v60H-40z" fill="#7ccbf2"/><path d="M-40 640C120 560 200 700 380 690s240-50 420 10 180 40 240 20" fill="none" stroke="#f3e3bd" stroke-width="14"/></g>
    <g fill="#7ec98c">${[[180, 520], [700, 420], [880, 240], [330, 90], [930, 90], [60, 260]].map((p) => (tall ? [p[1], p[0]] : p)).map(([x, y]) => `<path d="M${x - 60} ${y + 40}l60-86 60 86z"/><path d="M${x - 18} ${y - 20}l18-26 18 26-9 8-9-6-9 6z" fill="#fff"/>`).join("")}</g>
    ${roads}${towns}${sites}</svg>
    <p class="legend"><span><i class="dot"></i> Number in a circle = trips a month</span><span><i class="dash"></i> Red dashes = too far away</span></p>`;
}
