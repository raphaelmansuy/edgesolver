// Keeps the documents honest: links, names, pictures, runnable examples, and the tool reference.
//   node --test site/test/docs.test.mjs
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const read = (f) => fs.readFileSync(path.join(root, f), "utf8");
const list = (dir) => fs.readdirSync(path.join(root, dir)).filter((f) => f.endsWith(".md")).map((f) => `${dir}/${f}`);
const DOCS = [
  "README.md", "AGENTS.md", "CONTRIBUTING.md", "SECURITY.md", "LICENSING.md", "llms.txt", "data/README.md", "site/README.md",
  "bindings/wasm/README.md", "editors/vscode-hxm/README.md", "specs/README.md", "skills/kortral/SKILL.md", ".github/PULL_REQUEST_TEMPLATE.md",
  ...list("docs"), ...list("docs/articles"), ...list("skills/kortral/references"),
];
const prose = (t) => t.replace(/```[\s\S]*?```/g, "").replace(/`[^`\n]*`/g, "");
const headings = (f) => new Set([...read(f).replace(/```[\s\S]*?```/g, "").matchAll(/^#+ (.*)$/gm)].map(([, h]) =>
  h.trim().replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[`*]/g, "").toLowerCase().replace(/[^\p{L}\p{N}_\- ]/gu, "").replace(/ /g, "-")));
const blocks = (f, lang) => [...read(f).matchAll(new RegExp("```" + lang + "\\n([\\s\\S]*?)```", "g"))].map((m) => m[1]);

test("every link, anchor and picture in the documents exists", () => {
  const broken = [];
  for (const f of DOCS) {
    for (const [, ref] of prose(read(f).replace(/\[`([^`\n]*)`\]/g, "[$1]")).matchAll(/\]\(<?([^)\s>]+)>?\)/g)) {
      if (/^(https?:|mailto:)/.test(ref)) continue;
      const [file, anchor] = ref.split("#");
      const to = file ? path.normalize(path.join(path.dirname(f), file)) : f;
      if (!fs.existsSync(path.join(root, to))) broken.push(`${f}: ${ref}`);
      else if (anchor && to.endsWith(".md") && !headings(to).has(anchor)) broken.push(`${f}: ${ref} (no such section)`);
    }
  }
  assert.deepEqual(broken, []);
});

test("every picture has a description and every picture file is used", () => {
  const all = DOCS.map(read).join("\n");
  assert.deepEqual([...all.matchAll(/!\[\s*\]\([^)]*\)/g)].map((m) => m[0]), []);
  const unused = fs.readdirSync(path.join(root, "docs/images")).filter((f) => !all.includes(`images/${f}`));
  assert.deepEqual(unused, []);
});

test("the illustrated PDF is linked from the README and published with the site", () => {
  const pdf = "docs/kortral-ai-agent-guide.pdf";
  assert.ok(fs.readFileSync(path.join(root, pdf)).subarray(0, 5).equals(Buffer.from("%PDF-")));
  assert.ok(read("README.md").includes(`](${pdf})`));
  assert.ok(read("site/pages.mjs").includes("assets/kortral-ai-agent-guide.pdf"));
  assert.ok(read("site/build.mjs").includes("../docs/kortral-ai-agent-guide.pdf"));
});

test("only the current product name is used", () => {
  const old = /edge[-_ ]?solver|\b(lib)?zz(?![a-z])/i;
  const tracked = spawnSync("git", ["ls-files"], { cwd: root, encoding: "utf8" }).stdout.split("\n").filter(Boolean);
  // Raw records keep the name of their time. Some scripts match labels inside those records.
  const record = /^specs\/.*\.(patch|csv|txt|json|jsonl|gz)$|^scripts\/|^site\/test\/docs\.test\.mjs$|\.(png|jpg|woff2|pdf)$/;
  const hits = [...new Set([...tracked, ...DOCS])].filter((f) => !record.test(f) && fs.existsSync(path.join(root, f)) && old.test(read(f)));
  assert.deepEqual(hits, []);
});

const cli = process.env.KORTRAL_CLI ?? path.join(root, "target/release/kortral");
const skip = !fs.existsSync(cli) && "native kortral binary not built";
const call = (args, input) => {
  const r = spawnSync(cli, args, { input, encoding: "utf8" });
  assert.equal(r.status, 0, `kortral ${args.join(" ")}: ${r.stderr}`);
  return JSON.parse(r.stdout);
};

test("every complete JSON example in the documents can be solved", { skip }, () => {
  let models = 0;
  for (const f of DOCS) {
    for (const text of blocks(f, "json")) {
      if (/"variables"\s*:/.test(text)) {
        const r = call(["--solve-json", "-"], text);
        assert.equal(r.status, "Optimal", `${f}: ${text}`);
        assert.deepEqual([r.objective, r.values.tables, r.values.chairs], [2600, 20, 60], `${f}: the joiner's answer`);
        models++;
      } else if (/"customers"\s*:/.test(text)) {
        assert.equal(call(["--solve-vrp", "-"], text).verified, true, f);
        models++;
      }
    }
  }
  assert.ok(models >= 5, `only ${models} examples found`);
});

