// Which promises clash? (infeasibility diagnosis, "IIS")
const CASES = [
  {
    title: "The furniture week",
    story: "Sales said yes to everyone. Now the workshop says the week is impossible. Which promises are really fighting?",
    vars: ["tables", "chairs", "shelves"],
    promises: [
      { who: "Hotel Ana", text: "At least 40 tables", a: [1, 0, 0], op: ">=", b: 40, unit: "tables" },
      { who: "Café Luna", text: "At least 120 chairs", a: [0, 1, 0], op: ">=", b: 120, unit: "chairs" },
      { who: "City school", text: "At least 30 shelves", a: [0, 0, 1], op: ">=", b: 30, unit: "shelves" },
      { who: "The joiners", text: "Joinery stays within 230 hours (3 a table, 1 a chair)", a: [3, 1, 0], op: "<=", b: 230, unit: "hours" },
      { who: "Wood yard", text: "At most 460 planks (4 a table, 1 a chair, 5 a shelf)", a: [4, 1, 5], op: "<=", b: 460, unit: "planks" },
      { who: "The driver", text: "One lorry: 260 slots (3 a table, 1 a chair, ½ a shelf)", a: [3, 1, 0.5], op: "<=", b: 260, unit: "slots" },
      { who: "Finance", text: "Sales of at least $9,000 ($150, $30, $60)", a: [150, 30, 60], op: ">=", b: 9000, unit: "dollars" },
    ],
  },
  {
    title: "The clinic’s new timetable",
    story: "A clinic promised shorter waits, fixed budgets and no weekend work. Something has to give, but what?",
    vars: ["nurse hours", "doctor hours", "clinic sessions"],
    promises: [
      { who: "Patients", text: "At least 60 sessions a week", a: [0, 0, 1], op: ">=", b: 60, unit: "sessions" },
      { who: "Safety board", text: "4 nurse hours behind every session", a: [1, 0, -4], op: ">=", b: 0, unit: "nurse hours" },
      { who: "Medical lead", text: "2 doctor hours behind every session", a: [0, 1, -2], op: ">=", b: 0, unit: "doctor hours" },
      { who: "Finance", text: "Pay bill under $20,000 ($40 nurse, $110 doctor)", a: [40, 110, 0], op: "<=", b: 20000, unit: "dollars" },
      { who: "Doctors’ union", text: "At most 150 doctor hours", a: [0, 1, 0], op: "<=", b: 150, unit: "doctor hours" },
      { who: "Nurses’ union", text: "At most 280 nurse hours", a: [1, 0, 0], op: "<=", b: 280, unit: "nurse hours" },
      { who: "Buildings", text: "Rooms for at most 75 sessions", a: [0, 0, 1], op: "<=", b: 75, unit: "sessions" },
    ],
  },
  {
    title: "The product launch",
    story: "Marketing, shipping and the bank each have one small condition. Together they cannot all be true.",
    vars: ["online units", "shop units", "ad dollars (thousands)"],
    promises: [
      { who: "The board", text: "Sell at least 900 units in total", a: [1, 1, 0], op: ">=", b: 900, unit: "units" },
      { who: "Shop partners", text: "Shops take at most 400 units", a: [0, 1, 0], op: "<=", b: 400, unit: "units" },
      { who: "Marketing", text: "Each $1k of ads brings at most 10 online sales", a: [1, 0, -10], op: "<=", b: 0, unit: "units" },
      { who: "The bank", text: "Ad budget at most $45k", a: [0, 0, 1], op: "<=", b: 45, unit: "thousand dollars" },
      { who: "Warehouse", text: "Room for at most 1,000 units", a: [1, 1, 0], op: "<=", b: 1000, unit: "units" },
      { who: "Shop partners", text: "Shops get at least 250 units", a: [0, 1, 0], op: ">=", b: 250, unit: "units" },
      { who: "Web team", text: "At least 200 online orders", a: [1, 0, 0], op: ">=", b: 200, unit: "units" },
      { who: "Agency", text: "Ad spend of at least $15k", a: [0, 0, 1], op: ">=", b: 15, unit: "thousand dollars" },
    ],
  },
];
export const knobs = [{ id: "file", label: "Case file", min: 1, max: 3, step: 1, value: 1, unit: "of 3" }];
/** A new case file has different promises, so the old accusations make no sense. */
export const freshStart = true;
export const goal = { dir: "min", label: "Promises you accuse", format: (v) => `${v} promise${v === 1 ? "" : "s"}` };
export const scenario = ({ file }) => CASES[file - 1];
export const empty = (s) => ({ accused: s.promises.map(() => false) });
/** Rule of thumb: call everyone into a meeting. */
export const rule = (s) => ({ accused: s.promises.map(() => true) });

