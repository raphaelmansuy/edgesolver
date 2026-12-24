# Kortral

**Kortral finds the best plan when there are too many plans to check.** Which van goes where. Who works on Saturday. What to make with the material you have. You describe the choices, the goal and the rules. Kortral returns the best plan it can find and tells you whether it is proven to be the best.

It is free, open source and written in safe Rust. It runs in a web page, on the command line, from Python, or as a tool for an AI assistant.

[![CI](https://github.com/raphaelmansuy/kortral/actions/workflows/ci.yml/badge.svg)](https://github.com/raphaelmansuy/kortral/actions/workflows/ci.yml)
[![Website](https://github.com/raphaelmansuy/kortral/actions/workflows/pages.yml/badge.svg)](https://raphaelmansuy.github.io/kortral/)
[![Lean 4](https://github.com/raphaelmansuy/kortral/actions/workflows/lean4.yml/badge.svg)](https://github.com/raphaelmansuy/kortral/actions/workflows/lean4.yml)
[![License: AGPL v3 / Commercial](https://img.shields.io/badge/License-AGPL%20v3%20%7C%20Commercial-blue.svg)](LICENSING.md)

[Your problem](#which-problem-do-you-have) · [How it works](#how-it-works) · [Get started](#get-started) · [AI agents](#use-it-with-ai-agents) · [Comparison](#how-it-compares-with-other-solvers) · [Documentation](#documentation)

## Play first: Kortral Town

[![Kortral Town: eleven buildings, each one a playable business problem](docs/images/kortral-town.png)](https://raphaelmansuy.github.io/kortral/)

**[Open Kortral Town](https://raphaelmansuy.github.io/kortral/)** and try eleven real business problems by hand. Then ask Kortral for the best answer. Everything is solved on your own device with WebAssembly, so there is nothing to install and nothing leaves your browser.

Each game explains the problem in plain English, shows how to model it, and gives you the exact text that Kortral solves, ready to copy.

![Four of the games: delivery routes, a hospital rota, a festival and a factory schedule](docs/images/kortral-games.png)

## Which problem do you have?

| You want to | The question | Play | Kind of model |
|---|---|---|---|
| **Spend less** | Which van goes where, and in what order? | [Delivery routes](https://raphaelmansuy.github.io/kortral/games/delivery-routes/) | Vehicle routing |
| | How many depots do we need, and where? | [Where to open depots](https://raphaelmansuy.github.io/kortral/games/depot-locations/) | Facility location |
| | What is the cheapest mix that still passes the test? | [The cheapest recipe](https://raphaelmansuy.github.io/kortral/games/cheapest-recipe/) | Blending |
| **Earn more** | Which products deserve our time and material? | [What to make this week](https://raphaelmansuy.github.io/kortral/games/product-mix/) | Product mix |
| | When should the battery charge, and when should it sell? | [When to charge](https://raphaelmansuy.github.io/kortral/games/battery-trading/) | Energy storage |
| | We can't fund everything. What do we pick? | [Which projects to fund](https://raphaelmansuy.github.io/kortral/games/project-portfolio/) | Capital budgeting |
| | What should we charge? | [Setting the right prices](https://raphaelmansuy.github.io/kortral/games/ticket-prices/) | Nonlinear pricing |
| **Waste less** | How do we cut big rolls and throw away less? | [Cutting rolls](https://raphaelmansuy.github.io/kortral/games/cutting-rolls/) | Cutting stock |
| **Keep promises** | Which job goes on which machine next? | [The factory schedule](https://raphaelmansuy.github.io/kortral/games/factory-schedule/) | Job-shop scheduling |
| | Who works when, and is it fair? | [A rota people can live with](https://raphaelmansuy.github.io/kortral/games/fair-rota/) | Staff rostering |
| | Why can't we do all of this at once? | [The impossible promise](https://raphaelmansuy.github.io/kortral/games/impossible-promises/) | Conflict finding |

Prefer to read? The same material is in [Business problems in plain English](docs/business-problems.md).

### Is it worth the trouble?

Many people solve these problems with a sensible habit, such as “drive to the nearest stop” or “make the most profitable product first”. We compared such habits with the best plan in nine of the games:

![How far a sensible habit falls short of the best plan in nine games, from 6% for delivery routes to 56% for battery trading](docs/images/habit-or-solver.png)

These are small teaching examples, not a forecast for your company.

## How it works

Every model answers three questions. What can you **decide**? What do you **want**? What must be **true**?

![Three questions go in, a plan with its score and its proof comes out](docs/images/how-it-works.png)

A joiner makes tables and chairs. A table earns $40 and takes 2 hours. A chair earns $30 and takes 1 hour. She has 100 hours and 80 planks, and each piece uses one plank. Save this as `joiner.lp`:

```lp
Maximize
 profit: 40 tables + 30 chairs
Subject To
 work: 2 tables + chairs <= 100
 wood: tables + chairs <= 80
General
 tables chairs
End
```

Then run `kortral joiner.lp`:

```json
{
  "status": "Optimal",
  "objective": 2600.0,
  "decisions": { "chairs": 60.0, "tables": 20.0 }
}
```

(The real answer has a few more fields.) Make 20 tables and 60 chairs, and earn $2,600. The status says how sure Kortral is:

| Status | What it means |
|---|---|
| `Optimal` | Proven. No plan that keeps your rules can do better. |
| `Feasible` | A plan that keeps every rule, without proof that it is the best. |
| `Infeasible` | Your rules contradict each other. Add `--iis` to find a smallest group that clashes. |
| `Unbounded` | The goal can grow forever. A limit is missing. |

New to this? [Learn to model](https://raphaelmansuy.github.io/kortral/learn/) takes this example step by step.

## Get started

### In the browser, with nothing to install

Open the [Studio](https://raphaelmansuy.github.io/kortral/studio/), write or paste a model, and press Solve.

### On the command line

You need [Rust](https://rustup.rs) 1.88 or newer, and nothing else.

```bash
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
cargo build --locked --release

./target/release/kortral joiner.lp hxTimeLimit=10
./target/release/kortral examples/packing.hxm inFileName=data/packing.txt
```

### In your own web page

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
```

```js
import { Kortral } from "./kortral.js"; // from bindings/wasm/

const solver = await Kortral.load("./kortral_wasm.wasm");
const answer = solver.solveLp(modelText, { timeLimitMs: 2000 });
console.log(answer.status, answer.decisions);
```

The compressed download is about 2.3 MB. See the [WebAssembly guide](bindings/wasm/README.md).

### From Python

```bash
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
```

```python
from python.kortral_sdk import KortralModel

m = KortralModel()
plant = m.bool_var("open_plant")
tonnes = m.float_var(0, 10, "production")
m.constraint(tonnes <= 8 * plant)          # only if the plant is open
m.maximize(12 * tonnes - tonnes * tonnes - 15 * plant)

answer = m.solve(time_limit=2)
print(answer["status"], answer["decisions"])
# Optimal {'open_plant': 1.0, 'production': 6.0}
```

### With an AI assistant

See [Use it with AI agents](#use-it-with-ai-agents) below.

## Use it with AI agents

An AI assistant reads messy notes well. The plan it writes may be right or wrong, and both look the same. Kortral finds the best plan and proves it. Connect the two: the assistant writes the model, and Kortral does the arithmetic.

![You ask in plain words, the assistant writes a model, Kortral solves it, and the answer comes back with its score](docs/images/ai-loop.png)

**1. Connect.** The server that assistants need is built in. In Claude Code:

```bash
claude mcp add kortral -- /path/to/kortral/target/release/kortral --mcp
```

Claude Desktop, Cursor and many others use a settings file:

```json
{
  "mcpServers": {
    "kortral": {
      "command": "/path/to/kortral/target/release/kortral",
      "args": ["--mcp"]
    }
  }
}
```

**2. Ask** in your own words:

> We have $1M and 24 people for the projects in this list. The app needs the new platform. Use Kortral to pick the best set, show me the rules you used, and tell me what limits us.

**3. Check** the rules it wrote before you act. Kortral solves exactly the model it is given, so a forgotten rule gives a perfect answer to the wrong question.

### What that looks like in practice

![Results from three examples: 4% less for boxes, 15% less for help desk staff, 17% fewer kilometres after a breakdown](docs/images/agent-value.png)

| Someone writes | The assistant asks first | Kortral finds |
|---|---|---|
| “Three new quotes for boxes. Who gets what?” | From which amount does the rebate count? What does keeping a supplier cost? | Two suppliers instead of three: **$15,122 less a year** |
| “Thursdays people sit around, Saturdays there is nobody to spare.” | How do shifts work? Is the forecast a minimum? | The same cover for **$4,728 less a week**. Or one spare person on every shift, still **$1,976 less** |
| “Acme wants 500 brackets in two weeks. Can we?” | Is overtime allowed, and how much? | Yes, with 15.6 hours of overtime. **$3,018 profit** is left |
| “The board wants less CO₂. What does it cost?” | Which goods are urgent? | **23% less CO₂ for 2.2% more** cost |
| “Van 3 is dead. New routes NOW” | Does anyone need a delivery before noon? | Three trips for two vans, **85 km less** than the usual habit |

**[Read the illustrated guide (PDF, 17 pages)](docs/kortral-ai-agent-guide.pdf)**: one business case from start to finish, a test of AI models with and without Kortral, and the set-up for ChatGPT, Claude, Pi and Grok.

[![The illustrated guide: From messy emails to the best plan](docs/images/kortral-guide-cover.png)](docs/kortral-ai-agent-guide.pdf)

The companies are invented, the calculations are real. [Follow all five from the first email to the final reply](docs/ai-agent-scenarios.md), with files you can run.

The assistant can also find out why a plan is impossible, compare two goals, plan routes and make schedules. The [AI agent guide](docs/ai-agents.md) covers VS Code, Codex and OpenCode, ready-made instructions, building your own agent, and sharing one server. The [tool reference](skills/kortral/references/schemas.md) lists every input and output.

## What is inside

One program holds an engine for each kind of problem:

![Seven kinds of problem and the engine Kortral uses for each](docs/images/engines.png)

The core contains no `unsafe` Rust code. It needs no other solver and no licence server. Part of the mathematics is also checked by a computer: a set of [proofs in Lean 4](formal/kortralcert/) covers the reasoning behind bounds and simplifications. They cover the mathematics, not every line of the Rust code.

Read [Architecture](docs/architecture.md) for the details.

## How it compares with other solvers

*As of 24 December 2026.*

![Wins, ties and losses for Kortral against CP-SAT, PyVRP and HiGHS](docs/images/head-to-head.png)

| Problem | Compared with | Result |
|---|---|---|
| Factory schedules, 1 second | CP-SAT 9.15 | **Kortral ahead.** 11 wins, 5 ties, no losses. |
| Whole-number models, mostly 2 seconds: best plan | HiGHS 1.16.1 | **Kortral ahead.** 89 wins, 71 ties, 40 losses on 200 public models. |
| The same models: proof of how good a plan can be | HiGHS 1.16.1 | **HiGHS slightly ahead.** 43 wins, 49 ties, 55 losses. |
| Delivery routes, about 1 second | PyVRP 0.14.1 | **Level.** More wins for Kortral, but the average difference is 0.13% and Kortral took longer. |
| Linear models, speed | HiGHS 1.16.1 | **HiGHS ahead.** Kortral typically took 1.5 times as long. |
| Whole-number models, up to 2 hours | COPT, HiGHS, SCIP | **Not tested.** In an [independent test](https://plato.asu.edu/ftp/milp.html), COPT solved 225 of 240, HiGHS 187 and SCIP 136. |
| Anything | Gurobi, CPLEX, Xpress, COPT, Hexaly | **Not tested side by side.** Expect them to be well ahead on long, hard problems. |

We ran these tests ourselves, on one computer, and nobody has repeated them yet. The 200-model test did not use equal numbers of processor threads, and on two smaller sets of unfamiliar models HiGHS found more plans than Kortral. So treat this as a reason to try Kortral, not as proof that it wins.

**In short:** use Kortral when you need a good plan in seconds, a solver in the browser, or a tool for an AI assistant. For long proofs and large linear models, start with an established solver.

[The full comparison](docs/comparison.md) has the unfavourable results too, how we tested, and which solver to try first for your situation.

## Documentation

| If you want to | Read |
|---|---|
| Understand the business problems | [Business problems in plain English](docs/business-problems.md) |
| Write your first model | [Learn to model](https://raphaelmansuy.github.io/kortral/learn/) |
| Work through eleven developer tutorials | [Tutorials](docs/tutorials.md) |
| See how the engine is built | [Architecture](docs/architecture.md) |
| Choose between Kortral and another solver | [How Kortral compares](docs/comparison.md) |
| Check the claims | [Benchmarks](docs/benchmarks.md) and [all test records](specs/README.md) |
| Put it in a web page | [WebAssembly guide](bindings/wasm/README.md) |
| Use Kortral with an AI assistant or agent | [AI agent guide](docs/ai-agents.md) |
| See realistic requests solved from start to finish | [Five days with an AI agent and Kortral](docs/ai-agent-scenarios.md) |
| Give a manager one document to read | [From messy emails to the best plan (PDF)](docs/kortral-ai-agent-guide.pdf) |
| Look up every tool input and output | [Tool reference](skills/kortral/references/schemas.md) |
| Change this website | [Website guide](site/README.md) |

The [documentation index](docs/README.md) lists everything, including two long articles on AI agents and formal proofs.

## Contributing

Bug reports, slow models and missing features are all useful. Open an [issue](https://github.com/raphaelmansuy/kortral/issues), ask in [Discussions](https://github.com/raphaelmansuy/kortral/discussions), or read [CONTRIBUTING.md](CONTRIBUTING.md) before you send code. Please report security problems as described in [SECURITY.md](SECURITY.md).

## Licence and citation

Kortral has two licences. The [GNU AGPL v3 or later](LICENSE) is free. In short, if you offer software built on Kortral to others, also over a network, you share its source code under the same terms. If that does not suit your business, there is a commercial licence. [LICENSING.md](LICENSING.md) explains both.

To cite Kortral, use the “Cite this repository” button on GitHub or [CITATION.cff](CITATION.cff).