test("the AI agent scenarios: files are current, plans are legal, and the numbers in the text are true", { skip }, () => {
  const text = read("docs/ai-agent-scenarios.md");
  const file = (n) => path.join(root, `examples/agents/${n}.json`);
  const usd = (v) => `$${Math.round(v).toLocaleString("en-US")}`;
  const said = (...all) => all.forEach((s) => assert.ok(text.includes(s), `the scenarios should say "${s}"`));
  const before = Object.fromEntries(fs.readdirSync(path.join(root, "examples/agents")).filter((f) => f.includes(".")).map((f) => [f, read(`examples/agents/${f}`)]));
  assert.equal(spawnSync("python3", [path.join(root, "examples/agents/make.py")]).status, 0);
  for (const [f, was] of Object.entries(before)) assert.equal(read(`examples/agents/${f}`), was, `${f} is out of date: run examples/agents/make.py`);
  const solve = (n) => { const r = call(["--solve-json", file(n)]); assert.equal(r.status, "Optimal", n); assert.ok(r.violation <= 1e-6, n); return r; };

  const [today, buy, keep] = ["buying-today", "buying", "buying-keep-kartona"].map((n) => solve(n).objective);
  said(usd(today), usd(buy), usd(keep), usd(today - buy), usd(keep - buy), usd(today - keep), usd(solve("buying").values.saved));
  const [desk, best] = ["help-desk-today", "help-desk"].map((n) => solve(n).objective);
  const spare = solve("help-desk-one-spare").objective;
  said(usd(desk), usd(best), usd(desk - best), usd(spare), usd(desk - spare));

  assert.equal(call(["--solve-json", file("rush-order")]).status, "Infeasible");
  const clash = call(["--solve-json", file("rush-order"), "--iis"]);
  assert.equal(clash.verified_minimal, true);
  assert.equal(clash.conflicting_constraints.length, 5);
  said(...clash.conflicting_constraints.map((c) => `\`${c.name}\``));
  const rush = solve("rush-order-overtime");
  said(usd(rush.objective), usd(4500 - rush.objective), `$${rush.shadow_prices.rush_order_acme.toFixed(2)}`, `${(rush.objective / 95).toFixed(1)} hours`);

  const points = call(["--pareto-json", file("freight")]).pareto_points;
  assert.equal(points.length, 5);
  said(...points.map((p) => usd(p.primary_objective)), ...points.map((p) => `${(p.secondary_objective / 1000).toFixed(1)} t`), usd(points[2].primary_objective - points[0].primary_objective));

  const van = call(["--solve-vrp", file("broken-van")]);
  assert.equal(van.verified, true);
  said(`${Math.round(van.total_distance)} km`);
  assert.ok(van.total_distance >= 410.2, "shorter than the proven shortest");
});