/** Can this set of promises all be true at once? Exact elimination of one variable at a time (Fourier-Motzkin). */
export function canCoexist(s, keep) {
  const n = s.vars.length;
  let rows = s.promises.filter((_, i) => keep[i]).map((p) => (p.op === "<=" ? [...p.a, p.b] : [...p.a.map((x) => -x), -p.b]));
  s.vars.forEach((_, j) => rows.push([...s.vars.map((_v, k) => (k === j ? -1 : 0)), 0]));
  for (let j = 0; j < n; j++) {
    const up = rows.filter((r) => r[j] > 1e-12);
    const lo = rows.filter((r) => r[j] < -1e-12);
    rows = rows.filter((r) => Math.abs(r[j]) <= 1e-12);
    for (const u of up) for (const l of lo) rows.push(u.map((x, k) => x / u[j] + l[k] / -l[j]));
  }
  return rows.every((r) => r[n] >= -1e-9);
}
export function score(s, plan) {
  const n = plan.accused.filter(Boolean).length;
  const clash = n > 0 && !canCoexist(s, plan.accused);
  const spare = clash ? plan.accused.filter((on, i) => on && !canCoexist(s, plan.accused.map((x, k) => x && k !== i))).length : 0;
  return {
    value: n,
    clash,
    rules: [
      { text: "The accused cannot all be true together", state: clash ? "ok" : "todo", note: !n ? "nobody accused yet" : clash ? "a real clash" : "these can all be kept" },
      { text: "Nobody innocent is accused", state: !clash ? "todo" : spare ? "todo" : "ok", soft: true, note: !clash ? "" : spare ? "someone here is innocent" : "smallest clash" },
    ],
  };
}

function matrix(s) {
  const T = [];
  s.promises.forEach((p, i) => p.a.forEach((x, j) => { if (x) T.push([i, j, x]); }));
  return {
    names: s.vars, c: s.vars.map(() => 0), lx: s.vars.map(() => 0), ux: s.vars.map(() => 1e6),
    lc: s.promises.map((p) => (p.op === ">=" ? p.b : -1e30)), uc: s.promises.map((p) => (p.op === "<=" ? p.b : 1e30)), triplets: T,
  };
}
const pretty = (o) => `{\n${Object.entries(o).map(([k, v]) => `  "${k}": ${JSON.stringify(v)}`).join(",\n")}\n}`;
export const request = (s) => ({ action: "iis", language: "Matrix JSON", timeLimitMs: 2000, source: pretty(matrix(s)) });
export const decode = (s, r) => ({ accused: s.promises.map((_, i) => r.rows.includes(i)) });

/** For one culprit: the smallest change that makes everything else possible. */
export function repair(s, i) {
  const m = matrix(s);
  const p = s.promises[i];
  m.names = [...m.names, "give"];
  m.c = [...m.c, 1];
  m.lx = [...m.lx, 0];
  m.ux = [...m.ux, 1e6];
  m.triplets = [...m.triplets, [i, s.vars.length, p.op === ">=" ? 1 : -1]];
  return { action: "json-model", source: JSON.stringify(m), timeLimitMs: 1000 };
}
export const insight = (s, plan) => {
  const who = s.promises.filter((_, i) => plan.accused[i]).map((p) => p.who);
  return `Only ${who.length} of the ${s.promises.length} promises are fighting: ${who.join(", ")}. Drop or soften any one of them and this clash disappears. The other ${s.promises.length - who.length} people can leave the meeting.`;
};
