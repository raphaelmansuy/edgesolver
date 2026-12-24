// Ticket prices for a festival (pricing with demand curves).
export const TICKETS = [
  { id: "early", name: "Early bird", min: 10, max: 110, last: 34 },
  { id: "standard", name: "Standard", min: 20, max: 140, last: 58 },
  { id: "vip", name: "VIP", min: 60, max: 280, last: 130 },
];
export const knobs = [
  { id: "places", label: "Places in the field", min: 500, max: 1300, step: 50, value: 800, unit: "people" },
  { id: "stand", label: "Cost of hiring an extra stand", min: 2000, max: 20000, step: 1000, value: 8000, unit: "$" },
];
export const STAND_PLACES = 250;
export const goal = { dir: "max", close: 0.002, label: "Takings after costs", format: (v) => `$${Math.round(v).toLocaleString("en-US")}` };

export const scenario = ({ places, stand }) => ({ places, stand });
/** How many people want each ticket at these prices. Raising one price sends some buyers to the next ticket. */
export const demand = ([e, s, v]) => [1040 - 16 * e + 5 * s, 960 - 11 * s + 4 * e + 0.8 * v, 300 - 1.5 * v + 0.7 * s];
export const room = (s, plan) => s.places + (plan.stand ? STAND_PLACES : 0);
export const empty = () => ({ price: TICKETS.map((t) => t.min), stand: false });
/** Rule of thumb: take last year's prices and raise them all by the same percentage until the crowd fits. */
export function rule(s) {
  for (let k = 1; k < 4; k += 0.01) {
    const price = TICKETS.map((t) => Math.min(t.max, Math.round(t.last * k)));
    const d = demand(price);
    if (d.every((x) => x >= 0) && d.reduce((a, b) => a + b, 0) <= s.places) return { price, stand: false };
  }
  return { price: TICKETS.map((t) => t.max), stand: false };
}
export function score(s, plan) {
  const d = demand(plan.price);
  const crowd = d.reduce((n, x) => n + Math.max(0, x), 0);
  const neg = d.some((x) => x < -1e-6);
  return {
    value: d.reduce((n, x, i) => n + Math.max(0, x) * plan.price[i], 0) - (plan.stand ? s.stand : 0),
    demand: d.map((x) => Math.max(0, x)),
    crowd,
    rules: [
      { text: `No more than ${room(s, plan).toLocaleString("en-US")} people inside`, state: crowd > room(s, plan) + 1e-6 ? "bad" : "ok", note: `${Math.round(crowd).toLocaleString("en-US")} want in` },
      { text: "Every ticket type still finds buyers", state: neg ? "bad" : "ok", note: neg ? "one price is too high" : "fine" },
    ],
  };
}
export const request = (s) => ({
  action: "hxm",
  language: "HXM",
  timeLimitMs: 4000,
  source: `function model() {
    // The decisions: three prices, and whether to hire the extra stand
    early    <- float(${TICKETS[0].min}, ${TICKETS[0].max});
    standard <- float(${TICKETS[1].min}, ${TICKETS[1].max});
    vip      <- float(${TICKETS[2].min}, ${TICKETS[2].max});
    stand    <- bool();

    // How many people buy at those prices
    buyEarly    <- 1040 - 16 * early    + 5 * standard;
    buyStandard <- 960 - 11 * standard + 4 * early + 0.8 * vip;
    buyVip      <- 300 - 1.5 * vip     + 0.7 * standard;

    // The rules
    constraint buyEarly >= 0;
    constraint buyStandard >= 0;
    constraint buyVip >= 0;
    constraint buyEarly + buyStandard + buyVip <= ${s.places} + ${STAND_PLACES} * stand;

    // The goal
    maximize early * buyEarly + standard * buyStandard + vip * buyVip - ${s.stand} * stand;
}`,
});
export const decode = (_s, r) => ({ price: TICKETS.map((t) => r.decisions[t.id]), stand: r.decisions.stand > 0.5 });
export const insight = (s, plan) => {
  const sc = score(s, plan);
  return `Kortral charges ${TICKETS.map((t, i) => `$${plan.price[i].toFixed(0)} for ${t.id === "vip" ? "VIP" : t.name.toLowerCase()}`).join(", ")}, and ${plan.stand ? "does" : "does not"} hire the stand. ${Math.round(sc.crowd).toLocaleString("en-US")} of ${room(s, plan).toLocaleString("en-US")} places are filled. ${sc.crowd < room(s, plan) - 5 ? "Yes, some places stay empty. Filling them would mean cutting every price, and that would cost more than it brings in." : "The field is exactly full, so each place goes to someone willing to pay a good price for it."}`;
};
