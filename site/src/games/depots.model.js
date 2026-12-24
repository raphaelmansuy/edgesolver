// Where to open depots (facility location).
const SITES = [
  ["Harbour", 12, 60, 5200], ["Old Mill", 30, 26, 3100], ["Central", 49, 42, 6900], ["Airport", 78, 20, 4300],
  ["Riverside", 66, 60, 3600], ["Quarry", 90, 50, 2700], ["Northgate", 50, 10, 3300],
];
const TOWNS = [
  ["Ash", 8, 46, 34], ["Birch", 20, 12, 22], ["Cedar", 24, 40, 41], ["Dove", 38, 58, 26], ["Elm", 40, 21, 38],
  ["Fern", 56, 28, 45], ["Glen", 58, 50, 52], ["Hazel", 66, 9, 24], ["Iris", 76, 36, 37], ["Juniper", 80, 64, 29],
  ["Kestrel", 92, 14, 31], ["Larch", 94, 36, 20],
];

export const knobs = [
  { id: "fuel", label: "Cost of driving", min: 0.5, max: 6, step: 0.5, value: 2.5, unit: "$ per km" },
  { id: "reach", label: "Furthest a customer may be from a depot", min: 24, max: 60, step: 2, value: 40, unit: "km" },
];
export const goal = { dir: "min", label: "Monthly cost", format: (v) => `$${Math.round(v).toLocaleString("en-US")}` };

export function scenario({ fuel, reach }) {
  const sites = SITES.map(([name, x, y, rent]) => ({ name, x, y, rent }));
  const towns = TOWNS.map(([name, x, y, trips]) => ({ name, x, y, trips }));
  const km = towns.map((t) => sites.map((d) => Math.round(Math.hypot(t.x - d.x, t.y - d.y))));
  return { fuel, reach, sites, towns, km };
}
/** Monthly driving bill for one town served from one site (there and back for every trip). */
export const driving = (s, t, d) => Math.round(2 * s.towns[t].trips * s.km[t][d] * s.fuel);
/** Each town is served by its nearest open depot. */
export const serve = (s, open) =>
  s.towns.map((_, t) => s.sites.reduce((best, _site, d) => (open[d] && (best < 0 || s.km[t][d] < s.km[t][best]) ? d : best), -1));

export const empty = (s) => ({ open: s.sites.map(() => false) });

/** Rule of thumb: keep opening the cheapest rent until every town is close enough. */
export function rule(s) {
  const open = s.sites.map(() => false);
  const order = s.sites.map((_, d) => d).sort((a, b) => s.sites[a].rent - s.sites[b].rent);
  for (const d of order) {
    const by = serve(s, open);
    if (by.every((b, t) => b >= 0 && s.km[t][b] <= s.reach)) break;
    open[d] = true;
  }
  return { open };
}

export function score(s, plan) {
  const by = serve(s, plan.open);
  const rent = s.sites.reduce((sum, d, i) => sum + (plan.open[i] ? d.rent : 0), 0);
  const drive = by.reduce((sum, d, t) => sum + (d < 0 ? 0 : driving(s, t, d)), 0);
  const far = by.filter((d, t) => d >= 0 && s.km[t][d] > s.reach).length;
  const none = by.some((d) => d < 0);
  return {
    value: rent + drive,
    rent,
    drive,
    rules: [
      { text: "Open at least one depot", state: none ? "todo" : "ok", note: `${plan.open.filter(Boolean).length} open` },
      { text: `Every town within ${s.reach} km of a depot`, state: none ? "todo" : far ? "bad" : "ok", note: none ? "" : far ? `${far} too far away` : "all in reach" },
    ],
  };
}

const id = (name) => name.replace(/\W/g, "");
export function request(s) {
  const pairs = s.towns.flatMap((t, i) => s.sites.map((d, j) => ({ t, d, i, j }))).filter(({ i, j }) => s.km[i][j] <= s.reach);
  const v = ({ t, d }) => `${t.name}_from_${id(d.name)}`;
  return {
    action: "lp",
    language: "LP file",
    timeLimitMs: 4000,
    source: `Minimize
 monthly_cost: ${s.sites.map((d) => `${d.rent} open_${id(d.name)}`).join(" + ")}
   + ${pairs.map((p) => `${driving(s, p.i, p.j)} ${v(p)}`).join(" + ")}
Subject To
\\ Every town is served by exactly one depot
${s.towns.map((t, i) => ` serve_${t.name}: ${pairs.filter((p) => p.i === i).map(v).join(" + ")} = 1`).join("\n")}
\\ You can only deliver from a depot you opened
${pairs.map((p) => ` only_if_open_${v(p)}: ${v(p)} - open_${id(p.d.name)} <= 0`).join("\n")}
Binary
 ${s.sites.map((d) => `open_${id(d.name)}`).join(" ")}
 ${pairs.map(v).join(" ")}
End`,
  };
}
export const decode = (s, r) => ({ open: s.sites.map((d) => r.decisions[`open_${id(d.name)}`] > 0.5) });

export const insight = (s, plan) => {
  const sc = score(s, plan);
  const names = s.sites.filter((_, i) => plan.open[i]).map((d) => d.name);
  return `Kortral opens ${names.join(", ")}. Rent comes to ${goal.format(sc.rent)} and driving to ${goal.format(sc.drive)}. Every extra depot buys shorter trips with more rent, and the best number of depots is where the next rent bill would stop paying for itself. Push the driving cost up and watch more depots open.`;
};
