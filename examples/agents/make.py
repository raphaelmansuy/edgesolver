"""Writes the models behind docs/ai-agent-scenarios.md. Run from the repository root:

    python3 examples/agents/make.py

The business data are invented. Every result in the document comes from solving these files.
"""

import json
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
    model = {"variables": variables, "constraints": rules, "objective": {"sense": sense, "terms": terms}, **more}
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
