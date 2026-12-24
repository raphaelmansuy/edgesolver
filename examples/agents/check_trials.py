"""Checks the answers in trials.json against the rules in the requests. No solver is used.

    python3 examples/agents/check_trials.py

trials.json holds what AI assistants answered in December 2026: alone, and with Kortral.
"""

import importlib.util
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).parent
spec = importlib.util.spec_from_file_location("make", HERE / "make.py")
sys.dont_write_bytecode = True
make = importlib.util.module_from_spec(spec)
spec.loader.exec_module(make)

BEST = {"shortage": 2631415.0, "orderbook": 2697202.4, "workshop": 960, "delivery-day": 978.8}


def shortage(a):
    broken, profit, packs, hours = [], 0, 0, 0
    x, extra = a["second_source_packs"], a["extra_hours"]
    for c, lines in make.ORDERS.items():
        for m, (ordered, margin) in lines.items():
            n = a[f"{c}_{m}"]
            if not 0 <= n <= ordered:
                broken.append(f"{c} {m}")
            profit, packs, hours = profit + n * margin, packs + n * make.PACKS[m], hours + n * make.HOURS[m]
    kept = {
        "chain": a["chain_city"] >= 1440 and a["chain_trekking"] >= 720,
        "bikeshare": a["bikeshare_city"] == 1600,
        "post": a["post_cargo"] >= 630,
        "nordic": a["nordic_trekking"] >= 500,
    }
    profit -= sum(p for c, p in make.PENALTY.items() if not kept[c])
    profit -= (45000 + 85 * x if x else 0) + (60000 + 14 * extra if extra else 0)
    if (x and not 600 <= x <= 1500) or extra > 4000 or packs > 6000 + x or hours > 15000 + extra + 1e-6:
        broken.append("limits")
    return round(profit, 2), broken


def orderbook(a):
    broken, profit, packs, motors, hours = [], 0, 0, 0, dict.fromkeys(make.PLANTS, 0)
    for c in make.order_book():
        got = dict(a["deliveries"].get(c["id"]) or {})
        plant = got.pop("plant", None)
        for m, n in got.items():
            if not n:
                continue
            if plant not in hours or m not in c["lines"] or not 0 <= n <= c["lines"][m][0] or n != int(n):
                broken.append(f"{c['id']} {m}")
                continue
            p, e, h = make.MODELS[m]
            profit += n * (c["lines"][m][1] - c["freight"][plant])
            packs, motors, hours[plant] = packs + n * p, motors + n * e, hours[plant] + n * h
        if any(got.get(m, 0) < -(-q * c["need"] // 100) for m, (q, _) in c["lines"].items()):
            profit -= c["penalty"]
    x = a.get("second_source_packs", 0)
    profit -= 45000 + 85 * x if x else 0
    if (x and not 600 <= x <= make.BOOK_EXTRA_PACKS) or packs > make.BOOK_PACKS + x or motors > make.BOOK_MOTORS:
        broken.append("packs or motors")
    for p, (normal, most, start) in make.PLANTS.items():
        extra = a.get(f"extra_hours_{p}", 0)
        profit -= start + 14 * extra if extra else 0
        if extra > most or hours[p] > normal + extra + 1e-6:
            broken.append(f"hours {p}")
    return round(profit, 2), broken


def workshop(a):
    broken, busy, finish = [], {}, 0
    for j, job in enumerate(make.batches()):
        batch, ready = f"B{j + 1:02d}", 0
        for s, minutes in job:
            station = make.STATIONS[s]
            start = a["starts"][batch][station]
            if start < ready:
                broken.append(f"{batch} {station} starts too early")
            ready = start + minutes
            busy.setdefault(station, []).append((start, ready))
        finish = max(finish, ready)
    for station, times in busy.items():
        times.sort()
        if any(b[0] < a_[1] for a_, b in zip(times, times[1:])):
            broken.append(f"{station} overlaps")
    return finish, broken


def delivery_day(a):
    data = json.loads((HERE / "delivery-day.json").read_text())
    at = {c["name"]: (c["x"], c["y"], c["demand"]) for c in data["customers"]}
    depot = (data["depot"]["x"], data["depot"]["y"], 0)
    broken, km = [], 0
    if sorted(s for r in a["routes"] for s in r) != sorted(at):
        broken.append("stops")
    for r in a["routes"]:
        way = [depot, *(at[s] for s in r), depot]
        km += sum(math.dist(p[:2], q[:2]) for p, q in zip(way, way[1:]))
        if sum(p[2] for p in way) > data["capacity"]:
            broken.append("load")
    return round(km, 1), broken


RULES = {"shortage": shortage, "orderbook": orderbook, "workshop": workshop, "delivery-day": delivery_day}
CLAIM = {"shortage": "claimed_profit", "orderbook": "claimed_profit", "workshop": "claimed_finish", "delivery-day": "claimed_km"}


def results():
    for t in json.loads((HERE / "trials.json").read_text()):
        score, broken = RULES[t["case"]](t["answer"]) if t["answer"] else (None, [])
        claim = t["answer"].get(CLAIM[t["case"]]) if t["answer"] else None
        yield {**{k: t[k] for k in ("case", "model", "kortral", "seconds", "tokens")}, "score": score, "claimed": claim, "broken": broken, "best": score is not None and abs(score - BEST[t["case"]]) < 0.06}


if __name__ == "__main__":
    if "--json" in sys.argv:
        print(json.dumps(list(results())))
    else:
        for r in results():
            print(f"{r['case']:13}{r['model']:17}{'with Kortral' if r['kortral'] else 'alone':14}{r['seconds']:>5.0f} s{r['tokens']:>8,} tokens  score {r['score']}  claimed {r['claimed']}  {'BEST' if r['best'] else ''}  {'; '.join(r['broken'])}")
