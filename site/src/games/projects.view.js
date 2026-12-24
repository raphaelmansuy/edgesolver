import { COLORS as C } from "../js/art.js";
import { PROJECTS, sum } from "./projects.model.js";

const I = C.ink;
const ICON = {
  platform: `<rect x="6" y="10" width="36" height="24" rx="4" fill="${C.blue}"/><path d="M6 17h36" stroke="#fff" stroke-width="2"/><circle cx="11" cy="13.5" r="1.4" fill="#fff"/><path d="M18 40h12M24 34v6" stroke="${I}" stroke-width="3" stroke-linecap="round"/>`,
  app: `<rect x="14" y="5" width="20" height="38" rx="5" fill="${I}"/><rect x="17" y="10" width="14" height="25" rx="1.5" fill="${C.sun}"/><circle cx="24" cy="39" r="1.8" fill="#fff"/>`,
  robot: `<rect x="6" y="36" width="20" height="7" rx="2" fill="${I}"/><path d="M16 36V22l14-9 8 11" fill="none" stroke="${C.coral}" stroke-width="5" stroke-linejoin="round" stroke-linecap="round"/><path d="M34 25v7M42 25v7M34 25h8" stroke="${I}" stroke-width="3" stroke-linecap="round" fill="none"/><circle cx="16" cy="22" r="4" fill="${C.sun}"/>`,
  solar: `<circle cx="37" cy="10" r="6" fill="${C.sun}"/><path d="M10 18h26l5 20H5z" fill="${C.blue}"/><path d="M8 28h30M18.5 18l-2 20M27.5 18l2 20" stroke="#fff" stroke-width="2"/>`,
  store: `<rect x="8" y="20" width="32" height="22" fill="#fff3d9"/><path d="M5 20l4-11h30l4 11z" fill="${C.coral}"/><path d="M15 9l-2 11M24 9v11M33 9l2 11" stroke="#fff" stroke-width="3"/><rect x="26" y="27" width="9" height="15" fill="${C.blue}"/><rect x="12" y="26" width="10" height="9" fill="#7ccbf2"/>`,
  popup: `<path d="M6 20 24 6l18 14z" fill="${C.pink}"/><path d="M9 20v22M39 20v22" stroke="${I}" stroke-width="3"/><rect x="9" y="29" width="30" height="7" fill="${C.sun}"/>`,
  loyalty: `<rect x="5" y="12" width="38" height="25" rx="5" fill="${C.pink}"/><path d="M24 31c-9-6-8-13-3.5-13 2 0 3 1.5 3.5 2.5.5-1 1.5-2.5 3.5-2.5 4.5 0 5.5 7-3.5 13z" fill="#fff"/>`,
  export: `<circle cx="24" cy="24" r="17" fill="#7ccbf2"/><path d="M12 14c6-1 8 4 5 8s2 8-3 9c-6-5-7-11-2-17zM27 9c8 1 12 7 13 13-5 1-6-3-9-3s-5-5-4-10zM28 28c5-1 8 2 7 6-3 4-6 5-8 5 1-4-2-9 1-11z" fill="${C.green}"/>`,
  safety: `<path d="M16 16h12v26H16z" fill="${C.coral}"/><path d="M18 16v-6h8v6M26 11h10l3 7" fill="none" stroke="${I}" stroke-width="3" stroke-linejoin="round" stroke-linecap="round"/><rect x="16" y="24" width="12" height="8" fill="#fff"/>`,
  training: `<path d="M3 19 24 9l21 10-21 10z" fill="${I}"/><path d="M12 24v10c6 5 18 5 24 0V24l-12 6z" fill="${C.green}"/><path d="M42 20v13" stroke="${C.sun}" stroke-width="3" stroke-linecap="round"/>`,
};
export const help = "Tap a card to fund or drop a project. Two purses run out: money and people.";
export const act = ({ plan, what, arg }) => (what === "card" ? { pick: plan.pick.with(arg, !plan.pick[arg]) } : undefined);

export function draw({ s, plan, locked }) {
  const gauge = (label, used, max, c, fmt) => `<div class="purse ${used > max ? "bad" : ""}" style="--c:${c}"><p><b>${label}</b><span>${fmt(used)} of ${fmt(max)}</span></p><div><i style="width:${Math.min(100, (used / max) * 100)}%"></i></div></div>`;
  return `<div class="purses">${gauge("Money", sum(plan, "cost"), s.budget, C.green, (v) => `$${v.toLocaleString("en-US")}k`)}${gauge("People", sum(plan, "people"), s.people, C.blue, (v) => `${v}`)}</div>
  <div class="cards">${PROJECTS.map((p, i) => {
    const on = plan.pick[i];
    const note = p.must ? "Required by law" : p.needs !== undefined ? `Needs: ${PROJECTS[p.needs].name.toLowerCase()}` : p.not !== undefined ? `Not with: ${PROJECTS[p.not].name.toLowerCase()}` : "";
    const bad = on && ((p.needs !== undefined && !plan.pick[p.needs]) || (p.not !== undefined && plan.pick[p.not]));
    return `<button type="button" class="project ${on ? "on" : ""} ${bad ? "bad" : ""}" data-do="card" data-arg="${i}" aria-pressed="${on}" ${locked ? "disabled" : ""}><svg viewBox="0 0 48 48" aria-hidden="true">${ICON[p.id]}</svg><b>${p.name}</b><strong>+$${p.value}k</strong><span class="pay">$${p.cost}k, ${p.people} people</span>${note ? `<em>${note}</em>` : "<em></em>"}<span class="stamp" aria-hidden="true">funded</span></button>`;
  }).join("")}</div>`;
}