test("the recorded AI trials still score what the PDF guide says", () => {
  const r = spawnSync("python3", [path.join(root, "examples/agents/check_trials.py"), "--json"], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  const trials = JSON.parse(r.stdout);
  const group = (c, model, kortral) => trials.filter((t) => t.case === c && t.model === model && t.kortral === kortral);
  assert.ok(trials.every((t) => t.broken.length === 0));
  for (const c of ["shortage", "orderbook", "workshop"]) assert.equal(group(c, "Claude Opus 5.6", false).filter((t) => t.best).length, 5, c);
  for (const c of ["orderbook", "workshop"]) assert.equal(group(c, "Claude Opus 5.6", true).filter((t) => t.best).length, 5, c);
  assert.equal(group("delivery-day", "Claude Opus 5.6", false).filter((t) => t.best).length, 2);
  const light = group("orderbook", "GPT-6 Luna", false);
  assert.equal(light.filter((t) => t.score < 0).length, 4);
  assert.ok(light.every((t) => t.claimed !== t.score));
});

test("every HXM and FlatZinc example in the language guide can be solved", { skip }, () => {
  const dir = fs.mkdtempSync(path.join(root, "target/docs-test-"));
  try {
    const best = blocks("skills/kortral/references/hxm-guide.md", "text").map((text, i) => {
      const file = path.join(dir, `example${i}.${text.includes("function model") ? "hxm" : "fzn"}`);
      fs.writeFileSync(file, text);
      const r = call([file, "hxTimeLimit=5"]);
      assert.equal(r.status, "Optimal", text);
      return r.objectives[0];
    });
    [47, 9.8, 12, 8].forEach((want, i) => assert.ok(Math.abs(best[i] - want) < 0.01, `example ${i + 1}: ${best[i]}, the guide says ${want}`));
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
});

test("the tool reference lists every tool, every input and every limit", { skip }, async () => {
  const server = spawn(cli, ["--mcp"]);
  let out = "";
  const reply = new Promise((resolve) => server.stdout.on("data", (d) => { out += d; if (out.includes("\n")) resolve(JSON.parse(out.slice(0, out.indexOf("\n")))); }));
  server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list", params: {} })}\n`);
  const { tools } = (await reply).result;
  server.kill();
  const doc = read("skills/kortral/references/schemas.md");
  const section = (name) => doc.split(/^## /m).find((s) => s.startsWith(`\`${name}\``)) ?? "";
  const base = section("kortral_solve_model") + doc.split(/^## /m)[0];
  for (const t of tools) {
    assert.ok(section(t.name), `${t.name} has no section`);
    assert.ok(read("docs/ai-agents.md").includes(t.name), `${t.name} is missing in the agent guide`);
    assert.ok(t.description.length < 420, `${t.name}: keep the description short`);
    for (const field of Object.keys(t.inputSchema.properties ?? {})) assert.ok((section(t.name) + base).includes(`\`${field}\``), `${t.name}: input ${field} is not described`);
    for (const field of t.outputSchema.required ?? []) assert.ok((section(t.name) + base).includes(field), `${t.name}: output ${field} is not described`);
  }
  const limits = call(["--capabilities"]);
  for (const n of [limits.default_time_limit_ms, limits.max_time_limit_ms]) assert.ok(doc.includes(n.toLocaleString("en-US")), `the limit ${n} is not in the reference`);
  const answer = call(["--solve-json", "-", "--slacks"], blocks("skills/kortral/references/schemas.md", "json")[0]);
  const shown = JSON.parse(blocks("skills/kortral/references/schemas.md", "json")[1]);
  assert.deepEqual(Object.keys(shown).sort(), Object.keys(answer).sort(), "the example answer must show the real fields");
});
