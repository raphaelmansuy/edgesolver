// Runs every game model through the real Kortral WebAssembly build, at every slider setting,
// and compares the answer with an independent exact method written here.
//   node --test site/test/games.test.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { Kortral } from "../../bindings/wasm/kortral.js";
import { ask, solveGame } from "../src/js/engine.js";
import { recipe } from "../src/js/recipes.js";
import { GAME_IDS, defaults, feasible, gap } from "../src/games/index.js";

const wasm = process.env.KORTRAL_WASM ?? new URL("../../target/wasm32-unknown-unknown/release/kortral_wasm.wasm", import.meta.url);
const solver = await Kortral.load(fs.readFileSync(wasm));
const run = async (request) => ask(solver, request);
const games = Object.fromEntries(await Promise.all(GAME_IDS.map(async (id) => [id, await import(`../src/games/${id}.model.js`)])));

/** Defaults, plus every value of every slider with the others at default, plus all corner combinations. */
function settings(game) {
  const base = defaults(game);
  const out = [base];
  for (const k of game.knobs) for (let v = k.min; v <= k.max + 1e-9; v += k.step) out.push({ ...base, [k.id]: Math.round(v * 100) / 100 });
  let corners = [{}];
  for (const k of game.knobs) corners = corners.flatMap((c) => [{ ...c, [k.id]: k.min }, { ...c, [k.id]: k.max }]);
  return [...new Map([...out, ...corners].map((s) => [JSON.stringify(s), s])).values()];
}
const subsets = (n) => Array.from({ length: 1 << n }, (_, m) => Array.from({ length: n }, (_x, i) => !!(m >> i & 1)));

