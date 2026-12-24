# Use Kortral with AI agents

[Documentation index](README.md) · [Tool inputs and outputs](../skills/kortral/references/schemas.md) · [Agent skill](../skills/kortral/SKILL.md)

An AI assistant is good at reading a messy email. Whether its plan is the best one, or even a correct one, you cannot see. Kortral finds the best plan and proves it. Connect the two, and the assistant writes the model while Kortral does the arithmetic.

![You ask in plain words, the assistant writes a model, Kortral solves it, and the assistant explains the answer](images/ai-loop.png)

**On this page:** [Connect](#1-connect-your-assistant) · [Try it](#2-try-it) · [What the assistant can do](#3-what-the-assistant-can-do) · [Stay safe](#4-five-rules-for-answers-you-can-trust) · [When it is impossible](#5-when-the-answer-is-impossible) · [Build your own agent](#6-build-your-own-agent) · [Share one server](#7-share-one-server) · [Problems](#8-if-something-goes-wrong)

## 1. Connect your assistant

First build Kortral. You need [Rust](https://rustup.rs) 1.88 or newer.

```bash
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral
cargo build --locked --release
pwd   # you need this path below
```

Assistants connect through **MCP**, a common plug for AI tools. The server is part of the `kortral` program, so there is nothing else to install. Replace `/path/to/kortral` with your own path.

**Claude Code**

```bash
claude mcp add kortral -- /path/to/kortral/target/release/kortral --mcp
```

**Claude Desktop, Cursor and most others** (in their MCP settings file)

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

**VS Code** (`.vscode/mcp.json`)

```json
{
  "servers": {
    "kortral": {
      "type": "stdio",
      "command": "/path/to/kortral/target/release/kortral",
      "args": ["--mcp"]
    }
  }
}
```

**Codex** (`~/.codex/config.toml`)

```toml
[mcp_servers.kortral]
command = "/path/to/kortral/target/release/kortral"
args = ["--mcp"]
```

**Pi** (0.99 or newer)

```bash
pi mcp add kortral -- /path/to/kortral/target/release/kortral --mcp
```

**Grok in the terminal**

```bash
grok mcp add kortral -- /path/to/kortral/target/release/kortral --mcp
```

**ChatGPT, Grok Bot and Claude on the web** cannot see a program on your computer. Page 10 of the [PDF guide](kortral-ai-agent-guide.pdf) explains the tunnel for ChatGPT and the shared server for the others.

**OpenCode** (`opencode.json`)

```json
{
  "mcp": {
    "kortral": {
      "type": "local",
      "command": ["/path/to/kortral/target/release/kortral", "--mcp"]
    }
  }
}
```

If your assistant supports skills, also give it the folder [`skills/kortral/`](../skills/kortral/). It teaches the assistant how to choose a tool and check an answer.

## 2. Try it

Ask:

> A joiner makes tables and chairs. A table earns $40 and takes 2 hours. A chair earns $30 and takes 1 hour. She has 100 hours and 80 planks. Each piece uses one plank, and she can sell at most 40 tables. Use Kortral to find the best plan, and show me the rules you used.

The assistant should call `kortral_solve_model` with something like this:

```json
{
  "variables": [
    { "name": "tables", "type": "integer", "lb": 0, "ub": 40 },
    { "name": "chairs", "type": "integer", "lb": 0 }
  ],
  "constraints": [
    { "name": "work", "terms": { "tables": 2, "chairs": 1 }, "sense": "<=", "rhs": 100 },
    { "name": "wood", "terms": { "tables": 1, "chairs": 1 }, "sense": "<=", "rhs": 80 }
  ],
  "objective": { "sense": "max", "terms": { "tables": 40, "chairs": 30 } }
}
```

The right answer is 20 tables and 60 chairs for $2,600, with status `Optimal`. If the assistant answers without calling the tool, ask again and name the tool.

**Ready for something real?** [Five days with an AI agent and Kortral](ai-agent-scenarios.md) follows five business requests from the first email to the final reply: buying from three suppliers, a help desk roster, a rush order, greener freight and a broken van.

## 3. What the assistant can do

| Ask for | Tool | Example |
|---|---|---|
| The best mix, choice or plan | `kortral_solve_model` | “Which of these projects should we fund?” |
| The reason something is impossible | `kortral_diagnose_iis` | “Why can't we meet all these promises?” |
| A trade-off between two goals | `kortral_pareto_sweep` | “Show me cost against late deliveries.” |
| Delivery routes | `kortral_solve_vrp` | “Plan tomorrow's vans.” |
| Schedules, curves, or a model file you already have | `kortral_solve_text` | “Schedule these print jobs.” |
| A check of a model before solving | `kortral_check_hxm` | The assistant does this by itself |
| What this version supports | `kortral_capabilities` | “What can Kortral solve?” |

Every field is described in [Tool inputs and outputs](../skills/kortral/references/schemas.md). For eleven complete models to copy from, see [Business problems in plain English](business-problems.md).

## 4. Five rules for answers you can trust

Kortral solves exactly the model it is given. The weak spot is the step before: the assistant may forget a rule or misread a number. So:

1. **Ask to see the model.** Decisions, goal and rules, in words. Look for what is missing.
2. **Check the status.** `Optimal` is proven. `Feasible` is a good plan without proof. Anything else is not a plan.
3. **Check the violation.** It must be 0 or very close (at most 0.000001).
4. **Test one number yourself.** Add up the hours or the cost of the plan by hand.
5. **Keep a person in charge** of anything that touches safety, health, jobs or large sums.

You can put this in the assistant's standing instructions:

```text
When a question asks for the best plan, schedule, mix, route or selection:
1. List the decisions, the goal and every rule. Ask me about anything unclear.
2. Solve it with a Kortral tool. Never calculate or estimate the answer yourself.
3. Name every rule after the person or thing it comes from.
4. Use the plan only if status is Optimal or Feasible and violation is at most 1e-6.
   Say "proven best" only for Optimal.
5. If the status is Infeasible, call kortral_diagnose_iis with the same model.
   Explain the clash in plain words and offer two or three ways out.
6. Show the plan, its score, the rules that limit it, and what you assumed.
```

## 5. When the answer is “impossible”

This is where the pair works best. Suppose sales promised 30 tables to a hotel and 60 chairs to a café, and there are still only 80 planks. The status is `Infeasible`. The assistant calls `kortral_diagnose_iis` and gets the three rules that clash:

```json
{
  "status": "IisFound",
  "verified_minimal": true,
  "conflicting_constraints": [
    { "index": 0, "name": "wood", "lb": null, "ub": 80 },
    { "index": 1, "name": "promise_to_hotel", "lb": 30, "ub": null },
    { "index": 2, "name": "promise_to_cafe", "lb": 60, "ub": null }
  ]
}
```

(Some fields are left out.) Because the rules have good names, the assistant can write a useful reply:

> The two promises need 90 planks and you have 80. You can buy 10 more planks, deliver 20 tables to the hotel, or deliver 50 chairs to the café. Which do you prefer?

![The three wishes that clash, and three ways out](images/agent-impossible.png)

After your choice, it changes the number and solves again.

## 6. Build your own agent

You do not need MCP. Any program that can start another program can use Kortral: send JSON in, read JSON back.

```bash
kortral --solve-json model.json hxTimeLimit=5     # solve
kortral --solve-json model.json --iis             # find the clash
kortral --solve-vrp  orders.json                  # plan routes
kortral --pareto-json model.json                  # compare two goals
```

Use `-` in place of the file name to send the JSON through standard input. In Python, one function is enough to give an agent the tool:

```python
import json
import subprocess

KORTRAL = "/path/to/kortral/target/release/kortral"


def solve(model: dict, seconds: float = 5) -> dict:
    """Solve a planning model. On a clash, return the rules that cannot all be kept."""
    text = json.dumps(model)

    def run(*flags: str) -> dict:
        done = subprocess.run(
            [KORTRAL, "--solve-json", "-", *flags, f"hxTimeLimit={seconds}"],
            input=text, capture_output=True, text=True, timeout=seconds + 10,
        )
        if done.returncode != 0:
            return {"status": "Error", "message": done.stderr.strip()}
        return json.loads(done.stdout)

    answer = run()
    if answer["status"] == "Infeasible":
        return {"status": "Infeasible", "clash": run("--iis")["conflicting_constraints"]}
    if answer["status"] in ("Optimal", "Feasible") and answer["violation"] <= 1e-6:
        return answer
    return {"status": answer["status"], "message": answer.get("message", "No usable plan.")}
```

Give the model errors back as text. Messages such as “unknown variable” are written so that an assistant can correct its own mistake.

For an agent inside a web page, use the [WebAssembly version](../bindings/wasm/README.md). The data then stays on the visitor's device.

## 7. Share one server

A team or a cloud agent can share one Kortral over HTTP:

```bash
kortral --mcp-http --bind 127.0.0.1:8080 --auth-token "$KORTRAL_TOKEN"
```

The address for agents is `http://127.0.0.1:8080/mcp`. To check that it is running, open `/healthz`. To test it by hand:

```bash
curl http://127.0.0.1:8080/mcp \
  -H "Authorization: Bearer $KORTRAL_TOKEN" \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"kortral_capabilities","arguments":{}}}'
```

- Always set a token. A request without it gets the answer 401.
- Kortral does not encrypt the connection. Outside your own machine, put it behind a web server with HTTPS.
- If a web page calls the server, allow its address with `--allow-origin https://app.example.com`.
- Solving uses a lot of processor time. Limit how many requests can run at once.

### Long solves

Hard models can take minutes. If the assistant supports MCP tasks, a solve with a limit above 15 seconds, or with `"async_task": true`, returns a task number at once. The assistant asks for the result later with `tasks/get`, or stops with `tasks/cancel`. The longest limit is one hour. Assistants without task support simply wait.

## 8. If something goes wrong

| What you see | Likely cause | What to do |
|---|---|---|
| The assistant does not see Kortral | Wrong path, or not restarted | Run the command in a terminal: it should start and wait. Then restart the assistant. |
| It answers without using Kortral | It thought the question was easy | Say “use Kortral”, or add the instructions above. |
| `Infeasible`, but you know it is possible | A rule is wrong, often a unit or a sign | Ask for the clash and check those rules first. |
| `Unbounded` | A limit is missing | Ask: “what stops this from growing forever?” |
| `Unknown` | Time ran out | Allow more time, or remove detail from the model. |
| The plan looks silly | A rule that everybody knows is missing | Tell the assistant the rule and solve again. This is normal. |

## Read more

- [From messy emails to the best plan](kortral-ai-agent-guide.pdf), an illustrated PDF guide with one business case and a test of AI models with and without Kortral
- [Five days with an AI agent and Kortral](ai-agent-scenarios.md), realistic requests with models and results
- [AI agents that calculate instead of guess](articles/neuro-symbolic-ai-agents-with-kortral.md), an article on why this works
- [HXM and FlatZinc guide](../skills/kortral/references/hxm-guide.md), for schedules and curves
