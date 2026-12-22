"""Reuse the pinned collection and screening rules from assessment 94."""

import csv
from pathlib import Path

code = Path("specs/assessment94/freeze.py").read_text()
history, selection = code.rsplit("seen = set().union", 1)
context = {}
exec(history, context)
context["blocked"].update(
    r["instance"] for r in csv.DictReader(open("specs/assessment94/panel.csv"))
)
exec(
    "seen = set().union"
    + selection.replace('":94:"', '":95:"').replace("count == 3", "count == 2"),
    context,
)
