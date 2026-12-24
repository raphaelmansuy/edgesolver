// When to charge and when to sell (battery arbitrage).
export const PRICES = [42, 38, 35, 33, 34, 41, 62, 84, 96, 71, 40, 16, -5, -14, -7, 15, 46, 88, 124, 138, 109, 78, 60, 49];
export const LOSS = 1.12;
export const knobs = [
  { id: "size", label: "Battery size", min: 2, max: 8, step: 1, value: 4, unit: "MWh" },
  { id: "wear", label: "Wear each time you sell 1 MWh", min: 0, max: 50, step: 5, value: 10, unit: "$" },
];
export const goal = { dir: "max", label: "Profit today", format: (v) => `${v < 0 ? "−" : ""}$${Math.abs(Math.round(v)).toLocaleString("en-US")}` };
export const HOLD = 0, BUY = 1, SELL = -1;

export const scenario = ({ size, wear }) => ({ size, wear, prices: PRICES });
export const empty = (s) => ({ act: s.prices.map(() => HOLD) });
export const levels = (plan) => { let e = 0; return plan.act.map((a) => (e += a)); };
export const cash = (s, h, a) => (a === BUY ? -LOSS * s.prices[h] : a === SELL ? s.prices[h] - s.wear : 0);

/** Rule of thumb: a timer. Charge from midnight, sell in the evening. */
export function rule(s) {
  const from = Math.min(18, 24 - s.size);
  return { act: s.prices.map((_, h) => (h < s.size ? BUY : h >= from && h < from + s.size ? SELL : HOLD)) };
}
export function score(s, plan) {
  const lv = levels(plan);
  const over = lv.filter((x) => x > s.size).length;
  const under = lv.filter((x) => x < 0).length;
  return {
    value: plan.act.reduce((sum, a, h) => sum + cash(s, h, a), 0),
    rules: [
      { text: `Never store more than ${s.size} MWh`, state: over ? "bad" : "ok", note: over ? "overfull" : "fits" },
      { text: "Never sell power you do not have", state: under ? "bad" : "ok", note: under ? "runs dry" : "fine" },
      ...(plan.act.some(Boolean) ? [] : [{ text: "Trade at least once", state: "todo", note: "battery is asleep" }]),
    ],
  };
}
const term = (c, x) => `${c < 0 ? "-" : "+"} ${Math.abs(c).toFixed(2)} ${x}`;
export const request = (s) => ({
  action: "lp",
  language: "LP file",
  timeLimitMs: 4000,
  source: `Maximize
 profit: ${s.prices.map((_, h) => `${term(cash(s, h, SELL), `sell${h}`)} ${term(cash(s, h, BUY), `buy${h}`)}`).join(" ")}
Subject To
\\ What is in the battery now = what was there + bought - sold
${s.prices.map((_, h) => ` battery${h}: level${h}${h ? ` - level${h - 1}` : ""} - buy${h} + sell${h} = 0`).join("\n")}
\\ Do one thing at a time
${s.prices.map((_, h) => ` onething${h}: buy${h} + sell${h} <= 1`).join("\n")}
Bounds
${s.prices.map((_, h) => ` 0 <= level${h} <= ${s.size}`).join("\n")}
Binary
 ${s.prices.map((_, h) => `buy${h} sell${h}`).join(" ")}
End`,
});
export const decode = (s, r) => ({ act: s.prices.map((_, h) => (r.decisions[`buy${h}`] > 0.5 ? BUY : r.decisions[`sell${h}`] > 0.5 ? SELL : HOLD)) });
export const extras = (s) => [{ label: "1 MWh more battery", scenario: { ...s, size: s.size + 1 } }];
export const insight = (s, plan) => {
  const n = plan.act.filter((a) => a === SELL).length;
  const paid = plan.act.filter((a, h) => a === BUY && s.prices[h] < 0).length;
  return `Kortral sells ${n} MWh, which is ${(n / s.size).toFixed(1)} full batteries in one day. ${paid ? `It also fills up during ${paid} hour${paid > 1 ? "s" : ""} when the price is below zero, so the grid pays you to take power.` : ""} A timer sees one cheap patch and one dear patch. Kortral sees two of each, and skips any trade that would not cover losses and wear.`;
};
