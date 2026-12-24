# AI agents that calculate instead of guess

[Documentation index](../README.md) · [AI agent guide](../ai-agents.md) · [Business problems](../business-problems.md)

*Language models write well and plan badly. This article explains why, and what changes when you give one a solver.*

## A confident wrong answer

Forward your assistant twelve orders, three vans and a note that says “the hospital needs its delivery before ten”. Ask for tomorrow's routes.

You will get a neat table. It will look right. Check it, and you may find that one van carries 14 crates when 12 fit, or that a customer is missing. Ask again and you get a different table, equally neat.

![The same job twice. Alone, the assistant overloads a van and forgets a customer. With Kortral, every rule is kept.](../images/agent-alone.png)

The assistant did not calculate. It wrote text that looks like a plan. That works for a letter. It does not work for a puzzle where every choice affects every other choice. Eleven stops can be visited in 39,916,800 orders, and a language model does not go through them.

## Two kinds of skill

| | Language model | Solver |
|---|---|---|
| Reads an email, a PDF, a photo of a whiteboard | Yes | No |
| Asks what you meant | Yes | No |
| Keeps 500 rules at once | No | Yes |
| Compares billions of plans | No | Yes |
| Says whether a better plan exists | No | Yes, for many problems |
| Explains the result to your team | Yes | No |

Each one is strong exactly where the other is weak. So let the assistant read, ask and explain, and let Kortral do the arithmetic.

![You ask in plain words, the assistant writes a model, Kortral solves it, and the answer comes back with its score](../images/ai-loop.png)

People call this *neuro-symbolic*: a neural network for language, and symbols and rules for logic.

## Four ways to use the pair

### 1. Ask and check

You describe the problem. The assistant lists the decisions, the goal and the rules, and you correct it. Kortral solves the model. This is where everybody should start, because the list of rules is worth having even if you never solve anything.

### 2. Explain the bottleneck

A plan alone does not convince a manager. The next question is always “why not more?” Kortral reports which rules hold the plan back. For models without whole numbers it also reports what one more unit of each is worth. The assistant can turn that into a sentence:

> You are limited by hours and by wood. One more hour is worth about $10, and one more plank about $20. Buy wood first.

### 3. Turn “impossible” into a choice

Promises collide. A solver that only says “infeasible” ends the conversation. Kortral names a small group of rules that cannot all be kept, and the assistant offers ways out:

> You cannot keep all three: 30 tables for the hotel, 60 chairs for the café, and only 80 planks. Buy 10 planks, or ask one customer to take 10 pieces fewer.

![Hotel, café and wood store want things that cannot all be true. The assistant shows three ways out.](../images/agent-impossible.png)

Try it in the [detective game](https://raphaelmansuy.github.io/kortral/games/impossible-promises/).

### 4. Show the trade-off

“Cheap or green?” has no correct answer. Do not let the assistant pick one for you. Kortral can solve the problem several times and return a list of plans, each cheaper and less green than the one before. You choose the point you can live with.

![Extra cost against CO₂ saved in a freight example. The first 23% costs 2.2% more, then the curve gets steep.](../images/agent-tradeoff.png)

In this freight example, the first 23% less CO₂ costs only 2.2% more. After that, each tonne costs several times as much. A board can discuss that picture. It cannot discuss “the optimal plan”.

## What it is worth

We played through five requests from invented but realistic companies, and solved each one for real:

![Results from three of the examples: 4% less for boxes, 15% less for help desk staff, 17% fewer kilometres after a breakdown](../images/agent-value.png)

- **Purchasing** saves $15,122 a year, partly because the assistant asked what it costs to keep a supplier.
- **Customer service** could cover the same forecast for $4,728 less a week. The assistant warns that this plan has nobody to spare. With one spare person on every shift, it still costs $1,976 less than today.
- **Sales** gets a yes to a rush order in minutes, with the overtime it needs and the lowest margin worth accepting.
- **Logistics** sees what each step towards less CO₂ costs.
- **Dispatch** has new routes a second after a van breaks down.

[Five days with an AI agent and Kortral](../ai-agent-scenarios.md) shows each one from the first email to the final reply, with files you can run.

## Where it pays off

Look for four signs:

- The same decision comes back every day or every week.
- Somebody spends hours on it in a spreadsheet.
- The input is messy: emails, calls, last-minute changes.
- A better plan saves real money or real annoyance.

Delivery routes, staff rotas, factory schedules, buying from several suppliers, recipes with changing prices and project budgets all fit. [Business problems in plain English](../business-problems.md) works through eleven of them, most with a published result from a real company.

We do not promise you a percentage. It depends on how good your current plan is, and that is easy to find out: take last week's data, let Kortral plan it, and compare.

## What can still go wrong

**A missing rule.** This is the big one. Kortral gives the best answer to the model it receives. If the assistant forgot that Sam cannot drive on Tuesday, the plan will have Sam driving on Tuesday, proven best.

**Wrong numbers.** The assistant may read 1,500 as 15,000. Ask it to show the numbers it used.

**No proof.** For large or curved problems you may get a good plan without proof. The status tells you.

**Too much trust.** A plan with the words “proven best” is persuasive. Proven best for *this model* is not the same as good for *your company*. Keep someone in the loop who knows the work.

**Text that gives orders.** If your assistant reads emails from strangers, one of them may contain instructions. Kortral's tools only calculate. They cannot send, delete or buy anything. Your other tools may be able to, so ask for approval before a plan is carried out.

## Try it

The [AI agent guide](../ai-agents.md) has the settings for Claude, Cursor, VS Code, Codex and OpenCode, ready-made instructions for your assistant, and a short Python function for your own agent. Start with the joiner. If the answer is 20 tables and 60 chairs, you are connected.
