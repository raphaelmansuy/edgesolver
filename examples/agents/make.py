"""Writes the models behind docs/ai-agent-scenarios.md. Run from the repository root:

    python3 examples/agents/make.py

The business data are invented. Every result in the document comes from solving these files.
"""

import json
import random
from pathlib import Path

HERE = Path(__file__).parent


def rule(name, terms, sense, rhs):
    return {"name": name, "terms": {k: round(v, 6) for k, v in terms.items() if v}, "sense": sense, "rhs": rhs}


def var(name, kind="continuous", lb=0, ub=None):
    out = {"name": name, "type": kind, "lb": lb}
    if ub is not None:
        out["ub"] = ub
    return out


def save(name, variables, rules, sense, goal, **more):
    terms = {k: round(v, 6) for k, v in goal.items() if v}
    offset = {"offset": more.pop("offset")} if "offset" in more else {}
    model = {"variables": variables, "constraints": rules, "objective": {"sense": sense, "terms": terms, **offset}, **more}
    parts = []
    for key, value in model.items():
        if isinstance(value, list):
            rows = ",\n".join("    " + json.dumps(x) for x in value)
            parts.append(f'  "{key}": [\n{rows}\n  ]')
        else:
            parts.append(f'  "{key}": {json.dumps(value)}')
    (HERE / f"{name}.json").write_text("{\n" + ",\n".join(parts) + "\n}\n")


# ------------------------------------------------------------------ 1. Buying boxes from three suppliers
# Quantities in thousands a year, prices in dollars per thousand.
NEED = {"small": 900, "medium": 600, "large": 250, "tape": 120}
PRICE = {
    "northpack": {"small": 142, "medium": 210, "large": 388, "tape": 95},
    "boxco": {"small": 150, "medium": 205, "large": 402, "tape": 88},
    "kartona": {"small": 138, "medium": 214, "large": 371, "tape": 101},
}
CAPACITY = {"northpack": 1100, "boxco": 900, "kartona": 700}
SUPPLIER_COST = 9000  # audits, meetings and paperwork for each supplier we keep
REBATE, REBATE_FROM = 0.06, 180000  # BoxCo: 6% off everything from $180,000 a year
MIN_LOT = 50


def buying(name, fixed=None):
    v, r, goal = [], [], {}
    for s in PRICE:
        v.append(var(f"use_{s}", "binary"))
        goal[f"use_{s}"] = SUPPLIER_COST
        for i in NEED:
            v += [var(f"{s}_{i}", ub=NEED[i]), var(f"order_{s}_{i}", "binary")]
            goal[f"{s}_{i}"] = PRICE[s][i]
            r.append(rule(f"min_lot_{s}_{i}", {f"{s}_{i}": 1, f"order_{s}_{i}": -MIN_LOT}, ">=", 0))
            r.append(rule(f"only_if_ordered_{s}_{i}", {f"{s}_{i}": 1, f"order_{s}_{i}": -NEED[i]}, "<=", 0))
            r.append(rule(f"only_if_used_{s}_{i}", {f"order_{s}_{i}": 1, f"use_{s}": -1}, "<=", 0))
        r.append(rule(f"capacity_{s}", {f"{s}_{i}": 1 for i in NEED}, "<=", CAPACITY[s]))
    for i in NEED:
        r.append(rule(f"need_{i}", {f"{s}_{i}": 1 for s in PRICE}, "=", NEED[i]))
    for i in ("small", "medium"):
        for s in PRICE:
            r.append(rule(f"max_70_percent_{i}_{s}", {f"{s}_{i}": 1}, "<=", 0.7 * NEED[i]))
    # The rebate: "saved" is 6% of what we spend at BoxCo, but only if we reach the threshold.
    spend = {f"boxco_{i}": PRICE["boxco"][i] for i in NEED}
    v += [var("rebate", "binary"), var("saved", ub=30000)]
    r.append(rule("rebate_needs_enough_spend", {**spend, "rebate": -REBATE_FROM}, ">=", 0))
    r.append(rule("rebate_is_6_percent", {**{k: -REBATE * p for k, p in spend.items()}, "saved": 1}, "<=", 0))
    r.append(rule("rebate_only_if_reached", {"saved": 1, "rebate": -30000}, "<=", 0))
    goal["saved"] = -1
    for x, value in (fixed or {}).items():
        r.append(rule(f"today_{x}", {x: 1}, "=", value))
    save(name, v, r, "min", goal)


