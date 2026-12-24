// Factory schedule (job-shop scheduling).
export const MACHINES = ["Cut", "Weld", "Paint"];
const ORDERS = [
  ["Red racer", [[0, 3], [1, 5], [2, 4]]],
  ["Blue cargo", [[1, 4], [0, 4], [2, 3]]],
  ["Gold tandem", [[0, 5], [2, 2], [1, 4]]],
  ["Mint folder", [[2, 4], [1, 2], [0, 3]]],
  ["Pink BMX", [[1, 3], [2, 4], [0, 2]]],
];
export const knobs = [
  { id: "paint", label: "Extra drying time after each paint job", min: 0, max: 4, step: 1, value: 0, unit: "hours" },
];
export const goal = { dir: "min", label: "Last bike finished at", format: (v) => `hour ${v}` };

export const scenario = ({ paint }) => ({
  jobs: ORDERS.map(([name, steps]) => ({ name, steps: steps.map(([m, d]) => ({ m, d: d + (m === 2 ? paint : 0) })) })),
});
export const empty = () => ({ order: [] });

/** Turn "which job goes next" into start times: each step starts as soon as its bike and its machine are free. */
export function schedule(s, plan) {
  const bike = s.jobs.map(() => 0);
  const machine = MACHINES.map(() => 0);
  const next = s.jobs.map(() => 0);
  const bars = plan.order.map((j) => {
    const step = next[j]++;
    const { m, d } = s.jobs[j].steps[step];
    const start = Math.max(bike[j], machine[m]);
    bike[j] = machine[m] = start + d;
    return { j, step, m, d, start, end: start + d };
  });
  return { bars, next, end: Math.max(0, ...bike) };
}
/** Rule of thumb: first come, first served. Take the orders in the sequence they arrived, one step each. */
export const rule = (s) => ({ order: s.jobs[0].steps.flatMap(() => s.jobs.map((_, j) => j)) });

export function score(s, plan) {
  const { end } = schedule(s, plan);
  const left = s.jobs.reduce((n, j) => n + j.steps.length, 0) - plan.order.length;
  return {
    value: end,
    rules: [
      { text: "Finish all 5 bikes (3 steps each)", state: left ? "todo" : "ok", note: left ? `${left} steps to place` : "all placed" },
      { text: "One bike at a time on each machine", state: "ok", note: "the board does this for you" },
      { text: "Steps stay in order for each bike", state: "ok", note: "the board does this for you" },
    ],
  };
}

const v = (j, o) => `b${j}_step${o}`;
export function request(s) {
  const horizon = s.jobs.flatMap((j) => j.steps).reduce((sum, x) => sum + x.d, 0);
  const each = (f) => s.jobs.flatMap((job, j) => job.steps.map((x, o) => f(job, j, x, o))).filter(Boolean);
  return {
    action: "fzn",
    language: "FlatZinc",
    timeLimitMs: 4000,
    source: `% Start hour of every step, and the hour when everything is done
${each((_, j, _x, o) => `var 0..${horizon}: ${v(j, o)};`).join("\n")}
var 0..${horizon}: finish;

% A bike's next step waits for the previous one
${each((job, j, _x, o) => o && `constraint int_lin_le([1,-1],[${v(j, o - 1)},${v(j, o)}],${-job.steps[o - 1].d});`).join("\n")}

% The finish comes after every bike's last step
${each((job, j, x, o) => o === job.steps.length - 1 && `constraint int_lin_le([1,-1],[${v(j, o)},finish],${-x.d});`).join("\n")}

% Each machine works on one bike at a time
${MACHINES.map((name, m) => {
      const on = each((_, j, x, o) => x.m === m && [v(j, o), x.d]);
      return `constraint fzn_disjunctive([${on.map((x) => x[0])}],[${on.map((x) => x[1])}]); % ${name}`;
    }).join("\n")}

solve minimize finish;`,
  };
}
export function decode(s, r) {
  const steps = s.jobs.flatMap((job, j) => job.steps.map((_, o) => ({ j, o })));
  return { order: steps.map((x, i) => ({ ...x, start: r.values[i] })).sort((a, b) => a.start - b.start || a.o - b.o).map((x) => x.j) };
}
export const insight = (s, plan) => {
  const { bars, end } = schedule(s, plan);
  const busy = MACHINES.map((name, m) => [name, bars.filter((b) => b.m === m).reduce((n, b) => n + b.d, 0)]).sort((a, b) => b[1] - a[1])[0];
  return `Everything is done by hour ${end}. The busiest machine is ${busy[0]}, with ${busy[1]} hours of work, so no schedule can ever beat ${busy[1]} hours. The trick is to feed that machine early and keep it busy. Other machines may rest without hurting anyone.`;
};