// Each checker returns the true best value, or null when no plan can satisfy the rules.
const exact = {
  routes(g, s) {
    const n = s.demands.length, full = (1 << n) - 1;
    const trip = new Float64Array(full + 1).fill(Infinity);
    const reach = Array.from({ length: full + 1 }, () => new Float64Array(n).fill(Infinity));
    for (let i = 0; i < n; i++) reach[1 << i][i] = g.distance(s, 0, i + 1);
    for (let set = 1; set <= full; set++) {
      let load = 0;
      for (let i = 0; i < n; i++) if (set >> i & 1) load += s.demands[i];
      if (load > s.capacity) continue;
      for (let i = 0; i < n; i++) if (set >> i & 1) {
        trip[set] = Math.min(trip[set], reach[set][i] + g.distance(s, i + 1, 0));
        for (let j = 0; j < n; j++) if (!(set >> j & 1)) reach[set | 1 << j][j] = Math.min(reach[set | 1 << j][j], reach[set][i] + g.distance(s, i + 1, j + 1));
      }
    }
    let best = new Float64Array(full + 1).fill(Infinity);
    best[0] = 0;
    for (let v = 0; v < g.MAX_VANS; v++) {
      const next = best.slice();
      for (let set = 1; set <= full; set++) for (let sub = set; sub; sub = (sub - 1) & set) if (trip[sub] + best[set ^ sub] < next[set]) next[set] = trip[sub] + best[set ^ sub];
      best = next;
    }
    return best[full] === Infinity ? null : best[full];
  },
  depots: (g, s) => bestOf(g, s, subsets(s.sites.length).map((open) => ({ open }))),
  projects: (g, s) => bestOf(g, s, subsets(g.PROJECTS.length).map((pick) => ({ pick }))),
  workshop(g, s) {
    const [A, B, C, D] = g.TOYS;
    let best = 0;
    for (let a = 0; a <= A.max; a++) for (let b = 0; b <= B.max; b++) for (let c = 0; c <= C.max; c++) {
      const d = Math.min(D.max, ...g.RESOURCES.map((r) => Math.floor((s.stock[r.id] - a * A[r.id] - b * B[r.id] - c * C[r.id]) / D[r.id])));
      if (d >= 0) best = Math.max(best, a * A.profit + b * B.profit + c * C.profit + d * D.profit);
    }
    return best;
  },
  factory(g, s) {
    // Depth-first over all dispatch orders, with memory of visited states and a work-left bound.
    let best = Infinity;
    const seen = new Set();
    const left = s.jobs.map((j) => j.steps.map((_, o) => j.steps.slice(o).reduce((n, x) => n + x.d, 0)).concat(0));
    const go = (next, bike, mach) => {
      if (Math.max(...bike.map((t, j) => t + left[j][next[j]])) >= best) return;
      if (next.every((o, j) => o === s.jobs[j].steps.length)) { best = Math.max(...bike); return; }
      const key = `${next}|${bike}|${mach}`;
      if (seen.has(key)) return;
      seen.add(key);
      s.jobs.forEach((job, j) => {
        if (next[j] === job.steps.length) return;
        const { m, d } = job.steps[next[j]];
        const end = Math.max(bike[j], mach[m]) + d;
        go(next.with(j, next[j] + 1), bike.with(j, end), mach.with(m, end));
      });
    };
    go(s.jobs.map(() => 0), s.jobs.map(() => 0), g.MACHINES.map(() => 0));
    return best;
  },
  rolls(g, s) {
    const memo = new Map();
    const need = (left) => {
      if (left.every((x) => x === 0)) return 0;
      const key = left.join();
      if (memo.has(key)) return memo.get(key);
      let best = Infinity;
      const cut = (i, room, rest, any) => {
        if (i === left.length) { if (any) best = Math.min(best, 1 + need(rest)); return; }
        for (let n = 0; n <= rest[i] && n * g.PIECES[i].width <= room; n++) cut(i + 1, room - n * g.PIECES[i].width, rest.with(i, rest[i] - n), any || n > 0);
      };
      cut(0, s.width, left, false);
      memo.set(key, best);
      return best;
    };
    return need(g.PIECES.map((p) => p.need));
  },
  rota(g, s, claimed) {
    // Day by day over everyone's (shifts, nights, worked last night). States at or above the claimed cost are dropped,
    // so finding none that finish is a proof that nothing better exists.
    let states = new Map([[g.TEAM.map(() => "00-").join(), 0]]);
    const limit = claimed ?? Infinity;
    // Cheapest possible day d if everyone were fresh: a floor under what the remaining days must still cost.
    const floor = g.DAYS.map((_, d) => {
      let low = Infinity;
      g.TEAM.forEach((_t, n) => {
        const others = g.TEAM.map((_u, p) => (p === n ? Infinity : g.grumble(p, d, g.DAY))).sort((a, b) => a - b).slice(0, s.cover);
        low = Math.min(low, g.grumble(n, d, g.NIGHT) + others.reduce((a, b) => a + b, 0));
      });
      return low;
    });
    for (let d = 0; d < 7; d++) {
      const next = new Map();
      const later = floor.slice(d + 1).reduce((a, b) => a + b, 0);
      for (const [key, cost] of states) {
        const who = key.split(",").map((x) => [Number(x[0]), Number(x[1]), x[2] === "n"]);
        const rec = (p, days, night, acc, c) => {
          if (c + later >= limit) return;
          if (p === who.length) {
            if (days === s.cover && night === 1) { const k = acc.join(); if (c < (next.get(k) ?? Infinity)) next.set(k, c); }
            return;
          }
          const [n, nn, last] = who[p];
          rec(p + 1, days, night, [...acc, `${n}${nn}-`], c);
          if (n < s.most && !last && days < s.cover) rec(p + 1, days + 1, night, [...acc, `${n + 1}${nn}-`], c + g.grumble(p, d, g.DAY));
          if (n < s.most && nn < g.MAX_NIGHTS && !night) rec(p + 1, days, 1, [...acc, `${n + 1}${nn + 1}n`], c + g.grumble(p, d, g.NIGHT));
        };
        rec(0, 0, 0, [], cost);
      }
      states = next;
    }
    return states.size ? Math.min(...states.values()) : claimed ?? null;
  },
  battery(g, s) {
    let best = Array.from({ length: s.size + 1 }, (_, e) => (e ? -Infinity : 0));
    s.prices.forEach((_, h) => {
      best = best.map((v, e) => Math.max(v, e ? best[e - 1] + g.cash(s, h, g.BUY) : -Infinity, e < s.size ? best[e + 1] + g.cash(s, h, g.SELL) : -Infinity));
    });
    return Math.max(...best);
  },
  blend(g, s) {
    // The best recipe sits on a corner: try every way of making 5 limits tight, plus "adds up to 1".
    const n = s.foods.length;
    const rows = s.foods.map((_, i) => ({ a: s.foods.map((_f, k) => (k === i ? 1 : 0)), b: 0, dir: 1 }));
    for (const l of s.limits) {
      const a = s.foods.map((f) => f[l.id]);
      if (l.min !== undefined) rows.push({ a, b: l.min, dir: 1 });
      if (l.max !== undefined) rows.push({ a, b: l.max, dir: -1 });
    }
    let best = null;
    const pick = (from, chosen) => {
      if (chosen.length === n - 1) {
        const x = gauss([...chosen.map((r) => [...r.a, r.b]), [...s.foods.map(() => 1), 1]]);
        if (x && rows.every((r) => r.dir * (r.a.reduce((t, c, i) => t + c * x[i], 0) - r.b) >= -1e-7)) {
          const cost = x.reduce((t, w, i) => t + w * s.foods[i].price, 0);
          if (best === null || cost < best) best = cost;
        }
        return;
      }
      for (let i = from; i < rows.length; i++) pick(i + 1, [...chosen, rows[i]]);
    };
    pick(0, []);
    return best;
  },
  tickets(g, s) {
    const [e, st, v] = g.TICKETS;
    let best = -Infinity;
    for (let a = e.min; a <= e.max; a++) for (let b = st.min; b <= st.max; b++) for (let c = v.min; c <= v.max; c += 2) {
      const d = g.demand([a, b, c]);
      const crowd = d[0] + d[1] + d[2];
      if (d[0] < 0 || d[1] < 0 || d[2] < 0 || crowd > s.places + g.STAND_PLACES) continue;
      best = Math.max(best, d[0] * a + d[1] * b + d[2] * c - (crowd > s.places ? s.stand : 0));
    }
    return best;
  },
  promises(g, s) {
    const clashes = subsets(s.promises.length).filter((k) => !g.canCoexist(s, k));
    const minimal = clashes.filter((k) => k.every((on, i) => !on || g.canCoexist(s, k.map((x, j) => x && j !== i))));
    assert.equal(minimal.length, 1, `case "${s.title}" must have exactly one smallest clash`);
    return minimal[0].filter(Boolean).length;
  },
};
function bestOf(g, s, plans) {
  const ok = plans.map((p) => g.score(s, p)).filter(feasible).map((x) => x.value);
  return ok.length ? Math[g.goal.dir](...ok) : null;
}
function gauss(m) {
  const n = m.length;
  for (let c = 0; c < n; c++) {
    let p = c;
    for (let r = c + 1; r < n; r++) if (Math.abs(m[r][c]) > Math.abs(m[p][c])) p = r;
    if (Math.abs(m[p][c]) < 1e-10) return null;
    [m[c], m[p]] = [m[p], m[c]];
    for (let r = 0; r < n; r++) if (r !== c) { const f = m[r][c] / m[c][c]; if (f) for (let k = c; k <= n; k++) m[r][k] -= f * m[c][k]; }
  }
  return m.map((r, i) => r[n] / r[i]);
}