buying("buying")
# Today: last year's contract, with most of the volume at the supplier they know best.
today = {f"{s}_{i}": 0 for s in PRICE for i in NEED}
today.update(northpack_small=600, boxco_small=300, northpack_medium=400, boxco_medium=200, kartona_large=250, boxco_tape=120)
buying("buying-today", today)
# "What if we keep Kartona?" The question the purchasing manager asked next.
buying("buying-keep-kartona", {"use_kartona": 1})

# ------------------------------------------------------------------ 2. A help desk that is open seven days
DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
EARLY = [14, 12, 11, 12, 13, 7, 5]
LATE = [9, 8, 8, 9, 10, 8, 6]


def desk(name, fixed=None, spare=0):
    v, r, goal, works = [], [], {}, {}
    for shift in ("early", "late"):
        for d, day in enumerate(DAYS):
            x = f"{shift}_from_{day}"  # full-timers: five days in a row, starting on this day
            v.append(var(x, "integer", ub=20))
            days = [(d + k) % 7 for k in range(5)]
            goal[x] = 5 * 192 + 40 * sum(k >= 5 for k in days) + (5 * 16 if shift == "late" else 0)
            for k in days:
                works.setdefault((shift, k), []).append(x)
        x = f"{shift}_weekend_only"  # part-timers: Saturday and Sunday
        v.append(var(x, "integer", ub=10))
        goal[x] = 2 * (192 + 40) + (2 * 16 if shift == "late" else 0)
        for k in (5, 6):
            works[(shift, k)].append(x)
    for shift, forecast in (("early", EARLY), ("late", LATE)):
        need = [n + spare for n in forecast]
        for k, day in enumerate(DAYS):
            r.append(rule(f"{shift}_{day}_needs_{need[k]}", {x: 1 for x in works[(shift, k)]}, ">=", need[k]))
    r.append(rule("at_most_6_part_timers", {"early_weekend_only": 1, "late_weekend_only": 1}, "<=", 6))
    for x, value in (fixed or {}).items():
        r.append(rule(f"today_{x}", {x: 1}, "=", value))
    save(name, v, r, "min", goal)


desk("help-desk")
# "And with one spare person on every shift?"
desk("help-desk-one-spare", spare=1)
# Today: two teams for each shift, one starting on Monday and one on Thursday, plus weekend staff.
base = {f"{s}_from_{d}": 0 for s in ("early", "late") for d in DAYS}
desk("help-desk-today", {**base, "early_from_mon": 12, "early_from_thu": 4, "late_from_mon": 8, "late_from_thu": 5, "early_weekend_only": 3, "late_weekend_only": 3})

# ------------------------------------------------------------------ 3. Can we accept the rush order?
PRESS = {"brackets": 0.05, "housings": 0.12, "rush": 0.05}
ASSEMBLY = {"brackets": 0.03, "housings": 0.10, "rush": 0.03}


def rush(name, overtime):
    v = [var(f"{p}_week{w}") for p in PRESS for w in (1, 2)]
    r = [
        rule("brackets_due_week1", {"brackets_week1": 1}, ">=", 700),
        rule("brackets_due_by_week2", {"brackets_week1": 1, "brackets_week2": 1}, ">=", 1500),
        rule("housings_due_week1", {"housings_week1": 1}, ">=", 300),
        rule("housings_due_by_week2", {"housings_week1": 1, "housings_week2": 1}, ">=", 630),
        rule("rush_order_acme", {"rush_week1": 1, "rush_week2": 1}, ">=", 500),
    ]
    goal = {}
    for w in (1, 2):
        extra = {}
        if overtime:
            v.append(var(f"overtime_week{w}", ub=12))
            goal[f"overtime_week{w}"] = 95
            extra = {f"overtime_week{w}": -1}
        r.append(rule(f"press_hours_week{w}", {**{f"{p}_week{w}": h for p, h in PRESS.items()}, **extra}, "<=", 80))
        r.append(rule(f"assembly_hours_week{w}", {f"{p}_week{w}": h for p, h in ASSEMBLY.items()}, "<=", 75))
    save(name, v, r, "min", goal or {"rush_week1": 1}, **({"compute_duals": True} if overtime else {}))


