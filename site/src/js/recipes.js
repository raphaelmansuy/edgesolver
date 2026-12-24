// Turns a game scenario into files and commands people can run themselves.
const KINDS = {
  lp: { ext: "lp", method: "solveLp" },
  fzn: { ext: "fzn", method: "solveFzn" },
  hxm: { ext: "hxm", method: "solveHxm" },
  "vrp-json": { ext: "json", method: "solveVrp" },
  iis: { ext: "json", method: "computeIis" },
};
const FIELD = { fzn: "answer.values", "vrp-json": "answer.routes", iis: "answer.rows" };

/** The command line uses friendlier, named JSON for routing and conflict checks. */
function named(action, s) {
  if (action === "vrp-json") {
    const at = (i) => ({ name: s.names[i], x: s.coords[i][0], y: s.coords[i][1] });
    return { depot: at(0), capacity: s.capacity, customers: s.demands.map((demand, i) => ({ ...at(i + 1), demand })), time_limit_ms: 400 };
  }
  return {
    variables: s.vars.map((name) => ({ name, type: "continuous", lb: 0, ub: 1e6 })),
    constraints: s.promises.map((p, i) => ({ name: `${p.who} (${i + 1})`, terms: Object.fromEntries(p.a.map((x, j) => [s.vars[j], x]).filter(([, x]) => x)), sense: p.op, rhs: p.b })),
    objective: { sense: "min", terms: {} },
  };
}
const rows = (o) => `{\n${Object.entries(o).map(([k, v]) => `  "${k}": ${Array.isArray(v) ? `[\n${v.map((x) => `    ${JSON.stringify(x)}`).join(",\n")}\n  ]` : JSON.stringify(v)}`).join(",\n")}\n}`;

export function recipe(slug, scenario, request) {
  const kind = KINDS[request.action];
  const file = `${slug}.${kind.ext}`;
  const seconds = Math.ceil(request.timeLimitMs / 1000);
  const piped = request.action === "vrp-json" || request.action === "iis";
  const cliFile = piped ? { name: file, text: rows(named(request.action, scenario)) } : { name: file, text: request.source };
  const args = request.action === "vrp-json" ? ["--solve-vrp", file] : request.action === "iis" ? ["--solve-json", file, "--iis"] : [file, `hxTimeLimit=${seconds}`];
  return {
    file: { name: file, text: request.source },
    cliFile,
    args,
    cli: piped ? `# 1. Save this as ${file}\n${cliFile.text}\n\n# 2. Run it\nkortral ${args.join(" ")}` : `# 1. Save the model from the first tab as ${file}\n\n# 2. Run it\nkortral ${args.join(" ")}`,
    js: `import { Kortral } from "./kortral.js";

const solver = await Kortral.load("./kortral_wasm.wasm");
const model  = await (await fetch("./${file}")).text();

const answer = solver.${kind.method}(model, { timeLimitMs: ${request.timeLimitMs} });
console.log(answer.status ?? "done", ${FIELD[request.action] ?? "answer.decisions"});`,
  };
}
