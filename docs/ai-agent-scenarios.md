# Five days with an AI agent and Kortral

[Documentation index](README.md) · [AI agent guide](ai-agents.md) · [Business problems](business-problems.md)

Five requests as they arrive in real companies: incomplete, urgent and in ordinary words. For each one you see what the assistant asks, the business written as decisions, goal and rules, the answer from Kortral, and the reply to the person who asked.

![What the assistant and Kortral found: 4% less for boxes, 15% less for help desk staff, 17% fewer kilometres after a breakdown](images/agent-value.png)

**The companies and their numbers are invented. The calculations are real.** Every result below comes from solving the files in [`examples/agents/`](../examples/agents/). You can repeat them.

| Scenario | Who asks | What it is worth here |
|---|---|---|
| [1. Three quotes for boxes](#1-three-quotes-for-boxes) | Purchasing | $15,122 a year |
| [2. The help desk roster](#2-the-help-desk-roster) | Customer service | $1,976 a week with a spare person on every shift, $4,728 without |
| [3. The rush order](#3-the-rush-order) | Sales | A yes in minutes, and $3,018 profit |
| [4. Cheaper or greener](#4-cheaper-or-greener) | Logistics | 23% less CO₂ for 2.2% more cost |
| [5. The broken van](#5-the-broken-van) | Dispatch, at 8:10 | 85 km less than the usual habit |

---

## 1. Three quotes for boxes

### The request

> **From:** Purchasing manager
>
> Attached are the new quotes from Northpack, BoxCo and Kartona. BoxCo now gives 6% back if we spend enough with them. Same quantities as last year. What should we order from whom? I need it for Thursday.

### What the assistant asks

A careful assistant reads the three PDFs and then asks before it calculates:

1. “From which amount does BoxCo pay the 6%?” *$180,000 a year, on everything.*
2. “May one supplier deliver everything?” *No. For small and medium boxes, nobody gets more than 70%.*
3. “What does it cost you to have a supplier at all?” *About $9,000 a year for audits and paperwork.*
4. “Is there a smallest order?” *50,000 pieces of an item.*

None of this was in the email. The third question changes the result.

### The business as a model

| | In words | Example |
|---|---|---|
| **Decide** | How many of each item from each supplier. Which suppliers to keep. Whether to reach the rebate. | `northpack_small`, `use_kartona`, `rebate` |
| **Goal** | Lowest yearly cost: goods, plus $9,000 for each supplier, minus the rebate | |
| **Rules** | Buy what we need of every item | small boxes: 900 thousand |
| | No supplier delivers more than it can | Kartona: 700 thousand |
| | At most 70% of small and medium boxes from one supplier | small from BoxCo at most 630 thousand |
| | An order is either zero or at least 50 thousand | |
| | The rebate counts only from $180,000 | |

The rebate is the tricky part. It is a yes-or-no decision with two rules: *if yes, spend at least $180,000*, and *if no, nothing comes back*. Full model: [`buying.json`](../examples/agents/buying.json), 29 decisions and 52 rules.

### The answer

`Optimal`, in well under a second.

| Thousand pieces | Northpack | BoxCo | Kartona |
|---|---:|---:|---:|
| Small boxes | 630 | 270 | – |
| Medium boxes | 180 | 420 | – |
| Large boxes | 110 | 140 | – |
| Tape | 50 | 70 | – |

| | Cost a year |
|---|---:|
| Last year's split at the new prices | $385,510 |
| Best plan | **$370,388** |

### The reply

> Order from two suppliers instead of three. That puts you just over the threshold for BoxCo's rebate ($11,342) and saves the yearly cost of a third supplier. Together with the new split it saves **$15,122 a year**.
>
> Surprising but correct: BoxCo's large boxes are the most expensive of the three, and you still buy some there. They are what gets you over the threshold.
>
> **Please check:** you would no longer buy from Kartona, which has the best price for large boxes. Do you want to keep it for safety?

### The next question

> “I would rather keep Kartona. What does that cost me?”

The assistant adds one rule, *use Kartona = 1*, and solves again: $374,502. Keeping the third supplier costs **$4,115 a year**, and the plan is still $11,008 better than today. Now it is a choice with a price tag, and the manager can make it in a minute.

---

## 2. The help desk roster

### The request

> **From:** Head of customer service
>
> We are open seven days, early and late. Thursdays people sit around, Saturdays there is nobody to spare. Can we do better without hiring? Forecast is in the sheet.

### What the assistant asks

1. “How do people work?” *Full-time: five days in a row, then two free. Students: Saturday and Sunday only, at most six.*
2. “What does a shift cost?” *$192. Weekend days $40 more, late shifts $16 more.*
3. “Is the forecast a minimum, or may we be one short?” *A minimum.*

### The business as a model

| | In words |
|---|---|
| **Decide** | How many full-timers start their five days on Monday, on Tuesday and so on, for each shift. How many students. |
| **Goal** | Lowest wage cost for the week |
| **Rules** | On each day and shift, at least as many people as the forecast says |
| | At most six students |

The trick is to decide **start days**, not days. Someone who starts on Thursday works Thursday to Monday. Every plan then keeps the “five in a row” rule by itself. Model: [`help-desk.json`](../examples/agents/help-desk.json), 16 decisions and 15 rules.

### The answer

`Optimal`, in well under a second.

| Full-timers starting on | Mon | Tue | Thu | Fri | Sat | Students |
|---|---:|---:|---:|---:|---:|---:|
| Early | 8 | 1 | 3 | 1 | 2 | 0 |
| Late | 5 | 2 | 3 | – | 1 | 2 |

| | Full-timers | Students | Cost a week |
|---|---:|---:|---:|
| Today: one team from Monday, one from Thursday | 29 | 6 | $32,480 |
| Best plan | **26** | **2** | **$27,752** |

### The reply

> You can cover the same forecast for **$4,728 less a week**, about 15%. Today your two teams overlap on Thursday, Friday and Monday, so on Thursday eight people more than the forecast are at work. More start days fit the forecast almost exactly.
>
> **Please think about this before you use it:** the plan has almost no spare people. If someone is ill on Monday, you are one short. It also needs three full-timers fewer than you have. Shall I plan one spare person for every shift?

The second paragraph matters more than the first. A solver removes every bit of slack it is not told to keep. A good assistant says so.

### The next question

> “Yes. One spare person, every shift, every day.”

The assistant raises all fourteen forecasts by one and solves again ([`help-desk-one-spare.json`](../examples/agents/help-desk-one-spare.json)):

| | Full-timers | Students | Cost a week |
|---|---:|---:|---:|
| Today | 29 | 6 | $32,480 |
| Lowest cost, nobody to spare | 26 | 2 | $27,752 |
| **One spare person on every shift** | **29** | **1** | **$30,504** |

This is the plan to choose. It costs **$1,976 less a week** than today, keeps all 29 full-timers and survives a phone call at seven in the morning. The cheapest plan was not the best one. It was the start of the right question.

---

## 3. The rush order

### The request

> **From:** Sales
>
> Acme wants 500 brackets in two weeks. Good margin, $9 each. Can we do it? They want an answer today!!

### First answer: no

The assistant knows the orders already promised and the hours on two machines. It adds Acme's order and asks Kortral. The status is `Infeasible`. It then asks which rules clash:

| Rule | In words |
|---|---|
| `press_hours_week1`, `press_hours_week2` | 80 press hours each week |
| `brackets_due_by_week2` | 1,500 brackets for existing customers |
| `housings_due_by_week2` | 630 housings for existing customers |
| `rush_order_acme` | 500 brackets for Acme |

The assembly line and the first delivery date are not in the list. They are not the problem, and nobody needs to discuss them. Model: [`rush-order.json`](../examples/agents/rush-order.json).

### Second answer: yes, if

“No” does not help sales. So the assistant asks for each rule: *if only this one gives way, how little is enough?*

| If only this gives way | Smallest change |
|---|---|
| Acme's order | Deliver 188 now and 312 later |
| The housings | 130 of them late |
| The other brackets | 312 of them late |
| The press | 15.6 hours of overtime |

Overtime on the press costs $95 an hour, and at most 12 hours a week are allowed. The model with overtime ([`rush-order-overtime.json`](../examples/agents/rush-order-overtime.json)) is `Optimal`: 12 hours in the first week and 3.6 in the second, for **$1,482**.

### The reply

> **Yes, you can promise it.** It takes 15.6 hours of overtime on the press and nobody else's order is late.
>
> | | |
> |---|---:|
> | Margin on 500 brackets | $4,500 |
> | Overtime | −$1,482 |
> | **Left** | **$3,018** |
>
> For the negotiation: each extra bracket costs $4.75 in overtime. Below that margin, say no.
>
> **Please confirm with the shop floor** that 12 hours of overtime in the first week are possible. That uses the whole allowance.

The $4.75 is the *shadow price* of the rush order. Kortral reports it when you ask for `compute_duals`.

---

## 4. Cheaper or greener

### The request

> **From:** Head of logistics
>
> The board wants less CO₂ from freight. How much does that cost us? Please no lecture, just numbers.

### The business as a model

Five destinations and 1,610 tonnes a month, all by truck today. Rail is cleaner and a little more expensive.

| | In words |
|---|---|
| **Decide** | Tonnes by truck and by rail to each city |
| **Goal 1** | Lowest cost |
| **Goal 2** | Least CO₂ |
| **Rules** | Everything arrives. Urgent goods go by truck. At most 1,000 tonnes by rail. |

There are two goals and no honest way to merge them. The assistant calls `kortral_pareto_sweep`, which returns several plans, each cleaner and dearer than the one before. Model: [`freight.json`](../examples/agents/freight.json).

### The answer

![Extra cost against CO₂ saved. The first 23% costs 2.2% more. After that the curve gets steep.](images/agent-tradeoff.png)

| Plan | Cost a month | CO₂ | Extra cost | Less CO₂ |
|---|---:|---:|---:|---:|
| All by truck | $117,100 | 92.8 t | – | – |
| B | $118,342 | 82.3 t | 1.1% | 11% |
| **C** | **$119,653** | **71.7 t** | **2.2%** | **23%** |
| D | $123,303 | 61.2 t | 5.3% | 34% |
| E | $129,887 | 50.6 t | 10.9% | 45% |

### The reply

> For **$2,553 a month** you cut CO₂ by **23%**, about $121 for each tonne. After that it gets expensive: the step from D to E costs about $623 a tonne.
>
> Plan C moves the goods for Hamburg and Milan to rail and leaves the rest almost as it is. I would show the board C and D. The choice is theirs, because no calculation can tell you what a tonne of CO₂ is worth to your company.

---

## 5. The broken van

### The request

> **From:** Dispatch, 8:10 in the morning
>
> van 3 is dead. 14 stops today, 48 boxes, 17 fit in a van. need new routes NOW

### The business as a model

Places, boxes and the capacity of a van. `kortral_solve_vrp` needs nothing else. Model: [`broken-van.json`](../examples/agents/broken-van.json).

48 boxes at 17 a van need at least three trips. With two vans left, one of them drives twice. The assistant has to notice this. **Kortral does not know how many vans you have.**

### The answer

Half a second later:

| Trip | Stops | Boxes | Distance |
|---|---|---:|---:|
| 1 | Bookshop, Vet, Museum, Pool, Library, Cafe Rosa | 16 | 145.5 km |
| 2 | School East, Pharmacy, Gym, Office Park | 17 | 145.4 km |
| 3 | Bakery Lund, Hotel Nord, Clinic, Cinema | 15 | 122.1 km |

Together 413 km. The usual habit, always driving to the nearest stop that fits, gives 498 km.

### The reply

> Three trips for two vans. **Van 1** drives trip 3 first, because it is the shortest, comes back, loads again and drives trip 1. **Van 2** drives trip 2.
>
> The customers on trip 1 will get their boxes in the afternoon. Shall I write to them? I have drafted a message.
>
> Two warnings: the distances are straight lines, so real roads are longer. And I do not know if anyone needs a delivery before noon. Tell me, and I will change the order.

This is a good plan, not a proven one. We checked this map with an exact method afterwards: the shortest possible is 410 km, so Kortral was 0.7% above it.

---

## What the five have in common

1. **The questions were worth as much as the answers.** The $9,000 for each supplier, the five days in a row, the twelve hours of overtime: none of it was in the request.
2. **Rules had names of people and things.** So every clash could be explained in one sentence.
3. **The first answer started a conversation.** “What if we keep Kartona?” took one new rule and one second. “One spare person on every shift” gave a better plan than the cheapest one.
4. **The assistant said what it did not know**: illness, roads, opening hours, the shop floor.
5. **A person decided.** Each time.

## Try them

Send a file to Kortral yourself:

```bash
kortral --solve-json  examples/agents/buying.json
kortral --solve-json  examples/agents/rush-order.json --iis
kortral --pareto-json examples/agents/freight.json
kortral --solve-vrp   examples/agents/broken-van.json
```

Or give the job to your assistant. After [connecting it](ai-agents.md#1-connect-your-assistant), paste this:

```text
Read examples/agents/buying.json. Explain the business in plain words:
what is decided, what is the goal, and what are the rules.
Solve it with Kortral. Compare it with examples/agents/buying-today.json.
Then tell me what changes if BoxCo lowers its rebate to 4%,
and which questions you would ask me before I sign.
```

To use your own numbers, change the lists at the top of each part in [`make.py`](../examples/agents/make.py), and run it again.
