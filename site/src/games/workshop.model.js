// What to make this week (product mix).
export const TOYS = [
  { id: "trains", name: "Wooden train", profit: 30, wood: 6, paint: 2, hours: 5, max: 40 },
  { id: "robots", name: "Robot", profit: 60, wood: 4, paint: 5, hours: 9, max: 30 },
  { id: "houses", name: "Doll house", profit: 72, wood: 12, paint: 4, hours: 10, max: 25 },
  { id: "kites", name: "Kite", profit: 13, wood: 1, paint: 2, hours: 2, max: 60 },
];
export const RESOURCES = [
  { id: "wood", name: "Wood", unit: "planks" },
  { id: "paint", name: "Paint", unit: "tins" },
  { id: "hours", name: "Craft time", unit: "hours" },
];
export const knobs = [
  { id: "wood", label: "Wood in stock", min: 120, max: 480, step: 10, value: 260, unit: "planks" },
  { id: "paint", label: "Paint in stock", min: 60, max: 300, step: 10, value: 180, unit: "tins" },
  { id: "hours", label: "Craft time this week", min: 120, max: 480, step: 10, value: 300, unit: "hours" },
];
export const goal = { dir: "max", label: "Profit this week", format: (v) => `$${Math.round(v).toLocaleString("en-US")}` };

export const scenario = (k) => ({ stock: { ...k } });
export const used = (plan, r) => TOYS.reduce((sum, t, i) => sum + t[r] * plan.make[i], 0);
export const empty = () => ({ make: TOYS.map(() => 0) });

const room = (s, make, i) =>
  Math.min(TOYS[i].max - make[i], ...RESOURCES.map((r) => Math.floor((s.stock[r.id] - used({ make }, r.id)) / TOYS[i][r.id])));
/** Rule of thumb: fill up on the toy with the highest profit, then the next highest. */
export function rule(s) {
  const make = TOYS.map(() => 0);
  TOYS.map((_, i) => i).sort((a, b) => TOYS[b].profit - TOYS[a].profit).forEach((i) => { make[i] = Math.max(0, room(s, make, i)); });
  return { make };
}

export function score(s, plan) {
  return {
    value: TOYS.reduce((sum, t, i) => sum + t.profit * plan.make[i], 0),
    rules: [
      ...RESOURCES.map((r) => {
        const u = used(plan, r.id);
        return { text: `${r.name}: no more than ${s.stock[r.id]} ${r.unit}`, state: u > s.stock[r.id] ? "bad" : "ok", note: `${u} used` };
      }),
      { text: "Make only what shops will buy", state: plan.make.some((m, i) => m > TOYS[i].max) ? "bad" : "ok", note: "see each toy’s limit" },
      ...(plan.make.some(Boolean) ? [] : [{ text: "Make something", state: "todo", note: "bench is empty" }]),
    ],
  };
}

export const request = (s) => ({
  action: "lp",
  language: "LP file",
  timeLimitMs: 3000,
  source: `Maximize
 profit: ${TOYS.map((t) => `${t.profit} ${t.id}`).join(" + ")}
Subject To
${RESOURCES.map((r) => ` ${r.id}: ${TOYS.map((t) => `${t[r.id]} ${t.id}`).join(" + ")} <= ${s.stock[r.id]}`).join("\n")}
Bounds
${TOYS.map((t) => ` 0 <= ${t.id} <= ${t.max}`).join("\n")}
General
 ${TOYS.map((t) => t.id).join(" ")}
End`,
});
export const decode = (_s, r) => ({ make: TOYS.map((t) => Math.round(r.decisions[t.id])) });

/** "What is a bit more worth?" Re-solve with 20 more of each thing. */
export const extras = (s) => RESOURCES.map((r) => ({ label: `20 more ${r.unit === "hours" ? "craft hours" : `${r.unit} of ${r.name.toLowerCase()}`}`, scenario: { stock: { ...s.stock, [r.id]: s.stock[r.id] + 20 } } }));

export const insight = (s, plan) => {
  const tight = RESOURCES.filter((r) => s.stock[r.id] - used(plan, r.id) <= 2).map((r) => r.name.toLowerCase());
  return `Kortral makes ${TOYS.map((t, i) => plan.make[i] && `${plan.make[i]} × ${t.name.toLowerCase()}`).filter(Boolean).join(", ")}. ${tight.length ? `The bottleneck is ${tight.join(" and ")}: nearly all of it is used.` : "Demand, not materials, is holding you back."} The toy with the biggest profit does not simply win: every doll house eats twelve planks that other toys may turn into more money.`;
};
