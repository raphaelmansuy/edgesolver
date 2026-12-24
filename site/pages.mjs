// HTML for every page. Called by build.mjs with facts measured by running Kortral itself.
import { lot, town } from "./src/js/art.js";
import { AREAS, CONTENT, VALUES } from "./src/games/content.js";
import { GAME_IDS } from "./src/games/index.js";
import { JOINER } from "./src/js/joiner.js";

export const REPO = "https://github.com/raphaelmansuy/kortral";
export const SITE = "https://raphaelmansuy.github.io/kortral/";
const esc = (t) => String(t).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const paint = (t) => esc(t).split("\n").map((l) => (/^\s*(\\|%|#|\/\/)/.test(l) ? `<i>${l}</i>` : l)).join("\n");
const code = (t, name) => `<figure class="codebox"><figcaption>${name}</figcaption><pre class="code" tabindex="0"><code>${paint(t)}</code></pre></figure>`;
const LOGO = `<svg viewBox="0 0 40 40" aria-hidden="true"><path d="M20 3 35 11.5v17L20 37 5 28.5v-17z" fill="#1b2245"/><path d="M20 3 35 11.5 20 20 5 11.5z" fill="#ffc629"/><path d="M5 11.5 20 20v17L5 28.5z" fill="#ff6a4d"/><path d="M35 11.5 20 20v17l15-8.5z" fill="#2f6bf0"/></svg>`;

function shell({ root, path, title, description, body, cls = "", data = "", scripts = "" }) {
  const nav = [["", "Town"], ["learn/", "Learn"], ["studio/", "Studio"], ["use/", "Use it at work"]];
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}">
<link rel="canonical" href="${SITE}${path}">
<meta property="og:type" content="website"><meta property="og:title" content="${esc(title)}"><meta property="og:description" content="${esc(description)}"><meta property="og:url" content="${SITE}${path}"><meta property="og:image" content="${SITE}assets/social.png"><meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#cfeafc">
<link rel="icon" href="${root}assets/icon.svg" type="image/svg+xml">
<link rel="preload" href="${root}assets/fonts/fredoka.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${root}assets/site.css">
${scripts}
</head>
<body class="${cls}" ${data}>
<a class="skip" href="#main">Skip to the content</a>
<header class="top"><a class="logo" href="${root || "./"}">${LOGO}<span>Kortral</span></a><nav aria-label="Main">${nav.map(([href, name]) => `<a href="${root}${href || (root ? "" : "./")}" ${path === href ? 'aria-current="page"' : ""}>${name}</a>`).join("")}<a href="${REPO}">GitHub</a></nav></header>
<main id="main">${body}</main>
<footer class="foot"><div><p class="logo">${LOGO}<span>Kortral</span></p><p>A free, open-source optimiser written in Rust. Everything on this site is solved on your own device. No account, no tracking, nothing is sent anywhere.</p></div>
<nav aria-label="Games"><h2>Games</h2>${GAME_IDS.map((id) => `<a href="${root}games/${CONTENT[id].slug}/">${CONTENT[id].title}</a>`).join("")}</nav>
<nav aria-label="More"><h2>More</h2><a href="${root}learn/">Learn to model</a><a href="${root}studio/">Studio</a><a href="${root}use/">Use it at work</a><a href="${REPO}#readme">Read the docs on GitHub</a><a href="${REPO}/blob/main/LICENSING.md">Licence: AGPL or commercial</a></nav></footer>
</body>
</html>
`;
}

const card = (id, root, f) => {
  const c = CONTENT[id];
  return `<a class="card v-${c.value}" data-id="${id}" data-value="${c.value}" href="${root}games/${c.slug}/">${lot(id)}<span class="tag">${VALUES[c.value].name}</span><h4>${c.title}</h4><p>${c.question}</p><small>${f[id].short}</small><span class="earned" aria-label="Stars earned"></span></a>`;
};

export function home(f) {
  const entries = [...GAME_IDS.map((id) => ({ id, short: CONTENT[id].short, title: CONTENT[id].title, href: `games/${CONTENT[id].slug}/` })), { id: "studio", short: "Studio", title: "The Studio, where you write your own model", href: "studio/" }];
  const bars = GAME_IDS.filter((id) => f[id].percent !== null).sort((a, b) => f[b].percent - f[a].percent);
  const top = Math.max(...bars.map((id) => f[id].percent));
  return shell({
    root: "", path: "", cls: "home", title: "Kortral Town: play real business problems, then solve them",
    description: "Eleven playable business problems, from delivery routes to staff rotas. Try each one by hand, then let the open-source Kortral optimiser find the best answer in your browser.",
    scripts: `<script type="module" src="assets/js/home.js"></script>`,
    body: `<section class="hero"><div class="hero-text"><h1>Eleven business problems. Can you beat the solver?</h1><p>Every building in Kortral Town hides a decision that real companies get wrong every day. Try it by hand. Then ask Kortral, a free optimiser that runs in your browser, for the best possible answer.</p><p class="row"><a class="btn go" href="games/${CONTENT.routes.slug}/">Start with the vans</a><a class="btn" href="#games">See all the games</a></p><p id="tally" hidden></p></div>${town(entries)}</section>

<section class="wrap guide-feature"><div><h2>From messy emails to the best plan</h2><p>Read the illustrated 17-page guide: how to give ChatGPT, Claude, Pi or Grok a solver that can prove its answer. It follows a real planning problem, with all the numbers worked out.</p><p><a class="btn go" href="assets/kortral-ai-agent-guide.pdf">Read the free PDF</a></p></div><a class="guide-cover" href="assets/kortral-ai-agent-guide.pdf" aria-label="Read From messy emails to the best plan, the illustrated PDF guide"><img src="assets/kortral-guide-cover.png" width="408" height="577" alt="Illustrated cover: a robot in the middle of a town, with a proven $2,631,415 plan"></a></section>

<section class="wrap" id="games"><div class="head"><h2>What would you like to improve?</h2><p>Pick a goal. Each game takes about three minutes and explains one kind of problem from start to finish.</p></div>
<div class="filters" id="filters" role="group" aria-label="Filter games by goal"><button type="button" data-value="all" aria-pressed="true">Everything</button>${Object.entries(VALUES).map(([k, v]) => `<button type="button" class="v-${k}" data-value="${k}" aria-pressed="false">${v.name}</button>`).join("")}<span id="count" role="status">11 games</span></div>
<div class="shelves">${["move", "people", "make", "money"].map((k) => [k, AREAS[k]]).map(([k, a]) => `<div class="shelfgroup g-${k}"><div class="shelf-title"><h3>${a.name}</h3><p>${a.text}</p></div><div class="cardrow">${GAME_IDS.filter((id) => CONTENT[id].area === k).map((id) => card(id, "", f)).join("")}</div></div>`).join("")}
<div class="shelfgroup g-own"><div class="shelf-title"><h3>Your own problem</h3></div><div class="cardrow"><a class="card plainer" href="studio/">${lot("studio")}<h4>The Studio</h4><p>Write a model, or change one of ours, and solve it here.</p><small>Build your own</small></a></div></div></div>
</section>

<section class="band"><div class="wrap"><div class="head"><h2>Three questions turn a headache into a model</h2><p>Vans, nurses and batteries have little in common. Yet every game here is described to Kortral in the same three parts. Learn them once and you will start to see them everywhere.</p></div>
<div class="three"><div class="block b1"><h3>What can you decide?</h3><p>List the choices that are yours to make. How many? Yes or no? Which one goes first? When?</p><p class="eg">How many trains, robots, houses and kites to make</p></div><div class="block b2"><h3>What do you want?</h3><p>Choose one number that should be as big or as small as possible. If you want two things, decide what one is worth in terms of the other.</p><p class="eg">The most profit this week</p></div><div class="block b3"><h3>What must be true?</h3><p>Write down each rule that a plan may never break. One short line each, with the real number in it.</p><p class="eg">Use no more than 260 planks</p></div></div>
<p><a class="btn" href="learn/">Learn to write your own model</a></p></div></section>

<section class="wrap"><div class="head"><h2>What a sensible habit costs</h2><p>In each game we compare the best plan with a rule of thumb that many people really use, such as “drive to the nearest stop” or “make the most profitable product first”. This is how much worse the habit does with the starting numbers of each game.</p></div>
<ol class="cost">${bars.map((id) => `<li><a href="games/${CONTENT[id].slug}/">${CONTENT[id].title}</a><div class="v-${CONTENT[id].value}"><i style="width:${(f[id].percent / top) * 100}%"></i></div><b>${f[id].percent.toFixed(0)}%</b><small>${f[id].thumb} instead of ${f[id].best}</small></li>`).join("")}</ol>
<p class="caveat">These are small teaching examples with made-up numbers, not a forecast for your company. We measured them by running Kortral when this page was built. For results from real companies, see the source quoted in each game.</p></section>

<section class="band sun"><div class="wrap"><div class="head"><h2>Which of these did you hear last week?</h2><p>Find the sentence, and you have found the problem.</p></div>
<div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="finder"><thead><tr><th scope="col">Someone said</th><th scope="col">The problem is called</th><th scope="col">What you gain</th><th scope="col">How Kortral solves it</th></tr></thead><tbody>${[
    ["routes", "“Two of our vans were in the same street this morning.”", "Fewer kilometres, fewer vans"],
    ["depots", "“Do we really need the site in the north?”", "Lower rent and fuel together"],
    ["workshop", "“We are sold out of one thing and drowning in another.”", "More profit from the same week"],
    ["factory", "“The welder was idle all morning, and now it is swamped.”", "Orders finished sooner"],
    ["rolls", "“Look at the size of that scrap bin.”", "Less material bought"],
    ["blend", "“Soy went up again. Can we use something else?”", "A cheaper recipe that still passes"],
    ["rota", "“Why is it always me on Saturday?”", "Full cover, fewer complaints"],
    ["promises", "“Sales promised what?”", "A short, calm meeting"],
    ["battery", "“Power was free at noon and we did nothing with it.”", "Income from waiting"],
    ["projects", "“Every project is priority one.”", "More value from the same budget"],
    ["tickets", "“We sold out in an hour. Were we too cheap?”", "More income per place"],
  ].map(([id, said, gain]) => `<tr><td>${said}</td><td><a href="games/${CONTENT[id].slug}/">${CONTENT[id].title}</a></td><td>${gain}</td><td>${CONTENT[id].tech}</td></tr>`).join("")}</tbody></table></div></div></section>

<section class="wrap two"><div><h2>What Kortral does well</h2><ul class="ticks"><li>Answers in milliseconds for problems of the size you see here.</li><li>Says how sure it is. “Proven best” means that nobody can find a better plan for that model.</li><li>Explains failure. If your rules cannot all be kept, it points to the few that clash.</li><li>Runs anywhere: in a web page, on a laptop without internet, on a server, or as a tool for an AI assistant.</li></ul></div>
<div><h2>What it will not do</h2><ul class="ticks no"><li>Repair bad numbers. A perfect plan for the wrong prices is a wrong plan.</li><li>Prove everything. Very large or curved problems may end with a good plan and no proof. It tells you when that happens.</li><li>Win every race. On the hardest problems that run for hours, the big commercial solvers are still faster.</li><li>Decide for you. You choose what counts as a rule and what counts as a wish.</li></ul></div></section>`,
  });
}

export function game(id, f) {
  const c = CONTENT[id], root = "../../", at = GAME_IDS.indexOf(id);
  const next = GAME_IDS[(at + 1) % GAME_IDS.length], prev = GAME_IDS[(at + GAME_IDS.length - 1) % GAME_IDS.length];
  const [big, rest] = c.hard;
  return shell({
    root, path: `games/${c.slug}/`, cls: `game v-${c.value}`, data: `data-game="${id}" data-slug="${c.slug}"`, title: `${c.title}: play it, model it, solve it | Kortral Town`,
    description: `${c.question} ${c.intro} Then see how to model it and solve it with Kortral.`,
    scripts: `<script type="module" src="${root}assets/js/game.js"></script>`,
    body: `<section class="intro"><div>${lot(id, { cls: "badge" })}</div><div><p class="crumb"><a href="${root}#games">All games</a> ${AREAS[c.area].name}</p><h1>${c.title}</h1><p class="lead">${c.intro}</p></div></section>
<section class="table" aria-label="The game"><div class="board"><div class="boardtop"><div class="plans" id="plans" role="group" aria-label="Which plan to show"></div></div><p id="help"></p><div id="stage"><noscript><p class="oops">The game needs JavaScript. The explanation below works without it.</p></noscript></div><div class="knobbox"><h2>Change the world</h2><div id="knobs"></div></div></div><aside id="side" aria-label="Scoreboard"></aside></section>
<div class="article">
<section><h2>The problem in plain English</h2>${c.problem.map((p) => `<p>${p}</p>`).join("")}</section>
<section class="hardbox"><p class="huge">${big.replace("{patterns}", f[id].patterns ?? "")}</p><p>${rest}</p></section>
<section><h2>How to describe it to a computer</h2><p>Each row says the same thing three times: in words, in short maths, and in the text that Kortral reads.</p>
<div class="model">${c.model.map(([k, plain, math, src]) => `<div class="mrow"><h3>${k}</h3><p>${plain}</p><p class="math">${esc(math)}</p><pre><code>${esc(src)}</code></pre></div>`).join("")}</div></section>
<section><h2>How Kortral solves it</h2>${c.solve.map((p) => `<p>${p}</p>`).join("")}</section>
</div>
<section class="lab" id="code-section"><div class="labhead"><h2>The real thing, with your numbers</h2><p>This is the exact text the game sends to Kortral. It changes when you move the sliders.</p></div>
<div class="codetabs" role="tablist" aria-label="Code views">${[["model", "The model"], ["js", "In a web page"], ["cli", "On the command line"], ["answer", "Kortral’s answer"]].map(([k, n], i) => `<button type="button" role="tab" data-code="${k}" aria-selected="${!i}" aria-controls="code">${n}</button>`).join("")}</div>
<figure class="codebox live"><figcaption><span id="codename"></span><span class="tools"><button type="button" id="copy">Copy</button><a id="save" href="#code">Save the model</a><a id="studio" href="${root}studio/#${id}">Open in the Studio</a></span></figcaption><pre class="code" tabindex="0"><code id="code"></code></pre></figure></section>
<div class="article">
<section class="cols"><div><h2>To do this at work, collect</h2><ul class="ticks">${c.data.map((x) => `<li>${x}</li>`).join("")}</ul></div><div><h2>Rules you will probably add</h2><ul class="ticks plus">${c.more.map((x) => `<li>${x}</li>`).join("")}</ul></div></section>
<section class="tipbox"><h2>Before you trust the answer</h2><p>${c.tip}</p></section>
<section><h2>It has worked before</h2><blockquote><p>${c.real[0]}</p><footer><a href="${c.real[2]}">${c.real[1]}</a></footer></blockquote></section>
<section><h2>Or ask an AI assistant</h2><p>Kortral has a built-in connection for AI assistants (MCP). The assistant reads your files and writes the model, and Kortral does the arithmetic, so the numbers are computed rather than guessed. <a href="${root}use/#ai">Set it up</a>, then ask something like this:</p><p class="ask">${c.prompt}</p></section>
<section class="facts"><dl><div><dt>Kind of problem</dt><dd>${c.tech}</dd></div><div><dt>Who has it</dt><dd>${c.team}</dd></div><div><dt>What you gain</dt><dd>${VALUES[c.value].name}. ${VALUES[c.value].text}</dd></div></dl></section>
</div>
<nav class="onward" aria-label="More games"><a href="../${CONTENT[prev].slug}/">${lot(prev)}<span><small>Previous</small><b>${CONTENT[prev].title}</b></span></a><a href="../${CONTENT[next].slug}/">${lot(next)}<span><small>Next</small><b>${CONTENT[next].title}</b></span></a></nav>`,
  });
}

export function learn(f, tableAnswer) {
  const root = "../";
  const link = (id, text = CONTENT[id].title) => `<a href="${root}games/${CONTENT[id].slug}/">${text}</a>`;
  return shell({
    root, path: "learn/", cls: "doc", title: "Learn to model a business problem in five steps | Kortral",
    description: "A plain-English guide to turning a business decision into a model a computer can solve, with one worked example and no maths degree needed.",
    scripts: `<script type="module" src="${root}assets/js/learn.js"></script>`,
    body: `<div class="article wide"><h1>Turn a business problem into a model</h1><p class="lead">You do not need a maths degree. You need to say clearly what you can decide, what you want, and what must be true. This page takes one small example all the way.</p>
<section><h2>1. Tell it as a story</h2><p>A joiner makes tables and chairs. A table earns $40 and a chair $30. A table takes two hours of work, a chair takes one, and there are 100 hours this week. Each piece uses one plank, and there are 80 planks. No more than 40 tables will sell. What should she make?</p><p>If you cannot tell the story in five sentences, the problem is still too big. Cut it down until you can. You can add the rest later.</p></section>
<section><h2>2. Underline the decisions</h2><p>A decision is something you can choose tomorrow morning. Here there are two: the number of tables and the number of chairs. Profit is not a decision, because it follows from the other two. Neither is the number of planks, because she has what she has.</p>
<div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="plain"><thead><tr><th scope="col">Your question sounds like</th><th scope="col">The decision is</th><th scope="col">See it in</th></tr></thead><tbody><tr><td>How many?</td><td>A whole number</td><td>${link("workshop")}, ${link("rolls")}</td></tr><tr><td>How much?</td><td>Any amount, fractions allowed</td><td>${link("blend")}, ${link("tickets")}</td></tr><tr><td>Do we or don’t we?</td><td>Yes or no, written as 1 or 0</td><td>${link("projects")}, ${link("depots")}</td></tr><tr><td>Who gets which?</td><td>Yes or no for every pair</td><td>${link("rota")}</td></tr><tr><td>In what order, or when?</td><td>A start time, or a place in a list</td><td>${link("factory")}, ${link("routes")}</td></tr></tbody></table></div></section>
<section><h2>3. Pick one goal</h2><p>Here it is easy: the most profit, which is 40 times the tables plus 30 times the chairs.</p><p>Real life often has two goals, such as low cost and happy staff. A solver needs one number, so you have three honest options. Put a price on the second goal, as ${link("rota", "the hospital rota")} does with grumble points. Turn it into a rule, such as “at most 5 points”. Or solve several times with different limits, and look at the trade-off with your team.</p></section>
<section><h2>4. Write the rules</h2><p>Each rule compares something you use with something you have. Read each one aloud. If it does not sound like a sentence, it is probably wrong.</p>
<div class="model">${[["Work", "Hours used are at most 100.", "2 × tables + chairs ≤ 100", "work: 2 tables + chairs <= 100"], ["Wood", "Planks used are at most 80.", "tables + chairs ≤ 80", "wood: tables + chairs <= 80"], ["Demand", "No more than 40 tables.", "tables ≤ 40", "0 <= tables <= 40"]].map(([k, a, b, d]) => `<div class="mrow"><h3>${k}</h3><p>${a}</p><p class="math">${b}</p><pre><code>${esc(d)}</code></pre></div>`).join("")}</div>
<h3>Five sentences that cover most rules</h3>
<div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="plain"><thead><tr><th scope="col">In words</th><th scope="col">In a model</th></tr></thead><tbody><tr><td>We cannot use more than we have</td><td><code>2 tables + chairs &lt;= 100</code></td></tr><tr><td>Everyone must be served exactly once</td><td><code>from_north + from_south = 1</code></td></tr><tr><td>Only if it is switched on</td><td><code>from_north - open_north &lt;= 0</code></td></tr><tr><td>One or the other, not both</td><td><code>store + popup &lt;= 1</code></td></tr><tr><td>What I have now is what I had, plus in, minus out</td><td><code>stock2 - stock1 - bought2 + sold2 = 0</code></td></tr></tbody></table></div></section>
<section id="picture"><h2>5. See what the solver sees</h2><p>With two decisions we can draw the whole problem. Every point is a plan: so many tables, so many chairs. Each rule cuts away a side. What is left, in colour, is every plan that keeps all the rules.</p><p>The yellow line joins all plans with the same profit. Slide it up. The last point it touches before leaving the coloured area is the best plan.</p>
<div class="plot"><svg id="plot" viewBox="0 0 560 420" role="img" aria-label="Chart of tables against chairs. The best plan is 20 tables and 60 chairs."></svg><label class="knob"><span>Profit</span><input id="profit" type="range" min="0" max="3200" step="20" value="1200"><output id="profit-out"></output></label><p id="plot-says" role="status"></p></div>
<p>When all rules and the goal are straight lines, a best plan always sits in a corner. A solver can walk from corner to corner and ignore everything in between, which is why it is so fast. Whole numbers and curves need extra searching on top of that. With 5,000 decisions nobody can draw the picture, but the idea stays the same.</p></section>
<section><h2>The finished model</h2>${code(JOINER, "joiner.lp")}<p>Kortral answers: ${tableAnswer.tables} tables, ${tableAnswer.chairs} chairs, $${tableAnswer.profit.toLocaleString("en-US")} profit, status “Optimal”. The word <code>General</code> says that both must be whole numbers.</p></section>
<section><h2>How to read the answer</h2><dl class="meaning"><div><dt>Optimal</dt><dd>Proven. No plan that keeps your rules can do better.</dd></div><div><dt>Feasible</dt><dd>A plan that keeps all the rules, without proof that it is the best. Look at the gap between the score and the bound. A gap of 1% means you could gain 1% at most by searching longer.</dd></div><div><dt>Infeasible</dt><dd>Your rules contradict each other. Ask for the smallest conflict, as in ${link("promises", "the detective game")}.</dd></div><div><dt>Unbounded</dt><dd>The goal can grow forever. You forgot a limit.</dd></div></dl></section>
<section><h2>Mistakes everybody makes once</h2><ul class="ticks no"><li><b>Making wishes into rules.</b> If everything is a must, nothing is possible. Keep “must” for laws, physics and signed contracts.</li><li><b>Mixing units.</b> Hours in one line and minutes in the next will give you a beautiful, wrong plan.</li><li><b>Using a giant number for “no limit”.</b> Write 500 if 500 is the most you could ever sell. Tight limits make solving faster and answers more reliable.</li><li><b>Starting with the full company.</b> Model one depot, one week, one team. Check the answer with someone who does the job. Then grow.</li><li><b>Believing the first answer.</b> It will look strange, because a rule is missing that everyone knows and nobody told you. Add it and solve again. This is the normal way to work.</li></ul></section>
<section><h2>Your turn</h2><p>Open the model in the Studio, change a number, and solve it. Then write three lines about your own work.</p><p class="row"><a class="btn go" href="${root}studio/#joiner">Open the joiner’s model</a><a class="btn" href="${root}#games">Back to the games</a></p></section></div>`,
  });
}

export function studio() {
  const root = "../";
  return shell({
    root, path: "studio/", cls: "studio", title: "Studio: write and solve your own model | Kortral",
    description: "Paste or write an optimisation model and solve it in your browser with Kortral. Nothing is uploaded.",
    scripts: `<script type="module" src="${root}assets/js/studio.js"></script>`,
    body: `<div class="studio-head"><div>${lot("studio", { cls: "badge" })}</div><div><h1>The Studio</h1><p>Start from one of the games, change anything, and solve. Your model never leaves this device.</p></div></div>
<div class="bench"><section><div class="benchbar"><label>Start from <select id="example"><option value="joiner">The joiner, from the Learn page</option>${GAME_IDS.map((id) => `<option value="${id}">${CONTENT[id].title}</option>`).join("")}</select></label><label>Format <select id="format"><option value="lp">LP file</option><option value="hxm">HXM</option><option value="fzn">FlatZinc</option><option value="mps">MPS file</option><option value="nl">NL file</option><option value="json-model">Matrix JSON</option><option value="iis">Find the conflict (JSON)</option><option value="vrp-json">Routing JSON</option></select></label><label class="filebtn">Open a file<input type="file" id="file" accept=".lp,.mps,.hxm,.fzn,.nl,.json,.txt"></label></div><label class="sr" for="editor">Model</label><textarea id="editor" spellcheck="false" autocapitalize="off" autocomplete="off"></textarea><div class="benchbar"><label>Stop after <input type="number" id="seconds" value="5" min="0.1" max="120" step="0.5"> seconds</label><button type="button" class="btn go" id="run">Solve</button><button type="button" class="btn" id="halt" hidden>Stop</button><span id="ready" role="status">Getting the solver ready…</span></div></section><section id="out" aria-live="polite"><p class="wait">The answer will appear here. You can also press Ctrl or ⌘ + Enter.</p></section></div>
<div class="article wide"><section><h2>Which format should I use?</h2><div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="plain"><thead><tr><th scope="col">If your problem has</th><th scope="col">Use</th><th scope="col">Because</th></tr></thead><tbody><tr><td>Amounts and yes-or-no choices, with straight sums</td><td>LP file</td><td>It is easy to read and covers most business problems.</td></tr><tr><td>Curves, such as price times demand</td><td>HXM</td><td>You can write formulas, loops and conditions.</td></tr><tr><td>Orders, start times, “one at a time”</td><td>FlatZinc</td><td>It has ready-made rules for schedules.</td></tr><tr><td>Vehicles and stops</td><td>Routing JSON</td><td>You only give places, loads and capacity.</td></tr><tr><td>A file from another solver</td><td>MPS or NL</td><td>Most tools can export one of these.</td></tr></tbody></table></div></section></div>`,
  });
}

export function use(size) {
  const root = "../";
  return shell({
    root, path: "use/", cls: "doc", title: "Use Kortral at work: browser, command line, Python and AI | Kortral",
    description: "How to install and run Kortral in a web page, on the command line, from Python or as a tool for an AI assistant, and what to know before you rely on it.",
    body: `<div class="article wide"><h1>Use Kortral at work</h1><p class="lead">There is one engine and several doors. Choose the one that fits how you already work.</p>
<div class="doors"><a href="#web"><b>A web page</b>For tools your team opens in a browser</a><a href="#cli"><b>The command line</b>For files, servers and nightly jobs</a><a href="#python"><b>Python</b>For analysts and notebooks</a><a href="#ai"><b>An AI assistant</b>For questions in plain language</a></div>
<section id="web"><h2>In a web page</h2><p>Kortral compiles to WebAssembly, a format every modern browser can run. The visitor downloads ${size} once, and after that everything is solved on their own machine. You need no server, and private data stays private.</p>${code(`# Build the browser version (needs Rust 1.88 or newer)
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
rustup target add wasm32-unknown-unknown
cargo build --locked --release --target wasm32-unknown-unknown \\
  --manifest-path bindings/wasm/Cargo.toml

# These two files are all you need
cp bindings/wasm/kortral.js my-site/
cp target/wasm32-unknown-unknown/release/kortral_wasm.wasm my-site/`, "terminal")}${code(`import { Kortral } from "./kortral.js";

const solver = await Kortral.load("./kortral_wasm.wasm");
const answer = solver.solveLp(\`
Maximize
 profit: 40 tables + 30 chairs
Subject To
 work: 2 tables + chairs <= 100
 wood: tables + chairs <= 80
General
 tables chairs
End\`, { timeLimitMs: 2000 });

if (answer.status === "Optimal") console.log(answer.decisions);`, "your-page.js")}<p>Solving blocks the page while it runs. For anything longer than a blink, put it in a web worker. This site does so, and you can <a href="${REPO}/tree/main/site/src/js">copy its worker</a>.</p></section>
<section id="cli"><h2>On the command line</h2><p>You need Rust and nothing else. There is no licence key and no other library to install.</p>${code(`git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
cargo build --locked --release

# Solve a file, and stop after 10 seconds at the latest
./target/release/kortral joiner.lp hxTimeLimit=10

# Why is my model impossible?
./target/release/kortral week14.lp --iis`, "terminal")}<p>The answer is JSON, so any other program can read it. Every game on this site shows the matching command for its own model.</p></section>
<section id="python"><h2>From Python</h2>${code(`# In the kortral folder
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml`, "terminal")}${code(`from python.kortral_sdk import KortralModel

m = KortralModel()
plant = m.bool_var("open_plant")
tonnes = m.float_var(0, 10, "production")
m.constraint(tonnes <= 8 * plant)          # only if the plant is open
m.maximize(12 * tonnes - tonnes * tonnes - 15 * plant)

answer = m.solve(time_limit=2)
print(answer["status"], answer["decisions"])
# Optimal {'open_plant': 1.0, 'production': 6.0}`, "plan.py")}<p>For large tables of numbers there is also a direct NumPy interface. See the <a href="${REPO}/blob/main/docs/tutorials.md">tutorials</a>.</p></section>
<section id="ai"><h2>With an AI assistant</h2><p>Language models are good at reading messy notes and bad at arithmetic with hundreds of conditions. Kortral is the opposite. Connect the two through MCP, the common plug for AI tools, and the assistant can hand the sums to Kortral.</p>${code(`{
  "mcpServers": {
    "kortral": {
      "command": "/path/to/kortral/target/release/kortral",
      "args": ["--mcp"]
    }
  }
}`, "MCP settings of your assistant")}<p>Then ask in ordinary words. Each game ends with a sample question. Always ask the assistant to show the rules it wrote, because a forgotten rule is the most likely mistake.</p><p>The <a href="${REPO}/blob/main/docs/ai-agents.md">AI agent guide</a> has the settings for Claude, Cursor, VS Code, Codex and OpenCode, instructions you can paste, and an example for your own agent. To see whole conversations, read <a href="${REPO}/blob/main/docs/ai-agent-scenarios.md">five days with an AI agent and Kortral</a>: buying, staffing, a rush order, greener freight and a broken van, each with real results.</p></section>
<section><h2>Which game matches which feature?</h2><div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="plain"><thead><tr><th scope="col">Game</th><th scope="col">Kind of problem</th><th scope="col">In the browser</th></tr></thead><tbody>${GAME_IDS.map((id) => `<tr><td><a href="${root}games/${CONTENT[id].slug}/">${CONTENT[id].title}</a></td><td>${CONTENT[id].tech}</td><td><code>${{ routes: "solveVrp", factory: "solveFzn", tickets: "solveHxm", promises: "computeIis" }[id] ?? "solveLp"}</code></td></tr>`).join("")}</tbody></table></div></section>
<section><h2>Before you rely on it</h2><ul class="ticks"><li><b>Check the status.</b> Act on “Optimal” or “Feasible”, and treat everything else as no answer.</li><li><b>Set a time limit.</b> Kortral respects it and returns the best plan it has so far.</li><li><b>Test the plan in your own code.</b> Recalculate the cost and check every rule. This site does that for each of its games.</li><li><b>Keep a person in the loop</b> when the plan affects safety, health or someone’s working week.</li><li><b>Expect limits.</b> Large problems may stop without proof, and the long-distance routing engine never gives one. <a href="${REPO}/blob/main/docs/comparison.md">How Kortral compares</a> shows where it is strong, where other solvers are better, and what nobody has tested.</li></ul></section>
<section><h2>Licence</h2><p>Kortral is free under the AGPL. In short: if you offer software built on it to others, also over a network, you must share your source code under the same terms. If that does not suit your business, there is a commercial licence. The <a href="${REPO}/blob/main/LICENSING.md">licensing page</a> has the details that count.</p></section></div>`,
  });
}

export const missing = () => shell({ root: "/kortral/", path: "404.html", cls: "doc", title: "Page not found | Kortral Town", description: "This page does not exist.", body: `<div class="article wide lost">${lot("promises", { cls: "badge" })}<h1>No building at this address</h1><p>The page may have moved. The town map will get you back on the road.</p><p><a class="btn go" href="/kortral/">Go to the town</a></p></div>` });
