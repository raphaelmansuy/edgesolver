import { face } from "../src/js/art.js";
import { robot } from "../illustrations-agents.mjs";
import { coverScene } from "./cover.mjs";

const INK = "#1b2245";
const SITE = "https://raphaelmansuy.github.io/kortral/";
const REPO = "https://github.com/raphaelmansuy/kortral";
const LINKEDIN = "https://www.linkedin.com/in/raphaelmansuy/";
const usd = (v) => `${v < 0 ? "−" : ""}$${Math.abs(Math.round(v)).toLocaleString("en-US")}`;
const num = (v) => Math.round(v).toLocaleString("en-US");
const cube = `<svg viewBox="0 0 40 40" class="cube" aria-hidden="true"><path d="M20 3 35 11.5 20 20 5 11.5z" fill="#ffc629"/><path d="M5 11.5 20 20v17L5 28.5z" fill="#ff6a4d"/><path d="M35 11.5 20 20v17l15-8.5z" fill="#2f6bf0"/></svg>`;
const arrow = `<svg viewBox="0 0 60 40" aria-hidden="true"><path d="M4 20h46M36 6l15 14-15 14" fill="none" stroke="${INK}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
const icon = (body) => `<svg viewBox="0 0 60 60" aria-hidden="true"><rect width="60" height="60" rx="16" fill="#cfeafc"/><g fill="none" stroke="${INK}" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round">${body}</g></svg>`;