for (const id of GAME_IDS) {
  const g = games[id];
  test(`${id}: Kortral's plan is feasible and matches an exact method`, async (t) => {
    let slowest = 0;
    let ruleWorst = 0;
    for (const knobs of settings(g)) {
      const at = `${id} ${JSON.stringify(knobs)}`;
      const s = g.scenario(knobs);
      const answer = await solveGame(g, s, run);
      slowest = Math.max(slowest, answer.ms ?? 0);
      if (!answer.plan) {
        assert.equal(answer.status, "Infeasible", `${at}: no plan but status ${answer.status}`);
        assert.equal(exact[id](g, s, null), null, `${at}: claimed infeasible, but a plan exists`);
        continue;
      }
      assert.equal(answer.status, "Optimal", `${at}: expected a proof, got ${answer.status}`);
      const mine = g.score(s, answer.plan);
      assert.ok(feasible(mine), `${at}: Kortral's plan breaks a rule: ${JSON.stringify(mine.rules)}`);
      const best = exact[id](g, s, id === "rota" ? mine.value : undefined);
      const slack = id === "tickets" ? 1 : 1e-4 * Math.max(1, Math.abs(best));
      if (id === "tickets") assert.ok(mine.value >= best - slack, `${at}: grid search found ${best}, Kortral ${mine.value}`);
      else assert.ok(Math.abs(mine.value - best) <= slack, `${at}: Kortral ${mine.value}, exact ${best}`);
      const thumb = g.score(s, g.rule(s));
      if (feasible(thumb)) ruleWorst = Math.max(ruleWorst, gap(g.goal, thumb.value, mine.value));
      for (const x of g.extras?.(s) ?? []) assert.ok((await solveGame(g, x.scenario, run)).plan, `${at}: extra "${x.label}" failed`);
      assert.ok(g.insight(s, answer.plan).length > 40);
    }
    const s = g.scenario(defaults(g));
    const answer = await solveGame(g, s, run);
    const best = g.score(s, answer.plan).value;
    const thumb = g.score(s, g.rule(s));
    assert.ok(feasible(thumb), `${id}: the rule of thumb must be a legal plan at the default settings: ${JSON.stringify(thumb.rules)}`);
    assert.ok(gap(g.goal, thumb.value, best) > 0.02, `${id}: the rule of thumb is too good to be a lesson`);
    assert.ok(!feasible(g.score(s, g.empty(s))) || g.score(s, g.empty(s)).value < best, `${id}: an empty plan must not win`);
    t.diagnostic(`default: rule of thumb ${g.goal.format(thumb.value)}, Kortral ${g.goal.format(best)}, gap ${(gap(g.goal, thumb.value, best) * 100).toFixed(1)}%, slowest solve ${slowest.toFixed(0)} ms`);
  });
}

