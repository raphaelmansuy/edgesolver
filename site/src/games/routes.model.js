// Delivery routes (capacitated vehicle routing).
const STOPS = [
  ["Bakery", 14, 16, 3], ["School", 30, 9, 4], ["Florist", 45, 17, 2], ["Clinic", 71, 10, 3],
  ["Hotel", 90, 19, 5], ["Bookshop", 84, 38, 2], ["Gym", 91, 58, 3], ["Café", 66, 60, 2],
  ["Vet", 41, 63, 4], ["Pharmacy", 21, 55, 3], ["Library", 9, 41, 2],
];
const DEPOT = [50, 36];
export const MAX_VANS = 5;

export const knobs = [
  { id: "capacity", label: "Crates each van can carry", min: 9, max: 16, step: 1, value: 12, unit: "crates" },
];
export const goal = { dir: "min", label: "Distance driven", format: (v) => `${v.toFixed(1)} km` };

export function scenario({ capacity }) {
  return {
    capacity,
    names: ["Depot", ...STOPS.map((s) => s[0])],
    coords: [DEPOT, ...STOPS.map((s) => [s[1], s[2]])],
    demands: STOPS.map((s) => s[3]),
  };
}

export const distance = (s, i, j) =>
  Math.hypot(s.coords[i][0] - s.coords[j][0], s.coords[i][1] - s.coords[j][1]);
export const routeLength = (s, route) =>
  route.length ? [0, ...route, 0].reduce((sum, stop, k, all) => (k ? sum + distance(s, all[k - 1], stop) : 0), 0) : 0;
export const routeLoad = (s, route) => route.reduce((sum, i) => sum + s.demands[i - 1], 0);

export const empty = () => ({ routes: Array.from({ length: MAX_VANS }, () => []) });

/** Rule of thumb: always drive to the nearest stop that still fits, go home when nothing fits. */
export function rule(s) {
  const left = new Set(s.demands.map((_, i) => i + 1));
  const routes = [];
  while (left.size) {
    const route = [];
    let at = 0;
    let load = 0;
    for (;;) {
      const next = [...left]
        .filter((i) => load + s.demands[i - 1] <= s.capacity)
        .sort((a, b) => distance(s, at, a) - distance(s, at, b))[0];
      if (!next) break;
      route.push(next);
      left.delete(next);
      load += s.demands[next - 1];
      at = next;
    }
    routes.push(route);
  }
  return pad(routes);
}

const pad = (routes) => ({
  routes: [...routes, ...Array.from({ length: Math.max(0, MAX_VANS - routes.length) }, () => [])],
});

export function score(s, plan) {
  const visited = plan.routes.flat();
  const missing = s.demands.length - new Set(visited).size;
  const over = plan.routes.filter((r) => routeLoad(s, r) > s.capacity).length;
  return {
    value: plan.routes.reduce((sum, r) => sum + routeLength(s, r), 0),
    rules: [
      { text: "Every customer gets a visit", state: missing ? "todo" : "ok", note: missing ? `${missing} to go` : "all 11 served" },
      { text: `No van carries more than ${s.capacity} crates`, state: over ? "bad" : "ok", note: over ? `${over} van${over > 1 ? "s" : ""} overloaded` : "loads fit" },
      { text: `Use at most ${MAX_VANS} vans`, state: plan.routes.filter((r) => r.length).length <= MAX_VANS ? "ok" : "bad", note: `${plan.routes.filter((r) => r.length).length} in use` },
    ],
  };
}

export function request(s) {
  return {
    action: "vrp-json",
    language: "Routing JSON",
    source: JSON.stringify({ capacity: s.capacity, demands: s.demands, coords: s.coords })
      .replace('{"capacity"', '{\n  "capacity"').replace(',"demands"', ',\n  "demands"')
      .replace(',"coords"', ',\n  "coords"').replace(/\}$/, "\n}"),
    timeLimitMs: 400,
  };
}

/** Every van load that fits, each with its shortest round trip (dynamic programming over stops). */
export function allRoutes(s) {
  const n = s.demands.length;
  const size = 1 << n;
  const best = Array.from({ length: size }, () => null);
  const load = new Int32Array(size);
  const out = [];
  for (let set = 1; set < size; set++) {
    const low = 31 - Math.clz32(set & -set);
    load[set] = load[set & (set - 1)] + s.demands[low];
    if (load[set] > s.capacity) continue;
    const row = new Array(n).fill(null);
    for (let last = 0; last < n; last++) {
      if (!(set >> last & 1)) continue;
      const rest = set ^ (1 << last);
      if (!rest) row[last] = { d: distance(s, 0, last + 1), path: [last + 1] };
      else
        for (let p = 0; p < n; p++) {
          const prev = rest >> p & 1 ? best[rest][p] : null;
          if (!prev) continue;
          const d = prev.d + distance(s, p + 1, last + 1);
          if (!row[last] || d < row[last].d) row[last] = { d, path: [...prev.path, last + 1] };
        }
    }
    best[set] = row;
    let pick = null;
    row.forEach((r, last) => {
      if (!r) return;
      const d = r.d + distance(s, last + 1, 0);
      if (!pick || d < pick.d) pick = { d, path: r.path };
    });
    out.push({ set, ...pick });
  }
  return out;
}

/** Second model: pick the cheapest collection of ready-made round trips. This one carries a proof. */
export function proof(s) {
  const routes = allRoutes(s);
  const cover = s.demands.map((_, i) => {
    const terms = routes.map((r, k) => (r.set >> i & 1 ? `trip${k}` : null)).filter(Boolean);
    return ` visit_${s.names[i + 1].normalize("NFD").replace(/[^A-Za-z]/g, "")}: ${terms.join(" + ")} = 1`;
  });
  return {
    action: "lp",
    language: "LP file",
    source: `Minimize\n km: ${routes.map((r, k) => `${r.d.toFixed(4)} trip${k}`).join(" + ")}\nSubject To\n${cover.join("\n")}\n vans: ${routes.map((_, k) => `trip${k}`).join(" + ")} <= ${MAX_VANS}\nBinary\n ${routes.map((_, k) => `trip${k}`).join(" ")}\nEnd`,
    timeLimitMs: 4000,
    note: `${routes.length} possible round trips`,
  };
}
export function decodeProof(s, result) {
  const routes = allRoutes(s);
  return pad(Object.entries(result.decisions).filter(([, v]) => v > 0.5).map(([name]) => routes[Number(name.slice(4))].path));
}

export const decode = (s, result) => pad(result.routes.filter((r) => r.length));

export const insight = (s, plan) => {
  const used = plan.routes.filter((r) => r.length);
  const full = used.map((r) => routeLoad(s, r));
  return `Kortral sends ${used.length} vans carrying ${full.join(", ")} crates. Good routes tend to look like petals on a flower: each van keeps to its own side of town. The nearest-stop habit does well at first, then leaves scattered customers for the last van.`;
};