export function pages(f, { photo, qr }) {
  const v = f.plan.values, profit = f.plan.objective;
  const sent = (who) => f.orders.filter((o) => o.who === who).reduce((s, o) => s + Math.round(v[o.name] ?? 0), 0);
  const ordered = (who) => f.orders.filter((o) => o.who === who).reduce((s, o) => s + o.ordered, 0);
  const packs = Math.round(v.second_source_packs), extra = Math.round(v.extra_hours);
  const buyPacks = 45000 + 85 * packs, buyHours = 60000 + 14 * extra;
  const cost30 = f.dealers.find((d) => d.share === 0.3).cost;

  const runs = (c, model, kortral) => f.trials.filter((t) => t.case === c && t.model.includes(model) && t.kortral === kortral);
  const mean = (list, key) => list.reduce((s, t) => s + t[key], 0) / list.length;
  const strong = runs("orderbook", "Opus", false), strongK = runs("orderbook", "Opus", true), light = runs("orderbook", "Luna", false), lightK = runs("orderbook", "Luna", true);
  const bookBest = f.book.objective;
  const worst = light.reduce((a, b) => (b.claimed - b.score > a.claimed - a.score && b.score < 0 && a.score >= 0 ? b : a), light[0]);
  if (![...strong, ...strongK].every((t) => t.best) || light.some((t) => t.best || t.claimed === t.score) || light.filter((t) => t.score < 0).length !== 4) throw new Error("the trials no longer match the text of the guide");
  const dots = (list, near) => `<span class="dots">${list.map((t) => `<i class="${t.score === null ? "o" : t.best ? "y" : near(t) ? "m" : "x"}"></i>`).join("")}</span>`;
  const day = runs("delivery-day", "Opus", false);

  const list = [];
  const page = (id, title, body, cls = "") => list.push({ id, title, body, cls });

  page("start", null, `<h1>The short version</h1>
    <p class="lead">AI assistants read messy messages well. Business planning needs something more: the best plan, kept within every rule, with proof. This guide shows how to give your assistant that ability with Kortral, a free planning engine.</p>
    <div class="facts">
      <div><strong>${usd(profit - f.habits.same)}</strong><p>The difference between “everyone gets the same share” and the best plan, in this guide's example.</p></div>
      <div><strong>${usd(worst.score)}</strong><p>What a fast AI model's plan would really earn: a loss. The model had announced a profit of ${usd(worst.claimed)}.</p></div>
      <div><strong>${num(mean(strongK, "seconds"))} seconds</strong><p>What a strong AI model needed with Kortral to reach a proven best plan. Alone it needed ${num(mean(strong, "seconds"))}, without proof.</p></div>
    </div>
    <div class="two"><div><h2 style="margin-top:0">In this guide</h2><ol class="toc">__TOC__</ol></div>
    <div><div class="panel sun"><h3>If you lead a business</h3><p>Read pages 3 to 8 and 14 to 16. You need no technical knowledge.</p></div><div class="panel" style="margin-top:4mm"><h3>If you set things up</h3><p>Pages 9 and 10 have the commands for each assistant. Pages 11 to 13 follow one case from the first message to the final answer.</p></div>
    <p class="small" style="margin-top:4mm">The company in this guide is invented. The calculations are real: Kortral solved every example, and a second solver, HiGHS, confirmed the main results. All files are public, so you can repeat them.</p></div></div>`);

  const mail = (who, name, time, text, mood = 0) => `<div>${face(who, mood)}<section><h3>${name}<time>${time}</time></h3><p>${text}</p></section></div>`;
  page("messages", "Monday morning: five messages, one plan", `<h1>Monday morning: five messages, one plan</h1>
    <p class="lead">You run a company that makes electric bikes. The spring season is close. Then these messages arrive.</p>
    <div class="mail">
      ${mail(0, "Purchasing", "8:12", "Bad news. Our supplier can only send <b>6,000 battery packs</b>, not the 10,000 we need. I found a second one: up to 1,500 packs, $85 extra each, at least 600. We must pay $45,000 for safety tests first. And remember, a cargo bike takes two packs!", -1)}
      ${mail(1, "Legal", "8:31", "The bike chain wants <b>80% of each model</b>, or we pay $320,000. The post wants 90%, or we pay $280,000. The bike-share scheme takes <b>all 1,600 or none</b>. None costs us $240,000. The Nordic importer: at least 500, or none and $60,000.", -1)}
      ${mail(3, "Factory", "8:40", "We have 15,000 hours. City bike 2.2 hours, trekking bike 3, cargo bike 5.5. A second shift gives up to 4,000 hours more. It costs $60,000 to start and $14 for each hour.")}
      ${mail(4, "Sales", "8:55", "Orders are in the table. The dealers are nervous. They have been with us for <b>twenty years</b>. Please do not forget them.")}
      <div class="boss">${face(2, 0)}<section><h3>Managing director<time>9:02</time></h3><p>I need one plan by noon.</p></section></div>
    </div>
    <table><thead><tr><th>Orders for the quarter</th><th class="n">City bikes</th><th class="n">Trekking bikes</th><th class="n">Cargo bikes</th></tr></thead><tbody>
    ${[["chain", "Bike chain"], ["bikeshare", "City bike-share scheme"], ["post", "Postal service"], ["dealers", "Independent dealers"], ["webshop", "Our web shop"], ["nordic", "Nordic importer"]].map(([id, name]) => `<tr><td>${name}</td>${["city", "trekking", "cargo"].map((b) => { const o = f.orders.find((x) => x.who === id && x.bike === b); return `<td class="n">${o ? `${num(o.ordered)} at ${usd(o.margin)}` : "–"}</td>`; }).join("")}</tr>`).join("")}</tbody></table>
    <p class="small" style="margin-top:2.5mm">The dollar amount is what we earn on each bike, before the extra costs in the messages.</p>
    <p style="margin-top:4mm" class="narrow">There is not enough for everyone. <b>Who gets bikes, and how many?</b> Take a minute and decide before you turn the page.</p>`);

  const habit = [["Best plan", "Kortral, proven", profit, "top"], ["Best-paid bikes first", "Fill the orders with the highest margin", f.habits.margin], ["Biggest customers first", "Keep the large accounts happy", f.habits.largest], ["Same share for everyone", "It feels fair", f.habits.same]];
  page("habits", "Four sensible plans, and what they earn", `<h1>Four sensible plans, and what they earn</h1>
    <p class="lead">Most people reach for a simple rule. Each of these rules sounds reasonable in a meeting. Here is what each one earns this quarter.</p>
    <div class="bars">${habit.map(([n, s, x, c]) => `<div class="${c ?? ""}"><b>${n}<small>${s}</small></b><i><u style="width:${(x / profit) * 100}%"></u></i><strong>${usd(x)}</strong></div>`).join("")}</div>
    <p class="small">We were generous to the three rules: each also gets the best possible purchase of extra packs and extra hours.</p>
    <h2>Why good rules go wrong</h2>
    <div class="side"><div>
      <p><b>“Same share for everyone”</b> gives each customer about 74%. That is under the 80% for the bike chain, under the 90% for the post, and not “all or none” for the bike-share scheme. Three penalties, ${usd(840000)} in total, for being fair.</p>
      <p><b>“Best-paid bikes first”</b> skips the bike-share scheme, because it pays only $265 a bike. But saying no costs $240,000. The worst-paid order is worth keeping.</p>
      <p><b>“Biggest customers first”</b> runs out of packs and hours before it reaches the post and the Nordic importer.</p>
      <p>Each rule looks at one thing. The problem has seven at once: packs, hours, margins, penalties, minimum shares, start-up costs and purchase limits.</p></div>
      <div class="panel sun"><h3>What surprises people</h3><p>The best plan keeps the customer with the <b>lowest</b> margin, sends the biggest customer <b>exactly 80%</b>, and gives the loyal dealers <b>nothing</b>.</p><p>That last point should worry you. Page 13 shows what to do about it.</p></div></div>
    <div class="panel" style="margin-top:9mm"><h3>Want to feel the problem first?</h3><p>Eleven business problems like this one are waiting as short games in your browser. Make your own plan, then compare it with Kortral's. There is nothing to install: <a href="${SITE}">raphaelmansuy.github.io/kortral</a></p></div>`);

  page("test", "Can an AI assistant do this alone?", `<h1>Can an AI assistant do this alone? We tested it</h1>
    <p class="lead">Sometimes it can, and very well. The trouble is that you cannot tell when.</p>
    <p class="narrow">We gave four planning jobs of this kind to AI models, five times each, without any tool. A small program then checked every answer against the rules.</p>
    <table style="margin:4mm 0 3mm"><thead><tr><th style="width:50mm">The job, without tools</th><th style="width:37mm">AI model</th><th style="width:33mm">Five tries</th><th>What came back</th></tr></thead><tbody>
      <tr><td><b>The battery shortage</b><br>6 customers</td><td>Strong, thinks long</td><td>${dots(runs("shortage", "Opus", false))}</td><td>The best plan, every time</td></tr>
      <tr><td><b>The whole order book</b><br>36 customers, 2 factories</td><td>Strong, thinks long</td><td>${dots(strong)}</td><td>The best plan, every time, after about ${Math.round(mean(strong, "seconds") / 60)} minutes</td></tr>
      <tr><td><b>The workshop schedule</b><br>12 batches, 8 stations</td><td>Strong, thinks long</td><td>${dots(runs("workshop", "Opus", false))}</td><td>The best schedule, every time</td></tr>
      <tr><td><b>A delivery day</b><br>60 stops</td><td>Strong, thinks long</td><td>${dots(day, () => true)}</td><td>The shortest known routes twice, three times up to ${((Math.max(...day.map((t) => t.score)) / 978.8 - 1) * 100).toFixed(0)}% longer</td></tr>
      <tr><td><b>The whole order book</b><br>36 customers, 2 factories</td><td>Light, answers fast</td><td>${dots(light, () => false)}</td><td class="bad">Four plans lose money. All five state a wrong profit.</td></tr></tbody></table>
    <p class="small"><span class="dots"><i class="y"></i></span> best result &nbsp; <span class="dots"><i class="m"></i></span> close &nbsp; <span class="dots"><i class="x"></i></span> far off. Strong: Claude Opus 5.6 with high effort. Light: GPT-6 Luna with low effort.</p>
    <div class="two" style="margin-top:5mm"><div class="panel green"><h3>The honest good news</h3><p>We expected the strong model to fail on the larger jobs. It did not. If someone tells you that AI “cannot plan”, that is no longer true.</p></div>
    <div class="panel red"><h3>The expensive bad news</h3><p>The light model announced a profit of <b>${usd(worst.claimed)}</b>. It had forgotten the penalties. The plan really <b>loses ${usd(-worst.score)}</b>. The model did say that a better plan might exist. It did not say that its profit could be wrong.</p></div></div>
    <p style="margin-top:5mm" class="narrow">Both kinds of answer were tidy, with a clear total at the end. Many apps choose the model for you, and you may not know which one answered. Would you have noticed the difference?</p>
    <div class="panel sun" style="margin-top:6mm"><h3>What this means for you</h3><p>Do not ask “Is this AI good enough to plan?” Ask “How would I know if this plan is wrong?” The next pages answer that question.</p></div>`);

  const kbar = (name, t, i) => `<div class="${t.score < 0 ? "neg" : t.kortral ? "top" : ""}"><b>${name} ${i + 1}</b><i><u style="width:${t.score === null ? 0 : Math.max(1, (Math.abs(t.score) / bookBest) * 100)}%"></u></i><strong>${t.score === null ? "did not run" : usd(t.score)}</strong></div>`;
  page("with", "The same assistants, with Kortral", `<h1>The same assistants, with Kortral</h1>
    <p class="lead">Now the assistant writes down the rules, and Kortral searches for the best plan. Same request, same order book of 36 customers.</p>
    <h2 style="margin-top:0">The light, fast model</h2>
    <div class="two"><div><p class="f" style="margin-bottom:1.5mm">Alone</p><div class="bars tight">${light.map((t, i) => kbar("Try", t, i)).join("")}</div></div>
    <div><p class="f" style="margin-bottom:1.5mm">With Kortral</p><div class="bars tight">${lightK.map((t, i) => kbar("Try", t, i)).join("")}</div></div></div>
    <p class="small">Red bars are losses. The best possible profit is ${usd(bookBest)}. The fifth try did not run: that assistant had no permission to create a file in our test set-up.</p>
    <p class="narrow" style="margin-top:3mm">From losses to between ${Math.floor((Math.min(...lightK.filter((t) => t.score).map((t) => t.score)) / bookBest) * 100)}% and 100% of the best profit. The gaps that remain began in the models it wrote. In one try it read prices such as “$1,085” as “$1” and turned away some of the best-paid bikes. In another, it made the second shift 100 times too expensive. Kortral then solved the wrong question perfectly. That is why page 14 is about checking.</p>
    <h2>The strong model</h2>
    <table><thead><tr><th>Order book, average of five tries</th><th class="n">Alone</th><th class="n">With Kortral</th></tr></thead><tbody>
      <tr><td>Best plan found</td><td class="n">5 of 5</td><td class="n">5 of 5</td></tr>
      <tr><td>Proven to be the best by a solver</td><td class="n">0 of 5</td><td class="n">5 of 5</td></tr>
      <tr><td>Time</td><td class="n">${num(mean(strong, "seconds"))} seconds</td><td class="n">${num(mean(strongK, "seconds"))} seconds</td></tr>
      <tr><td>Text the model had to produce, in tokens</td><td class="n">${num(mean(strong, "tokens"))}</td><td class="n">${num(mean(strongK, "tokens"))}</td></tr></tbody></table>
    <p class="narrow" style="margin-top:3mm">The plan is the same. But it arrives ${Math.round(mean(strong, "seconds") / mean(strongK, "seconds"))} times sooner, uses about a ninth of the tokens you pay for, and comes with proof. Working alone, all five answers added that no solver had confirmed the result.</p>
    <div class="panel" style="margin-top:4mm"><h3>What this test does not show</h3><p>It is small: two models, four jobs, five tries, run by the author of Kortral in December 2026. Other models will do better or worse. All questions, answers and the checking program are public, so you can run it with yours.</p></div>`);

  page("why", "Why an assistant alone is not enough", `<h1>Why an assistant alone is not enough</h1>
    <p class="lead">The problem is not that AI is stupid. A plan that moves millions needs four things that a well-written answer does not give you.</p>
    <div class="why">
      <div>${icon('<path d="M30 14v18M30 43v.5"/><circle cx="30" cy="30" r="21"/>')}<section><h2>You cannot see whether it is right</h2><p>A language model writes the most fitting text. A correct plan and a wrong plan look the same on the page. Even the battery case with six customers has more than a billion billion billion possible combinations, so nobody can check by looking.</p></section></div>
      <div>${icon('<path d="M15 31l10 10 20-23"/>')}<section><h2>It cannot prove that nothing better exists</h2><p>“I tried many options” is not proof. A solver keeps a ceiling: a number that no plan can pass. When the plan reaches the ceiling, the search is over. That is what <code>Optimal</code> means.</p></section></div>
      <div>${icon('<path d="M44 22a17 17 0 1 0 2 14M46 13v11H35"/>')}<section><h2>Every “what if” starts again</h2><p>Real planning is twenty questions, not one. What if the supplier is late? What if we hire? With a model of your rules, you change one number and get the new best plan in a second, calculated in the same way.</p></section></div>
      <div>${icon('<path d="M22 22a8 8 0 1 1 11 8c-2 1-3 3-3 5M30 44v.5"/>')}<section><h2>It does not know what you did not say</h2><p>“Do not forget the dealers” is not a number. How many bikes is that? No AI and no solver can guess it. But when the rules are written down one by one, you can <b>see</b> what is missing.</p></section></div>
    </div>
    <div class="panel" style="margin-top:7mm"><h3>What researchers found</h3><p>In 2024, a study of travel planning with several rules at once gave GPT-4 a success rate of 0.6%.<sup>1</sup> Another found every tested model below 5% once a trip had ten cities.<sup>2</sup> Models have improved a great deal since, as our own test shows. The advice from that research still holds: let the language model understand and explain, and let a separate program check and prove.<sup>3</sup></p></div>
    <h2>“But my assistant can write a program for this”</h2>
    <p class="narrow">Yes, and it should. The moment it does, it is no longer working alone: it is using a solver, or trying to build one. Kortral is that solver, ready to use, tested, and made to explain its answers to an AI.</p>`);

  page("pair", "Two specialists, one team", `<h1>Two specialists, one team</h1>
    <p class="lead">Think of a good consultant and a good calculator. You would not ask either to do the other's job.</p>
    <div class="trio"><div><div class="pic">${face(1, 1)}${face(0, 1)}</div><h3>You</h3><p>Say what you need. Check the rules. Decide.</p></div>${arrow}<div><div class="pic">${robot(1)}</div><h3>AI assistant</h3><p>Reads the messages, asks questions, writes the model, explains the result.</p></div>${arrow}<div class="k"><div class="pic">${cube}</div><h3>Kortral</h3><p>Finds the best plan and proves it, or shows which rules clash.</p></div></div>
    <h2>What Kortral is</h2>
    <p class="narrow">Kortral is a <b>solver</b>: a program that searches for the best plan among more possibilities than anyone could list. Airlines and power grids have used such programs for decades. They used to need a specialist to write the model. Now your assistant can do that part.</p>
    <div class="two" style="margin-top:4mm"><ul><li><b>Free and open source</b> under the AGPL. A commercial licence is available.</li><li><b>Runs on your own computer</b>, in a web page, or on your server.</li><li><b>Made for AI agents.</b> It speaks MCP, the common plug that ChatGPT, Claude, Pi and Grok all understand.</li></ul>
    <ul><li><b>Honest answers.</b> It says “proven best”, “good, but not proven”, or “impossible, because of these rules”.</li><li><b>Many kinds of problem:</b> amounts, yes-or-no choices, routes, schedules and curves.</li></ul></div>
    <h2>The four answers you can get</h2>
    <table><thead><tr><th>Kortral says</th><th>It means</th><th>What you do</th></tr></thead><tbody>
      <tr><td><code>Optimal</code></td><td>Proven. No plan that keeps these rules is better.</td><td>Check the rules, then decide.</td></tr>
      <tr><td><code>Feasible</code></td><td>A plan that keeps every rule, without proof that it is the best.</td><td>Use it, or give Kortral more time.</td></tr>
      <tr><td><code>Infeasible</code></td><td>Your rules contradict each other.</td><td>Ask which ones, and choose what gives way.</td></tr>
      <tr><td><code>Unbounded</code></td><td>Something can grow forever.</td><td>A limit is missing. Add it.</td></tr></tbody></table>
`);

  const tested = '<span class="tag t">tested</span>', docs = '<span class="tag d">from the maker\'s documentation</span>';
  page("connect", "Connect your assistant", `<div class="connect"><h1>Connect your assistant</h1>
    <p class="narrow">You do this once. It takes a computer with <a href="https://rustup.rs">Rust</a> 1.88 or newer, or a colleague with one.</p>
    <h2>First, build Kortral</h2>
    <pre>git clone ${REPO}.git
cd kortral
cargo build --locked --release
pwd</pre>
    <p>The last line shows a path. In everything below, replace <code>/path/to/kortral</code> with it. On Windows, the program is called <code>kortral.exe</code>.</p>
    <h2>Claude Code${tested}</h2><pre>claude mcp add kortral -- /path/to/kortral/target/release/kortral --mcp</pre>
    <h2>Pi${tested}</h2><pre>pi mcp add kortral -- /path/to/kortral/target/release/kortral --mcp</pre>
    <p>You need Pi 0.99 or newer. Check with <code>pi mcp list</code>: it should say “connected, 7 tools”.</p>
    <h2>Grok in the terminal${tested}</h2><pre>grok mcp add kortral -- /path/to/kortral/target/release/kortral --mcp
grok mcp doctor kortral</pre>
    <h2>Claude Desktop, Cursor and many others${docs}</h2>
    <p>In Claude Desktop, open Settings, Developer, Edit Config. Add this and restart the app:</p>
    <pre>{
  "mcpServers": {
    "kortral": {
      "command": "/path/to/kortral/target/release/kortral",
      "args": ["--mcp"]
    }
  }
}</pre>
    <p class="small">Tested on 24 December 2026 with Claude Code 2.1.331, Pi 1.11.0 and Grok 1.0.13: each one started Kortral and connected to it. VS Code, Codex and OpenCode are in the <a href="${REPO}/blob/main/docs/ai-agents.md">online guide</a>.</p></div>`);

  page("web", "ChatGPT, Grok Bot and other web assistants", `<div class="connect"><h1>ChatGPT, Grok Bot and other web assistants</h1>
    <p class="lead" style="margin-bottom:3mm">These assistants run on the internet, so they cannot see a program on your computer. They need a door to it.</p>
    <h2>ChatGPT${docs}</h2>
    <p>OpenAI offers a <b>Secure MCP Tunnel</b>. Kortral stays on your computer, and nothing is opened to the public. Create a tunnel in the <a href="https://platform.openai.com/settings/organization/tunnels">OpenAI platform settings</a>, download <code>tunnel-client</code> there, then run:</p>
    <pre>export CONTROL_PLANE_API_KEY="your key"
tunnel-client init --sample sample_mcp_stdio_local --profile kortral \\
  --tunnel-id your_tunnel_id \\
  --mcp-command "/path/to/kortral/target/release/kortral --mcp"
tunnel-client run --profile kortral</pre>
    <p>In ChatGPT on the web, open <a href="https://chatgpt.com/plugins">Plugins</a>, press <b>+</b>, choose <b>Add custom MCP server</b>, then <b>Tunnel</b>. In a chat, type <b>@</b> and pick Kortral. Your workspace must allow custom servers. An answer must arrive within two minutes.</p>
    <h2>One shared server for a team</h2>
    <p>The other web assistants need an address. Start Kortral as a server, and put it behind a web server with HTTPS:</p>
    <pre>/path/to/kortral/target/release/kortral --mcp-http \\
  --bind 127.0.0.1:8080 --auth-token "$KORTRAL_TOKEN"</pre>
    <table><thead><tr><th>Assistant</th><th>Where to add the address</th><th>How to send the token</th></tr></thead><tbody>
      <tr><td><b>Grok Bot</b></td><td>Desktop app: Connect apps, Add a custom connector, Remote HTTPS</td><td>HTTP header “Authorization”, value “Bearer” and the token</td></tr>
      <tr><td><b>Claude on the web</b></td><td>claude.ai, Connectors, Add custom connector</td><td>Sign-in method “API key”, sent as “Authorization: Bearer”</td></tr>
      <tr><td><b>Grok on the web</b></td><td>grok.com/connectors, New Connector, Custom</td><td>As the form asks</td></tr>
      <tr><td><b>Your own agent</b></td><td>Any MCP library, or simply run the program and read its JSON</td><td>HTTP header</td></tr></tbody></table>
    <p class="small" style="margin-top:2mm">From the makers' documentation on 24 December 2026. We have not tested these four. Menus change often.</p>
    <div class="panel red" style="margin-top:4mm"><h3>Before you connect company data</h3><p>Kortral does not send your data anywhere. But the <b>assistant</b> sees everything you type, and so does the company behind it. Use an account your company has approved, replace customer names with codes if you can, and never run the shared server without a token.</p></div></div>`);

  page("model", "Step 1: from messages to a model", `<h1>Step 1: from messages to a model</h1>
    <p class="lead">Back to Monday morning. Paste the messages into your assistant, with a request like this one.</p>
    <div class="say"><h3>You write</h3><p>Here are this morning's messages and the order table. Plan the quarter for the highest total profit. First list what you can decide, the goal and every rule, and ask me about anything unclear. Then solve it with Kortral. Do not calculate the plan yourself.</p></div>
    <div class="reply"><h3>A good assistant asks first</h3><ol style="margin-top:1mm"><li>If we miss a contract, may we still deliver some bikes? <i>Yes, but we pay the penalty.</i></li><li>Do the margins already include the $85 and the second shift? <i>No.</i></li><li>Is there a minimum for the dealers? <i>Show me the plan without one first.</i></li></ol></div>
    <h2>The business as a model</h2>
    <p class="narrow">Every planning problem has the same three parts. This is the point where you check the assistant's work.</p>
    <table style="margin-top:2.5mm"><thead><tr><th style="width:24mm">Part</th><th>In words</th><th>Name in the model</th></tr></thead><tbody>
      <tr><td><b>Decide</b></td><td>How many bikes of each model for each customer</td><td><code>chain_city</code></td></tr>
      <tr><td></td><td>Which contracts to keep: yes or no</td><td><code>keep_chain</code></td></tr>
      <tr><td></td><td>Use the second supplier? How many packs?</td><td><code>use_second_source</code></td></tr>
      <tr><td></td><td>Run a second shift? How many hours?</td><td><code>use_second_shift</code></td></tr>
      <tr><td><b>Goal</b></td><td colspan="2">Highest profit: margins, minus penalties, minus the extra costs</td></tr>
      <tr><td><b>Rules</b></td><td>Packs used are at most 6,000 plus what we buy</td><td><code>battery_packs</code></td></tr>
      <tr><td></td><td>Hours used are at most 15,000 plus the second shift</td><td><code>factory_hours</code></td></tr>
      <tr><td></td><td>To keep the bike chain, send at least 1,440 city bikes</td><td><code>chain_80_percent_city</code></td></tr>
      <tr><td></td><td>The bike-share scheme gets 1,600 or 0</td><td><code>bikeshare_all_or_nothing</code></td></tr></tbody></table>
    <p style="margin-top:4mm">The assistant writes this down in a form Kortral can read. One rule looks like this:</p>
    <pre>{ "name": "chain_80_percent_city",
  "terms": { "chain_city": 1, "keep_chain": -1440 }, "sense": ">=", "rhs": 0 }</pre>
    <p>If <code>keep_chain</code> is 1, at least 1,440 city bikes must go to the chain. If it is 0, the rule asks for nothing. The whole model has ${f.plan.num_vars} decisions and ${f.plan.num_constraints} rules. You never have to write it yourself.</p>`);

  const names = { chain: ["Bike chain", "Exactly 80% of each model"], bikeshare: ["Bike-share scheme", "All of them, although they pay least"], post: ["Postal service", "The full order"], webshop: ["Web shop", "The full order, our best-paid bikes"], nordic: ["Nordic importer", "What the last factory hours allow"], dealers: ["Dealers", "Nothing"] };
  const bikesOf = (b) => f.orders.filter((o) => o.bike === b).reduce((s, o) => s + Math.round(v[o.name] ?? 0), 0);
  const need = bikesOf("city") + bikesOf("trekking") + 2 * bikesOf("cargo");
  if (need !== 6000 + packs) throw new Error("pack arithmetic in the text is wrong");
  const all = Object.keys(names);
  page("answer", "Step 2: read the answer", `<h1>Step 2: read the answer</h1>
    <p class="lead">Kortral needs a fraction of a second. The status is <code>Optimal</code>: no plan that keeps these rules earns more.</p>
    <table><thead><tr><th>Customer</th><th class="n">Ordered</th><th class="n">We send</th><th style="padding-left:6mm">What it means</th></tr></thead><tbody>
      ${all.map((id) => `<tr><td><b>${names[id][0]}</b></td><td class="n">${num(ordered(id))}</td><td class="n"><b>${num(sent(id))}</b></td><td style="padding-left:6mm">${names[id][1]}</td></tr>`).join("")}
      <tr class="sum"><td>Bikes</td><td class="n">${num(all.reduce((s, i) => s + ordered(i), 0))}</td><td class="n">${num(all.reduce((s, i) => s + sent(i), 0))}</td><td></td></tr></tbody></table>
    <div class="two" style="margin-top:7mm"><div>
      <table><tbody><tr><td>Margins on all bikes</td><td class="n">${usd(profit + buyPacks + buyHours)}</td></tr><tr><td>Second supplier, ${num(packs)} packs and the tests</td><td class="n">${usd(-buyPacks)}</td></tr><tr><td>Second shift, ${num(extra)} hours</td><td class="n">${usd(-buyHours)}</td></tr><tr><td>Penalties</td><td class="n">$0</td></tr><tr class="sum"><td>Profit</td><td class="n">${usd(profit)}</td></tr></tbody></table></div>
      <div class="panel green"><h3>Check one number yourself</h3><p>${num(bikesOf("city") + bikesOf("trekking"))} city and trekking bikes, plus ${num(bikesOf("cargo"))} cargo bikes with two packs each, need ${num(need)} packs. We have 6,000 and buy ${num(packs)}. It fits, to the last pack.</p></div></div>
    <h2>What the assistant should tell you</h2>
    <div class="reply"><p>Use both the second supplier and the second shift, and keep all four contracts. The profit is <b>${usd(profit)}</b>. That is ${usd(profit - f.habits.margin)} more than filling the best-paid orders first.</p>
    <p>Everyone is talking about batteries, but <b>the factory is now the tighter limit</b>. We do not even need all the packs on offer. If you can find more working hours, each one is worth about ${usd(f.hours)}.</p>
    <p><b>Please look at this before you decide:</b> the dealers get nothing. Nobody gave me a rule for them, so the plan ignores them. Do you want to set a minimum?</p></div>
    <p class="narrow">Look at the last paragraph again. A solver does exactly what you wrote and nothing you only meant. A good assistant says so.</p>`);

  const W = 620, H = 166, bx = (i) => 58 + i * 112, top = f.dealers.at(-1).cost;
  page("next", "Step 3: ask the next question", `<h1>Step 3: ask the next question</h1>
    <p class="lead">The first answer starts the conversation. Each new question changes one rule and takes about a second.</p>
    <div class="say"><h3>Managing director</h3><p>We cannot drop the dealers after twenty years. What does it cost to give them a fair share?</p></div>
    <svg class="curve" viewBox="0 0 ${W} ${H + 42}" role="img" aria-label="Profit given up for each minimum share for the dealers: ${f.dealers.map((d) => `${d.share * 100}% costs ${usd(d.cost)}`).join(", ")}.">${f.dealers.map((d, i) => { const h = Math.max(4, (d.cost / top) * 128); return `<rect x="${bx(i)}" y="${H - h}" width="74" height="${h}" rx="7" fill="${d.share === 0.3 ? "#ffc629" : "#a9b6d8"}"/><text class="v" x="${bx(i) + 37}" y="${H - h - 9}" text-anchor="middle">${usd(d.cost)}</text><text x="${bx(i) + 37}" y="${H + 19}" text-anchor="middle">${d.share * 100}% of their order</text>`; }).join("")}<path d="M40 ${H}H${W - 10}" stroke="${INK}" stroke-width="1.5"/></svg>
    <div class="reply" style="margin-top:2mm"><p>Thirty percent, 600 bikes, costs <b>${usd(cost30)}</b>. That is less than one percent of the profit, and all four contracts stay safe. Above that, each step costs more.</p></div>
    <p class="narrow">This is where planning gets better, not only faster. “Please do not forget them” was a wish. Now it has a price, and the price is small. A person can decide that in a minute.</p>
    <h2>“And if the second supplier fails the safety tests?”</h2>
    <p class="narrow">Keep all four contracts, give the dealers their 30%, and use no second supplier. Kortral answers <code>Infeasible</code>: it cannot be done. Then it lists the rules that clash, and the assistant explains them:</p>
    <div class="reply" style="margin-top:3mm"><p>The contracts need at least 5,520 packs and the dealers 600. That is <b>120 packs more</b> than the 6,000 you have. Any one of these solves it: find 120 more packs, give the dealers 480 bikes instead of 600, or give up one contract.</p></div>
    <div class="panel sun"><h3>What you know now, and did not know at nine o'clock</h3><p>The second supplier is worth <b>${usd(profit - f.without)}</b> to you this quarter, after its costs. So start the $45,000 tests today. And while they run, ask your current supplier for just 120 packs more.</p></div>`);

  page("trust", "Five checks before you act", `<h1>Five checks before you act</h1>
    <p class="lead">Kortral solves exactly the model it is given. The weak spot is the step before, when the assistant turns your words into rules. So check there.</p>
    <ol style="font-size:11pt" class="narrow"><li><b>Read the rules in words.</b> Ask: “List every rule and who it comes from.” Look for one that is missing. Then compare a few prices and limits with the original: in our test, one misreading cost about $90,000 and another about $319,000.</li><li><b>Look at the status.</b> “Proven best” is only true for <code>Optimal</code>.</li><li><b>Add up one number by hand:</b> hours, packs or cost.</li><li><b>Compare with today's plan.</b> If the new plan is 40% better, something is probably missing from the model.</li><li><b>Let a person decide</b> when jobs, safety, health or large sums are involved.</li></ol>
    <h2>Give your assistant standing instructions</h2>
    <p class="narrow">Paste this into the custom instructions, the project, or the <code>AGENTS.md</code> or <code>CLAUDE.md</code> file:</p>
    <pre>When a question asks for the best plan, schedule, mix, route or selection:
1. List the decisions, the goal and every rule. Ask me about anything
   unclear. Ask about fixed costs, minimums and discounts.
2. Solve it with a Kortral tool. Never calculate or estimate the plan
   yourself.
3. Name every rule after the person or thing it comes from.
4. Use the plan only if the status is Optimal or Feasible and the
   violation is at most 0.000001. Say "proven best" only for Optimal.
5. If the status is Infeasible, call kortral_diagnose_iis with the same
   model. Explain the clash in plain words and offer two or three ways out.
6. Show the plan, its score, what limits it, and what you assumed.
   Tell me who gets nothing, and where there is no spare capacity.</pre>
    <h2>If something goes wrong</h2>
    <table><thead><tr><th>You see</th><th>Do this</th></tr></thead><tbody>
      <tr><td>The assistant answers without Kortral</td><td>Write “use Kortral”. If it cannot find it, restart the assistant.</td></tr>
      <tr><td>“Infeasible”, but you know it is possible</td><td>Ask which rules clash. Often one has a wrong unit or sign.</td></tr>
      <tr><td>The plan looks silly</td><td>A rule that everybody knows is missing. Tell the assistant, and solve again.</td></tr></tbody></table>`);

  page("where", "Where is the money in your company?", `<h1>Where is the money in your company?</h1>
    <p class="lead">Look for a decision that comes back every week, has many rules, and is made in a spreadsheet by someone who is tired of it.</p>
    <table class="where"><thead><tr><th>Team</th><th>The question</th><th>What it gave in our worked examples</th></tr></thead><tbody>
      <tr><td>Sales and supply</td><td>There is not enough for everyone. Who gets what?</td><td>${usd(profit - f.habits.margin)} more in a quarter than “best-paid first”</td></tr>
      <tr><td>Purchasing</td><td>Which supplier gets which order, with rebates and minimums?</td><td>4% lower cost, $15,122 a year</td></tr>
      <tr><td>Staff planning</td><td>Who starts when, so that every shift is covered?</td><td>6% lower cost with one spare person on every shift, 15% without</td></tr>
      <tr><td>Delivery</td><td>A van broke down. What are the new routes?</td><td>17% fewer kilometres than “nearest stop first”</td></tr>
      <tr><td>Production</td><td>Can we accept this rush order?</td><td>Yes, with 15.6 hours of overtime and $3,018 profit</td></tr>
      <tr><td>Sustainability</td><td>What does less CO₂ cost us?</td><td>23% less for 2.2% more cost</td></tr></tbody></table>
    <p class="small" style="margin-top:2.5mm">Invented companies, real calculations. Your result depends on your data and on how good today's plan already is. See <a href="${REPO}/blob/main/docs/ai-agent-scenarios.md">five worked examples</a> and <a href="${REPO}/blob/main/docs/business-problems.md">eleven business problems</a>.</p>
    <div class="two" style="margin-top:6mm"><div><h2 style="margin-top:0">Your first project</h2><ol><li><b>Pick one decision</b> that comes back often and has an owner.</li><li><b>Take last month's data.</b> Let the assistant build the model, with the owner beside it.</li><li><b>Replay last month.</b> Compare the plan with what you really did. That is your business case.</li><li><b>Run both for a while:</b> the old way and the new one. Switch when the owner trusts it.</li></ol></div>
    <div class="panel"><h3>When Kortral is the wrong tool</h3><ul style="margin-top:1.5mm"><li>You do not know the numbers yet. First get a forecast.</li><li>The question is about taste, people or values, not about limits.</li><li>Your models are huge and run for hours. Look at established commercial solvers first.</li><li>You need the very shortest routes. On our day with 60 stops, Kortral's two-second plan was 2.8% longer than the best one known, and the strong assistant came closer.</li><li>Your stops have delivery times. The fast route tool does not support them.</li></ul></div></div>`);

  page("about", "About the author, and how to get help", `<h1>About the author</h1>
    <div class="about"><img src="${photo}" alt="Portrait of Raphael Mansuy"><div><p style="font-size:12.4pt;line-height:1.45"><b>Raphael Mansuy</b> builds AI agents and the data systems they depend on. He created Kortral.</p>
      <p>He is CTO of Elitizon, a startup studio in Hong Kong, and founder and board member of QuantaLogic, an AI platform in Paris. He has written software since he was 14 and studied databases and artificial intelligence at the Université de Bourgogne.</p>
      <p>He is co-author of <i>The Definitive Guide to Data Integration</i> (Packt, 2024) and writes about AI for 36,000 followers on LinkedIn.</p></div></div>
    <h2 style="margin-top:0">Some of his open-source work</h2>
    <table><tbody>
      <tr><td style="width:36mm"><b><a href="${REPO}">Kortral</a></b></td><td>The planning engine in this guide</td></tr>
      <tr><td><b><a href="https://github.com/raphaelmansuy/edgequake">EdgeQuake</a></b></td><td>Turns documents into a knowledge graph that AI can search. More than 2,300 stars on GitHub.</td></tr>
      <tr><td><b><a href="https://github.com/raphaelmansuy/code2prompt">Code2Prompt</a></b></td><td>Prepares source code for language models. More than 880 stars on GitHub.</td></tr></tbody></table>
    <div class="cta" style="margin-top:9mm"><div><h2>Which decision costs you the most?</h2><p>Describe it to Raphael in three lines:</p><ul style="margin:2.5mm 0 4mm"><li>What do you decide, and how often?</li><li>Which rules make it difficult?</li><li>What does a bad plan cost you?</li></ul><p><a href="${LINKEDIN}">linkedin.com/in/raphaelmansuy</a></p></div>${qr}</div>
    <h2>Good reasons to write</h2>
    <div class="two"><ul><li>You have a planning problem and want to know if this approach fits.</li><li>You want Kortral inside your own AI agent or product.</li></ul><ul><li>You need a commercial licence, because the AGPL does not suit your company.</li><li>You found a problem that Kortral solves badly. Those are the most useful messages.</li></ul></div>`);

  page("notes", "Sources and notes", `<h1>Sources and notes</h1>
    <h2 style="margin-top:0">Studies</h2><ol class="refs">
      <li>J. Xie and others, <a href="https://arxiv.org/abs/2402.01622">TravelPlanner: A Benchmark for Real-World Planning with Language Agents</a>, 2024.</li>
      <li>H. S. Zheng and others, <a href="https://arxiv.org/abs/2406.04520">NATURAL PLAN: Benchmarking LLMs on Natural Language Planning</a>, 2024.</li>
      <li>S. Kambhampati and others, <a href="https://arxiv.org/abs/2402.01817">LLMs Can't Plan, But Can Help Planning in LLM-Modulo Frameworks</a>, 2024.</li></ol>
    <h2>How we tested the AI models</h2>
    <div class="small" style="max-width:158mm"><p>On 24 December 2026, inside a coding assistant. Each try was a new conversation with no memory of the others. “Alone” means that the model saw the request and nothing else. “With Kortral” means that it also had Kortral's instructions, and wrote and solved the model itself. The strong model was Claude Opus 5.6 with high effort, the light one GPT-6 Luna with low effort. A higher effort setting would probably help the light model.</p>
    <p>We chose each job before we saw any answer, and we report all of them. The order book and the workshop were also solved with Kortral by the strong model, five times each, with the best result every time. A program without a solver scored all answers. The best results for the first three jobs are proven by Kortral and confirmed by HiGHS 1.16 or CP-SAT 9.15. For the delivery day, “shortest known” is the best result of PyVRP in 20 seconds, 978.8 km. It is not proven.</p></div>
    <h2>Repeat it yourself</h2>
    <pre>cd kortral
./target/release/kortral --solve-json examples/agents/shortage.json
./target/release/kortral --solve-json examples/agents/shortage-dealers.json
./target/release/kortral --solve-json examples/agents/shortage-no-second-source.json --iis
python3 examples/agents/check_trials.py</pre>
    <p class="small">The files are in <a href="${REPO}/tree/main/examples/agents">examples/agents</a>. The requests, as the models received them, end in <code>-request.md</code>.</p>
    <h2>Connecting assistants: the makers' pages</h2><ul class="refs">
      <li>OpenAI: <a href="https://developers.openai.com/api/docs/guides/secure-mcp-tunnels">Secure MCP Tunnel</a> and <a href="https://developers.openai.com/api/docs/guides/custom-mcp-server">Add custom MCP server</a></li>
      <li>Anthropic: <a href="https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp">Custom connectors using remote MCP</a></li>
      <li>Pi: <a href="https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md">MCP servers</a></li>
      <li>xAI: <a href="https://docs.grok.com/build/features/mcp-servers">Grok in the terminal</a>, <a href="https://docs.grok.com/grok/connectors">Grok connectors</a> and <a href="https://docs.grok.com/grok-bot/mcp">Grok Bot</a></li></ul>
    <p class="small" style="margin-top:6mm">December 2026, for Kortral 0.2. Product names belong to their owners, who have not reviewed or approved this guide.<br>© 2026 Raphael Mansuy. You may share this document unchanged.</p>`);

  const cover = `<section class="page cover"><div class="brand">${cube}Kortral</div><h1 aria-label="From messy emails to the best plan">From messy emails to the best plan</h1><p class="sub">How to give ChatGPT, Claude, Pi, Grok and other AI agents the power to plan, with proof</p>
    ${coverScene({ chain: sent("chain"), bikeshare: sent("bikeshare"), post: sent("post"), webshop: sent("webshop"), nordic: sent("nordic"), profit: usd(profit) })}
    <div class="by"><p><b>Raphael Mansuy</b>A practical guide with a worked business case</p><p>December 2026</p></div></section>`;
  const toc = list.map((p, i) => (p.title ? `<li><a href="#${p.id}"><b>${p.title}</b><span>${i + 2}</span></a></li>` : "")).join("");
  return cover + list.map((p, i) => `<section class="page ${p.cls}" id="${p.id}">${p.body.replace("__TOC__", toc)}<div class="foot"><a href="${SITE}">From messy emails to the best plan</a><span>${i + 2}</span></div></section>`).join("");
}