rush("rush-order", overtime=False)
rush("rush-order-overtime", overtime=True)

# ------------------------------------------------------------------ 4. Cheaper or greener freight
LANES = {"hamburg": 420, "lyon": 260, "milan": 310, "warsaw": 380, "madrid": 240}  # tonnes a month
# Dollars and kilos of CO2 for each tonne.
TRUCK = {"hamburg": (62, 48), "lyon": (55, 41), "milan": (74, 58), "warsaw": (81, 66), "madrid": (96, 79)}
RAIL = {"hamburg": (66, 14), "lyon": (63, 13), "milan": (79, 17), "warsaw": (99, 20), "madrid": (128, 26)}
URGENT = {"hamburg": 0.2, "lyon": 0.35, "milan": 0.25, "warsaw": 0.15, "madrid": 0.4}  # share that rail is too slow for


def freight():
    v, r, cost, carbon = [], [], {}, {}
    for lane, tonnes in LANES.items():
        for mode, table in (("truck", TRUCK), ("rail", RAIL)):
            x = f"{lane}_{mode}"
            v.append(var(x, ub=tonnes))
            cost[x], carbon[x] = table[lane]
        r.append(rule(f"ship_everything_to_{lane}", {f"{lane}_truck": 1, f"{lane}_rail": 1}, "=", tonnes))
        r.append(rule(f"urgent_goods_to_{lane}_by_truck", {f"{lane}_truck": 1}, ">=", round(tonnes * URGENT[lane], 3)))
    r.append(rule("rail_slots_booked", {f"{lane}_rail": 1 for lane in LANES}, "<=", 1000))
    save("freight", v, r, "min", cost, secondary_objective={"sense": "min", "terms": carbon}, steps=5)


freight()

# ------------------------------------------------------------------ 5. A van breaks down
STOPS = [
    ("Bakery Lund", 22, 71, 4), ("School East", 78, 66, 6), ("Clinic", 64, 82, 3), ("Hotel Nord", 40, 90, 5),
    ("Gym", 85, 40, 3), ("Library", 15, 48, 2), ("Cafe Rosa", 30, 60, 3), ("Office Park", 70, 22, 6),
    ("Vet", 48, 15, 2), ("Museum", 25, 24, 4), ("Cinema", 58, 60, 3), ("Pharmacy", 90, 78, 2),
    ("Pool", 10, 30, 3), ("Bookshop", 36, 38, 2),
]
van = {
    "depot": {"name": "Depot", "x": 50, "y": 50},
    "capacity": 17,
    "customers": [{"name": n, "x": x, "y": y, "demand": d} for n, x, y, d in STOPS],
    "time_limit_ms": 500,
}
(HERE / "broken-van.json").write_text(json.dumps(van, indent=1) + "\n")

# ------------------------------------------------------------------ 6. The battery shortage (the PDF tutorial)
PACKS = {"city": 1, "trekking": 1, "cargo": 2}  # battery packs in each bike
HOURS = {"city": 2.2, "trekking": 3.0, "cargo": 5.5}
ORDERS = {  # customer: model: (bikes ordered, margin for each bike)
    "chain": {"city": (1800, 310), "trekking": (900, 420)},
    "bikeshare": {"city": (1600, 265)},
    "post": {"cargo": (700, 890)},
    "dealers": {"city": (900, 345), "trekking": (1100, 455)},
    "webshop": {"city": (500, 420), "trekking": (700, 540), "cargo": (150, 1150)},
    "nordic": {"trekking": (800, 470)},
}
PENALTY = {"chain": 320000, "bikeshare": 240000, "post": 280000, "nordic": 60000}


