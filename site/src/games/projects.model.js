// Which projects to fund (capital budgeting).
export const PROJECTS = [
  { id: "platform", name: "New web platform", cost: 240, people: 6, value: 210 },
  { id: "app", name: "Mobile app", cost: 160, people: 6, value: 480, needs: 0 },
  { id: "robot", name: "Packing robot", cost: 320, people: 4, value: 470 },
  { id: "solar", name: "Solar roof", cost: 210, people: 2, value: 265 },
  { id: "store", name: "Flagship store", cost: 380, people: 8, value: 545 },
  { id: "popup", name: "Pop-up stores", cost: 130, people: 5, value: 215, not: 4 },
  { id: "loyalty", name: "Loyalty scheme", cost: 90, people: 4, value: 150 },
  { id: "export", name: "Sell in Asia", cost: 270, people: 8, value: 420 },
  { id: "safety", name: "Fire safety upgrade", cost: 110, people: 2, value: 20, must: true },
  { id: "training", name: "Skills academy", cost: 70, people: 3, value: 105 },
];
export const knobs = [
  { id: "budget", label: "Budget", min: 500, max: 1800, step: 50, value: 1000, unit: "$k" },
  { id: "people", label: "People free to work on projects", min: 12, max: 45, step: 1, value: 24, unit: "people" },
];
export const goal = { dir: "max", label: "Value created", format: (v) => `$${Math.round(v).toLocaleString("en-US")}k` };

export const scenario = ({ budget, people }) => ({ budget, people });
export const sum = (plan, k) => PROJECTS.reduce((n, p, i) => n + (plan.pick[i] ? p[k] : 0), 0);
export const empty = () => ({ pick: PROJECTS.map(() => false) });
const broken = (pick) => ({
  needs: PROJECTS.filter((p, i) => pick[i] && p.needs !== undefined && !pick[p.needs]).length,
  not: PROJECTS.filter((p, i) => pick[i] && p.not !== undefined && pick[p.not]).length,
  must: PROJECTS.filter((p, i) => p.must && !pick[i]).length,
});
/** Rule of thumb: rank by value per dollar and go down the list until the money runs out. */
export function rule(s) {
  const pick = PROJECTS.map((p) => !!p.must);
  PROJECTS.map((_, i) => i).sort((a, b) => PROJECTS[b].value / PROJECTS[b].cost - PROJECTS[a].value / PROJECTS[a].cost).forEach((i) => {
    if (pick[i]) return;
    pick[i] = true;
    const b = broken(pick);
    if (sum({ pick }, "cost") > s.budget || sum({ pick }, "people") > s.people || b.needs || b.not) pick[i] = false;
  });
  return { pick };
}
export function score(s, plan) {
  const cost = sum(plan, "cost");
  const people = sum(plan, "people");
  const b = broken(plan.pick);
  return {
    value: sum(plan, "value"),
    rules: [
      { text: `Spend at most $${s.budget.toLocaleString("en-US")}k`, state: cost > s.budget ? "bad" : "ok", note: `$${cost.toLocaleString("en-US")}k spent` },
      { text: `Use at most ${s.people} people`, state: people > s.people ? "bad" : "ok", note: `${people} busy` },
      { text: "Fire safety must be funded (it’s the law)", state: b.must ? "todo" : "ok", note: b.must ? "missing" : "funded" },
      { text: "The app needs the new platform", state: b.needs ? "bad" : "ok", note: b.needs ? "platform missing" : "fine" },
      { text: "Flagship or pop-ups, never both", state: b.not ? "bad" : "ok", note: b.not ? "pick one" : "fine" },
    ],
  };
}
export const request = (s) => {
  const total = (k) => PROJECTS.map((p) => `${p[k]} ${p.id}`).join(" + ");
  return {
    action: "lp",
    language: "LP file",
    timeLimitMs: 3000,
    source: `Maximize
 value: ${total("value")}
Subject To
 budget: ${total("cost")} <= ${s.budget}
 people: ${total("people")} <= ${s.people}
 law: safety = 1
 app_needs_platform: app - platform <= 0
 one_kind_of_store: store + popup <= 1
Binary
 ${PROJECTS.map((p) => p.id).join(" ")}
End`,
  };
};
export const decode = (_s, r) => ({ pick: PROJECTS.map((p) => r.decisions[p.id] > 0.5) });
export const extras = (s) => [
  { label: "$100k more budget", scenario: { ...s, budget: s.budget + 100 } },
  { label: "3 more people", scenario: { ...s, people: s.people + 3 } },
];
export const insight = (s, plan) => {
  const names = PROJECTS.filter((_, i) => plan.pick[i]).map((p) => p.name.toLowerCase());
  return `Kortral funds ${names.join(", ")}. It spends $${sum(plan, "cost").toLocaleString("en-US")}k of $${s.budget.toLocaleString("en-US")}k and keeps ${sum(plan, "people")} of ${s.people} people busy. Ranking projects one by one misses that they share two purses, money and people, and that some only pay off as a pair.`;
};
