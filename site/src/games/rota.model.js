// Shift rota for a small hospital ward.
export const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
export const OFF = 0, DAY = 1, NIGHT = 2;
/** Wishes: [day, avoid what, grumble points]. "off" = please give me the day off. */
export const TEAM = [
  { name: "Amara", wishes: [[4, "off", 5], [5, "off", 4], [0, "night", 2]] },
  { name: "Ben", wishes: [[0, "off", 4], [1, "off", 4], [5, "off", 3]] },
  { name: "Chloe", wishes: [[2, "off", 5], [5, "off", 4], [4, "night", 2]] },
  { name: "Dev", wishes: [[5, "off", 5], [6, "off", 5]] },
  { name: "Elena", wishes: [[1, "night", 3], [2, "night", 3], [6, "off", 4], [5, "off", 3]] },
  { name: "Finn", wishes: [[3, "off", 5], [6, "off", 3], [5, "night", 3]] },
  { name: "Grace", wishes: [[4, "off", 4], [6, "off", 4], [2, "night", 2]] },
];
export const knobs = [
  { id: "cover", label: "Nurses needed each day shift", min: 1, max: 3, step: 1, value: 2, unit: "nurses" },
  { id: "most", label: "Most shifts one person can work", min: 4, max: 5, step: 1, value: 4, unit: "shifts" },
];
export const MAX_NIGHTS = 2;
export const goal = { dir: "min", label: "Grumble points", format: (v) => `${v} point${v === 1 ? "" : "s"}` };

export const scenario = ({ cover, most }) => ({ cover, most });
export const empty = () => ({ grid: TEAM.map(() => DAYS.map(() => OFF)) });
export const grumble = (p, d, shift) =>
  TEAM[p].wishes.reduce((sum, [day, kind, points]) => sum + (day === d && (kind === "off" ? shift !== OFF : shift === NIGHT) ? points : 0), 0);

/** Rule of thumb: go round the list. Whoever has worked least and is allowed takes the next shift. */
export function rule(s) {
  const grid = TEAM.map(() => DAYS.map(() => OFF));
  const count = (p) => grid[p].filter(Boolean).length;
  const nights = (p) => grid[p].filter((x) => x === NIGHT).length;
  let turn = 0;
  const pick = (ok) =>
    TEAM.map((_, i) => (turn + i) % TEAM.length).filter(ok).sort((a, b) => count(a) - count(b))[0];
  DAYS.forEach((_, d) => {
    const n = pick((p) => count(p) < s.most && nights(p) < MAX_NIGHTS);
    grid[n][d] = NIGHT;
    for (let k = 0; k < s.cover; k++) {
      const p = pick((q) => !grid[q][d] && count(q) < s.most && !(d && grid[q][d - 1] === NIGHT));
      if (p !== undefined) grid[p][d] = DAY;
    }
    turn++;
  });
  return { grid };
}

export function score(s, plan) {
  const g = plan.grid;
  const col = (d, kind) => g.filter((row) => row[d] === kind).length;
  const gaps = DAYS.filter((_, d) => col(d, DAY) < s.cover || col(d, NIGHT) < 1).length;
  const tired = g.filter((row) => row.some((x, d) => d && x === DAY && row[d - 1] === NIGHT)).length;
  const over = g.filter((row) => row.filter(Boolean).length > s.most).length;
  const nights = g.filter((row) => row.filter((x) => x === NIGHT).length > MAX_NIGHTS).length;
  return {
    value: g.reduce((sum, row, p) => sum + row.reduce((n, x, d) => n + grumble(p, d, x), 0), 0),
    rules: [
      { text: `Each day: ${s.cover} on days, 1 on nights`, state: gaps ? "todo" : "ok", note: gaps ? `${gaps} day${gaps > 1 ? "s" : ""} short` : "covered" },
      { text: "No day shift straight after a night", state: tired ? "bad" : "ok", note: tired ? `${tired} tired` : "everyone rested" },
      { text: `At most ${s.most} shifts each`, state: over ? "bad" : "ok", note: over ? `${over} overworked` : "fair" },
      { text: `At most ${MAX_NIGHTS} nights each`, state: nights ? "bad" : "ok", note: nights ? `${nights} over` : "fair" },
    ],
  };
}

const v = (p, d, k) => `${TEAM[p].name}_${DAYS[d]}_${k}`;
export function request(s) {
  const P = TEAM.map((_, p) => p);
  const D = DAYS.map((_, d) => d);
  const cost = P.flatMap((p) => D.flatMap((d) => [[grumble(p, d, DAY), v(p, d, "day")], [grumble(p, d, NIGHT), v(p, d, "night")]])).filter(([c]) => c);
  const plus = (xs) => xs.join(" + ");
  return {
    action: "lp",
    language: "LP file",
    timeLimitMs: 5000,
    source: `Minimize
 grumbles: ${plus(cost.map(([c, x]) => `${c} ${x}`))}
Subject To
\\ Enough people on every shift
${D.map((d) => ` days_${DAYS[d]}: ${plus(P.map((p) => v(p, d, "day")))} = ${s.cover}\n nights_${DAYS[d]}: ${plus(P.map((p) => v(p, d, "night")))} = 1`).join("\n")}
\\ One shift a day, and no day shift straight after a night
${P.flatMap((p) => D.map((d) => ` one_${TEAM[p].name}_${DAYS[d]}: ${v(p, d, "day")} + ${v(p, d, "night")} <= 1`)).join("\n")}
${P.flatMap((p) => D.slice(1).map((d) => ` rest_${TEAM[p].name}_${DAYS[d]}: ${v(p, d - 1, "night")} + ${v(p, d, "day")} <= 1`)).join("\n")}
\\ Fair limits
${P.map((p) => ` most_${TEAM[p].name}: ${plus(D.flatMap((d) => [v(p, d, "day"), v(p, d, "night")]))} <= ${s.most}\n maxnights_${TEAM[p].name}: ${plus(D.map((d) => v(p, d, "night")))} <= ${MAX_NIGHTS}`).join("\n")}
Binary
 ${P.flatMap((p) => D.flatMap((d) => [v(p, d, "day"), v(p, d, "night")])).join(" ")}
End`,
  };
}
export const decode = (_s, r) => ({
  grid: TEAM.map((_, p) => DAYS.map((_d, d) => (r.decisions[v(p, d, "day")] > 0.5 ? DAY : r.decisions[v(p, d, "night")] > 0.5 ? NIGHT : OFF))),
});
export const insight = (s, plan) => {
  const total = score(s, plan).value;
  const upset = TEAM.map((t, p) => [t.name, plan.grid[p].reduce((n, x, d) => n + grumble(p, d, x), 0)]).filter((x) => x[1]);
  return total === 0
    ? "Kortral found a rota where every single wish is granted and every rule is kept. Nobody had to lose. By hand, most people give up long before finding it and assume somebody must be unhappy."
    : `The fairest possible week still costs ${total} grumble point${total === 1 ? "" : "s"} (${upset.map(([n, c]) => `${n} ${c}`).join(", ")}). Because Kortral proves it, you can tell the team honestly that no kinder rota exists under these rules.`;
};