test("promises: the repair for each culprit really makes the week possible", async () => {
  const g = games.promises;
  for (let file = 1; file <= 3; file++) {
    const s = g.scenario({ file });
    const { plan } = await solveGame(g, s, run);
    for (const [i, on] of plan.accused.entries()) {
      if (!on) continue;
      const give = (await run(g.repair(s, i))).objective;
      assert.ok(give > 0, `${s.title}: ${s.promises[i].who} should need to give way`);
      const fixed = { ...s, promises: s.promises.map((p, k) => (k === i ? { ...p, b: p.b + (p.op === "<=" ? give : -give) * 1.0001 } : p)) };
      assert.ok(g.canCoexist(fixed, s.promises.map(() => true)), `${s.title}: relaxing ${s.promises[i].who} by ${give} is not enough`);
    }
  }
});

const cli = process.env.KORTRAL_CLI ?? new URL("../../target/release/kortral", import.meta.url).pathname;
test("the command-line recipe on every page gives the same answer as the browser", { skip: !fs.existsSync(cli) && "native kortral binary not built" }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "kortral-site-"));
  try {
    for (const id of GAME_IDS) {
      const g = games[id], s = g.scenario(defaults(g)), request = g.request(s);
      const { cliFile, args } = recipe(id, s, request);
      fs.writeFileSync(path.join(dir, cliFile.name), cliFile.text);
      const done = spawnSync(cli, args, { cwd: dir, encoding: "utf8" });
      assert.equal(done.status, 0, `${id}: kortral ${args.join(" ")} failed: ${done.stderr}`);
      const native = JSON.parse(done.stdout), web = await run(request);
      const value = (r) => r.objective ?? r.objectives?.[0] ?? r.total_distance ?? r.rows?.length ?? r.conflicting_constraints?.length;
      assert.ok(Number.isFinite(value(web)), `${id}: no value in the browser answer`);
      assert.ok(Math.abs(value(native) - value(web)) <= 1e-3 * Math.max(1, Math.abs(value(web))), `${id}: native ${value(native)}, browser ${value(web)}`);
    }
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
});
