// Order here is the order on the site.
export const GAME_IDS = [
  "routes", "depots", "workshop", "factory", "rolls", "blend", "rota", "promises", "battery", "projects", "tickets",
];
/** Slider defaults as a plain object. */
export const defaults = (model) => Object.fromEntries(model.knobs.map((k) => [k.id, k.value]));
/** A plan counts only if every hard rule is satisfied. */
export const feasible = (score) => score.rules.every((r) => r.soft || r.state === "ok");
/** How far a value is from the best one, as a share of the best (0 = as good as it gets). */
export const gap = (goal, value, best) =>
  Math.max(0, (goal.dir === "min" ? value - best : best - value) / Math.max(1e-9, Math.abs(best)));
/** Is this the best plan, up to rounding? */
export const perfect = (goal, value, best) => gap(goal, value, best) <= 1e-4;
/** Three stars for the best plan (or within goal.close where sliders cannot hit it exactly), two within 5%, else one. */
export const stars = (goal, value, best) => { const g = gap(goal, value, best); return g <= (goal.close ?? 1e-4) ? 3 : g <= 0.05 ? 2 : 1; };
