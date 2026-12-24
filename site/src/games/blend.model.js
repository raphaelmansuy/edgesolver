// Cheapest recipe that still meets the label (blending).
export const FOODS = [
  { id: "corn", name: "Corn", price: 210, protein: 9, fat: 4, fibre: 2.5, calcium: 0.03 },
  { id: "soy", name: "Soy meal", price: 430, protein: 46, fat: 1.5, fibre: 6, calcium: 0.3 },
  { id: "peas", name: "Dried peas", price: 330, protein: 24, fat: 1.3, fibre: 5.5, calcium: 0.1 },
  { id: "fish", name: "Fish meal", price: 1150, protein: 64, fat: 9, fibre: 0.7, calcium: 4.5 },
  { id: "bran", name: "Wheat bran", price: 170, protein: 15.5, fat: 4, fibre: 11, calcium: 0.12 },
  { id: "fat", name: "Chicken fat", price: 820, protein: 0, fat: 99, fibre: 0, calcium: 0 },
  { id: "chalk", name: "Limestone", price: 60, protein: 0, fat: 0, fibre: 0, calcium: 38 },
];
export const knobs = [
  { id: "protein", label: "Protein promised on the bag", min: 18, max: 30, step: 1, value: 24, unit: "%" },
  { id: "soy", label: "Price of soy meal", min: 250, max: 900, step: 25, value: 425, unit: "$ per tonne" },
];
export const goal = { dir: "min", close: 0.01, label: "Cost per tonne", format: (v) => `$${v.toFixed(0)}` };

export const scenario = ({ protein, soy }) => ({
  foods: FOODS.map((f) => (f.id === "soy" ? { ...f, price: soy } : f)),
  limits: [
    { id: "protein", name: "Protein", min: protein },
    { id: "fat", name: "Fat", min: 8, max: 14 },
    { id: "fibre", name: "Fibre", max: 5 },
    { id: "calcium", name: "Calcium", min: 1.1, max: 1.8 },
  ],
});
/** The player pours scoops. Only the proportions matter. */
export const shares = (plan) => { const t = plan.scoops.reduce((a, b) => a + b, 0); return plan.scoops.map((x) => (t ? x / t : 0)); };
export const amount = (s, plan, n) => shares(plan).reduce((sum, w, i) => sum + w * s.foods[i][n], 0);
export const empty = () => ({ scoops: FOODS.map(() => 0) });
/** Rule of thumb: last year's trusted recipe. */
export const rule = () => ({ scoops: [41, 28, 6, 8, 7, 8, 2] });

const EPS = 1e-6;
export function score(s, plan) {
  const any = plan.scoops.some(Boolean);
  return {
    value: amount(s, plan, "price"),
    rules: [
      ...s.limits.map((l) => {
        const a = amount(s, plan, l.id);
        const low = l.min !== undefined && a < l.min - EPS;
        const high = l.max !== undefined && a > l.max + EPS;
        const text = l.min !== undefined && l.max !== undefined ? `${l.name} between ${l.min}% and ${l.max}%` : l.min !== undefined ? `${l.name} at least ${l.min}%` : `${l.name} at most ${l.max}%`;
        return { text, state: !any ? "todo" : low || high ? "bad" : "ok", note: any ? `${a.toFixed(1)}%${low ? " · too low" : high ? " · too high" : ""}` : "" };
      }),
    ],
  };
}
export const request = (s) => ({
  action: "lp",
  language: "LP file",
  timeLimitMs: 2000,
  source: `\\ Kilos of each ingredient in a 100 kg batch
Minimize
 cost_per_tonne: ${s.foods.map((f) => `${f.price / 100} ${f.id}`).join(" + ")}
Subject To
 batch: ${s.foods.map((f) => f.id).join(" + ")} = 100
${s.limits.flatMap((l) => {
    const sum = s.foods.filter((f) => f[l.id]).map((f) => `${f[l.id] / 100} ${f.id}`).join(" + ");
    return [l.min !== undefined && ` min_${l.id}: ${sum} >= ${l.min}`, l.max !== undefined && ` max_${l.id}: ${sum} <= ${l.max}`].filter(Boolean);
  }).join("\n")}
Bounds
${s.foods.map((f) => ` 0 <= ${f.id} <= 100`).join("\n")}
End`,
});
export const decode = (s, r) => ({ scoops: s.foods.map((f) => Math.max(0, r.decisions[f.id])) });
export const insight = (s, plan) => {
  const w = shares(plan);
  const list = s.foods.map((f, i) => [f.name.toLowerCase(), w[i] * 100]).filter((x) => x[1] > 0.05).map(([n, p]) => `${p.toFixed(1)}% ${n}`);
  const none = s.foods.filter((_, i) => w[i] * 100 <= 0.05).map((f) => f.name.toLowerCase());
  return `The cheapest legal recipe is ${list.join(", ")}. ${none.length ? `It leaves out ${none.join(" and ")} altogether.` : ""} It sits exactly on several limits at once. That is normal: any protein above the promise is protein you paid for and gave away.`;
};
