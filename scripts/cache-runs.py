"""Replay Kortral on the market inputs and independently check every incumbent."""

import csv
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import market

writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(
    "family,instance,engine,seed,limit_s,setup_ms,solve_ms,status,objective,bound,vehicles,method".split(
        ","
    )
)
with TemporaryDirectory() as td:
    root = Path(td)
    market.prepare(root, False)
    with (market.HERE / "local.csv").open() as f:
        for row in csv.DictReader(f):
            if row["engine"] != "ZZ":
                continue
            g, name, seed = row["family"], row["instance"], int(row["seed"])
            setup, solve, *rest = market.zz(root, g, root / name, seed, 1)
            writer.writerow(
                [
                    g,
                    name,
                    "ZZ",
                    seed,
                    1,
                    round(setup * 1000, 5),
                    round(solve * 1000, 5),
                    *rest,
                ]
            )
            sys.stdout.flush()
