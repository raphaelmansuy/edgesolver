import { COLORS as C } from "../js/art.js";
import { MACHINES, schedule } from "./factory.model.js";

const BIKES = [C.coral, "#6f9bff", "#e0a100", "#1fb497", "#f77fb0"];
export const help = "Tap an order to send its next step to the right machine. Each step starts as soon as both the bike and the machine are free.";
export const act = ({ s, plan, what, arg }) => {
  if (what === "next") return schedule(s, plan).next[arg] < s.jobs[arg].steps.length ? { order: [...plan.order, arg] } : undefined;
  if (what === "undo") return { order: plan.order.slice(0, -1) };
  return undefined;
};
export const bike = (c) => `<svg class="bike" viewBox="0 0 64 42" aria-hidden="true"><g fill="none" stroke-linecap="round" stroke-linejoin="round"><g stroke="${C.ink}" stroke-width="3.5"><circle cx="13" cy="28" r="10"/><circle cx="51" cy="28" r="10"/></g><path d="M13 28l10-17h20l8 17M23 11l9 17H13M32 28L43 11" stroke="${c}" stroke-width="4.5"/><path d="M19 7h8M43 11l-2-7h7" stroke="${C.ink}" stroke-width="3.5"/></g></svg>`;

export function draw({ s, plan, locked }) {
  const { bars, next, end } = schedule(s, plan);
  const span = Math.max(24, end + 1);
  const narrow = matchMedia("(max-width: 640px)").matches;
  const tick = span > 40 ? 5 : span > 26 ? 4 : 2;
  return `<div class="gantt" style="--span:${span}" role="img" aria-label="Schedule board. Everything placed so far ends at hour ${end}.">
    <div class="hours">${Array.from({ length: Math.ceil(span / tick) }, (_, k) => `<span style="left:${(k * tick * 100) / span}%">${k * tick}</span>`).join("")}</div>
    ${MACHINES.map((name, m) => `<div class="lane"><b>${name}</b><div class="track">${bars.filter((b) => b.m === m).map((b) => `<i class="bar pop" style="left:${(b.start * 100) / span}%;width:${(b.d * 100) / span}%;--c:${BIKES[b.j]}">${narrow && b.d / span < 0.13 ? s.jobs[b.j].name[0] : s.jobs[b.j].name.split(" ")[0]}</i>`).join("")}</div></div>`).join("")}
    <div class="finish ${end / span > 0.62 ? "flip" : ""}" style="--at:${end / span}"><span>${end ? `done at ${end}` : "start"}</span></div>
  </div>
  <div class="orders">${s.jobs.map((j, i) => {
    const done = next[i] >= j.steps.length;
    return `<button type="button" class="order" style="--c:${BIKES[i]}" data-do="next" data-arg="${i}" ${locked || done ? "disabled" : ""} aria-label="${j.name}: ${done ? "finished" : `send to ${MACHINES[j.steps[next[i]].m]} for ${j.steps[next[i]].d} hours`}">${bike(BIKES[i])}<b>${j.name}</b><span class="steps">${j.steps.map((x, k) => `<i class="${k < next[i] ? "did" : k === next[i] ? "now" : ""}">${MACHINES[x.m]} ${x.d}h</i>`).join("")}</span></button>`;
  }).join("")}</div>
  ${locked ? "<div></div>" : `<div class="row"><button type="button" class="btn small" data-do="undo" ${plan.order.length ? "" : "disabled"}>Undo last step</button></div>`}`;
}