def shortage(name, packs=6000, dealers=0.0, second_source=True, second_shift=True, fixed=None):
    v, r, goal = [], [], {}
    bikes = [(c, m) for c in ORDERS for m in ORDERS[c]]
    for c, m in bikes:
        v.append(var(f"{c}_{m}", "integer", ub=ORDERS[c][m][0]))
        goal[f"{c}_{m}"] = ORDERS[c][m][1]
    for c in PENALTY:
        v.append(var(f"keep_{c}", "binary"))
        goal[f"keep_{c}"] = PENALTY[c]  # all penalties are in the offset; a kept contract gives its own back
    v += [var("use_second_source", "binary", ub=int(second_source)), var("second_source_packs", "integer", ub=1500)]
    v += [var("use_second_shift", "binary", ub=int(second_shift)), var("extra_hours", ub=4000)]
    goal.update(use_second_source=-45000, second_source_packs=-85, use_second_shift=-60000, extra_hours=-14)
    r.append(rule("battery_packs", {**{f"{c}_{m}": PACKS[m] for c, m in bikes}, "second_source_packs": -1}, "<=", packs))
    r.append(rule("factory_hours", {**{f"{c}_{m}": HOURS[m] for c, m in bikes}, "extra_hours": -1}, "<=", 15000))
    r.append(rule("second_source_at_least_600", {"second_source_packs": 1, "use_second_source": -600}, ">=", 0))
    r.append(rule("second_source_at_most_1500", {"second_source_packs": 1, "use_second_source": -1500}, "<=", 0))
    r.append(rule("extra_hours_need_second_shift", {"extra_hours": 1, "use_second_shift": -4000}, "<=", 0))
    r.append(rule("chain_80_percent_city", {"chain_city": 1, "keep_chain": -1440}, ">=", 0))
    r.append(rule("chain_80_percent_trekking", {"chain_trekking": 1, "keep_chain": -720}, ">=", 0))
    r.append(rule("bikeshare_all_or_nothing", {"bikeshare_city": 1, "keep_bikeshare": -1600}, "=", 0))
    r.append(rule("post_90_percent", {"post_cargo": 1, "keep_post": -630}, ">=", 0))
    r.append(rule("nordic_at_least_500", {"nordic_trekking": 1, "keep_nordic": -500}, ">=", 0))
    r.append(rule("nordic_at_most_800", {"nordic_trekking": 1, "keep_nordic": -800}, "<=", 0))
    if dealers:
        r.append(rule(f"dealers_at_least_{round(dealers * 100)}_percent", {"dealers_city": 1, "dealers_trekking": 1}, ">=", 2000 * dealers))
    for x, value in (fixed or {}).items():
        r.append(rule(f"demand_{x}", {x: 1}, "=", value))
    save(name, v, r, "max", goal, offset=-sum(PENALTY.values()))


shortage("shortage")
# "And the dealers? They carried us for twenty years."
shortage("shortage-dealers", dealers=0.3)
# "The second supplier is a risk. Keep every contract without it, and give the dealers their share."
shortage("shortage-no-second-source", dealers=0.3, second_source=False, fixed={f"keep_{c}": 1 for c in PENALTY})

# ------------------------------------------------------------------ 7. The same company, the whole order book
# 36 invented customers from a fixed random seed. Also writes the request as an assistant would get it.
MODELS = {"city": (1, 1, 2.2), "trekking": (1, 1, 3.0), "cargo": (2, 1, 5.5), "folding": (1, 0, 1.8), "mountain": (1, 1, 3.6)}  # packs, motors, hours
PLANTS = {"north": (9100, 2000, 35000), "south": (7200, 1500, 28000)}  # hours, extra hours, cost to start a second shift
BOOK_PACKS, BOOK_MOTORS, BOOK_EXTRA_PACKS = 6900, 4600, 1400


def order_book():
    rnd = random.Random(3)
    base = {"city": 310, "trekking": 430, "cargo": 900, "folding": 230, "mountain": 560}
    book = []
    for i in range(36):
        models = rnd.sample(list(MODELS), rnd.choice([1, 2, 2, 3]))
        big = rnd.random() < 0.25
        lines = {}
        for m in models:
            bikes = 10 * rnd.randint(12 if big else 3, 45 if big else 16) // (2 if m == "cargo" else 1)
            lines[m] = (bikes, 5 * round(base[m] * rnd.uniform(0.72, 1.25) / 5))
        value = sum(q * margin for q, margin in lines.values())
        need = rnd.choice([0, 60, 75, 80, 90, 100, 100])
        penalty = 0 if need == 0 else 1000 * max(3, round(value * rnd.uniform(0.08, 0.45) / 1000))
        freight = dict(zip(PLANTS, (rnd.choice([4, 6, 9, 12, 15]), rnd.choice([4, 6, 9, 12, 15]))))
        book.append({"id": f"C{i + 1:02d}", "lines": lines, "need": need, "penalty": penalty, "freight": freight})
    return book


def whole_book(name):
    book = order_book()
    v, r, goal = [], [], {}
    for c in book:
        i = c["id"]
        v += [var(f"{i}_{p}", "binary") for p in PLANTS]
        r.append(rule(f"{i}_one_plant", {f"{i}_{p}": 1 for p in PLANTS}, "<=", 1))
        if c["need"]:
            v.append(var(f"{i}_keep", "binary"))
            goal[f"{i}_keep"] = c["penalty"]
        for m, (bikes, margin) in c["lines"].items():
            for p in PLANTS:
                v.append(var(f"{i}_{m}_{p}", "integer", ub=bikes))
                goal[f"{i}_{m}_{p}"] = margin - c["freight"][p]
                r.append(rule(f"{i}_{m}_only_if_{p}", {f"{i}_{m}_{p}": 1, f"{i}_{p}": -bikes}, "<=", 0))
            if c["need"]:
                least = -(-bikes * c["need"] // 100)
                r.append(rule(f"{i}_{m}_contract", {**{f"{i}_{m}_{p}": 1 for p in PLANTS}, f"{i}_keep": -least}, ">=", 0))
    v += [var("use_second_source", "binary"), var("second_source_packs", "integer", ub=BOOK_EXTRA_PACKS)]
    goal.update(use_second_source=-45000, second_source_packs=-85)
    r.append(rule("second_source_at_most", {"second_source_packs": 1, "use_second_source": -BOOK_EXTRA_PACKS}, "<=", 0))
    r.append(rule("second_source_at_least", {"second_source_packs": 1, "use_second_source": -600}, ">=", 0))
    lines = [(c["id"], m) for c in book for m in c["lines"]]
    for p, (hours, extra, start) in PLANTS.items():
        v += [var(f"shift_{p}", "binary"), var(f"extra_hours_{p}", ub=extra)]
        goal.update({f"shift_{p}": -start, f"extra_hours_{p}": -14})
        r.append(rule(f"extra_hours_{p}_need_shift", {f"extra_hours_{p}": 1, f"shift_{p}": -extra}, "<=", 0))
        r.append(rule(f"factory_hours_{p}", {**{f"{i}_{m}_{p}": MODELS[m][2] for i, m in lines}, f"extra_hours_{p}": -1}, "<=", hours))
    r.append(rule("battery_packs", {**{f"{i}_{m}_{p}": MODELS[m][0] for i, m in lines for p in PLANTS}, "second_source_packs": -1}, "<=", BOOK_PACKS))
    r.append(rule("motors", {f"{i}_{m}_{p}": MODELS[m][1] for i, m in lines for p in PLANTS}, "<=", BOOK_MOTORS))
    save(name, v, r, "max", goal, offset=-sum(c["penalty"] for c in book))

    text = f"""You plan one quarter for an e-bike maker. Find the plan with the highest total profit.

- We have {BOOK_PACKS:,} battery packs and {BOOK_MOTORS:,} motors. A second supplier can send up to {BOOK_EXTRA_PACKS:,} more packs, $85 extra each. It wants an order of at least 600, and using it costs $45,000 for safety tests.
- The north plant has {PLANTS['north'][0]:,} hours. A second shift there gives up to {PLANTS['north'][1]:,} more. It costs ${PLANTS['north'][2]:,} to start plus $14 for each hour used.
- The south plant has {PLANTS['south'][0]:,} hours. A second shift there gives up to {PLANTS['south'][1]:,} more. It costs ${PLANTS['south'][2]:,} to start plus $14 for each hour used.
- Each customer is served from one plant only. Freight for each bike depends on the plant.
- A contract asks for a minimum share of EVERY model the customer ordered (rounded up to whole bikes). If we miss it, we pay the penalty once. We may still deliver fewer bikes and earn their margin. "-" means no contract.
- Never deliver more than was ordered.

| Model | Packs | Motors | Hours |
|---|---|---|---|
""" + "".join(f"| {m} | {a} | {b} | {h} |\n" for m, (a, b, h) in MODELS.items()) + """
Profit = margins - freight - penalties - extra costs.

| Customer | Orders (bikes at margin) | Minimum share | Penalty | Freight from north | Freight from south |
|---|---|---|---|---|---|
"""
    for c in book:
        orders = ", ".join(f"{q} {m} at ${margin:,}" for m, (q, margin) in c["lines"].items())
        share, penalty = (f"{c['need']}%", f"${c['penalty']:,}") if c["need"] else ("-", "-")
        text += f"| {c['id']} | {orders} | {share} | {penalty} | ${c['freight']['north']} | ${c['freight']['south']} |\n"
    (HERE / f"{name}-request.md").write_text(text)


whole_book("orderbook")

# ------------------------------------------------------------------ 8. The workshop: 12 batches through 8 stations
STATIONS = ["cutting", "welding", "grinding", "painting", "drying", "wiring", "assembly", "testing"]


def batches():
    rnd = random.Random(1)
    out = []
    for _ in range(12):
        order = list(range(8))
        rnd.shuffle(order)
        out.append([(s, 5 * rnd.randint(2, 18)) for s in order])
    return out


def workshop(name):
    jobs = batches()
    longest = sum(d for job in jobs for _, d in job)
    variables = [f"var 0..{longest}: B{j + 1:02d}_{STATIONS[s]} :: output_var;" for j, job in enumerate(jobs) for s, _ in job]
    rules = []
    for j, job in enumerate(jobs):
        names = [f"B{j + 1:02d}_{STATIONS[s]}" for s, _ in job] + ["finish"]
        rules += [f"constraint int_lin_le([1,-1],[{a},{b}],{-d});" for a, b, (_, d) in zip(names, names[1:], job)]
    for s, station in enumerate(STATIONS):
        times = [next(d for x, d in job if x == s) for job in jobs]
        starts = ",".join(f"B{j + 1:02d}_{station}" for j in range(len(jobs)))
        rules.append(f"constraint fzn_disjunctive([{starts}],[{','.join(map(str, times))}]);")
    lines = variables + [f"var 0..{longest}: finish :: output_var;"] + rules + ["solve minimize finish;"]
    (HERE / f"{name}.fzn").write_text("\n".join(lines) + "\n")
    text = """You plan the workshop of an e-bike maker. Twelve batches of special frames must go through eight stations. Find the schedule that finishes the last batch as early as possible.

- Each batch visits the stations in the order given. It can start at a station only when it has finished at the one before.
- A station works on one batch at a time. A step that has started is not interrupted.
- Batches may wait between stations. All times are in minutes. Work starts at minute 0.

| Batch | Route (station and minutes) |
|---|---|
"""
    for j, job in enumerate(jobs):
        text += f"| B{j + 1:02d} | " + ", ".join(f"{STATIONS[s]} {d}" for s, d in job) + " |\n"
    (HERE / f"{name}-request.md").write_text(text)


workshop("workshop")

# ------------------------------------------------------------------ 9. A full delivery day: 60 stops
def delivery_day(name):
    rnd = random.Random(1)
    stops = [(f"S{i + 1:02d}", rnd.randint(0, 100), rnd.randint(0, 100), rnd.randint(1, 9)) for i in range(60)]
    data = {
        "depot": {"name": "Depot", "x": 50, "y": 50},
        "capacity": 40,
        "customers": [{"name": n, "x": x, "y": y, "demand": d} for n, x, y, d in stops],
        "time_limit_ms": 2000,
    }
    (HERE / f"{name}.json").write_text(json.dumps(data) + "\n")
    text = """You plan tomorrow's deliveries for an e-bike maker. Find the routes with the shortest total distance.

- Every stop is visited once, by one lorry. A lorry carries at most 40 bikes.
- Every lorry starts and ends at the depot, at x = 50, y = 50. You may use as many lorries as you like.
- Distances are straight lines between the points, in kilometres.

| Stop | x | y | Bikes |
|---|---|---|---|
"""
    text += "".join(f"| {n} | {x} | {y} | {d} |\n" for n, x, y, d in stops)
    (HERE / f"{name}-request.md").write_text(text)


delivery_day("delivery-day")
