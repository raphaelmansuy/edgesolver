"""Run after cargo build --locked --release --example industrial. Requires openpyxl."""

import csv
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, "scripts")
from bottleneck import inputs, replay
from vendor import ints

source, data, _ = inputs(all_sizes=True)
assert source == Path("tmp/vendor/jobshop.hxm").read_bytes()
writer = None
with tempfile.TemporaryDirectory() as folder:
    for i in range(81, 91):
        path = Path(folder) / f"lta{i}.in"
        path.write_text(data[path.stem][2])
        cached = Path("tmp") / path.name
        if cached.exists():
            assert path.read_bytes() == cached.read_bytes()
        if sys.argv[1:] and str(i) not in sys.argv[1:]:
            continue
        out = Path(folder) / path.stem
        result = json.loads(
            subprocess.check_output(
                [
                    "target/release/examples/industrial",
                    "tmp/vendor/jobshop.hxm",
                    path,
                    "1",
                    "10",
                    out,
                    "4",
                ],
                timeout=120,
            )
        )
        orders = list(map(ints, out.read_text().splitlines()))
        assert replay((1000, 1000, path.read_text()), orders) == result["ub"]
        row = dict(
            instance=path.stem,
            **result,
            sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
        )
        if writer is None:
            writer = csv.DictWriter(
                sys.stdout, fieldnames=list(row), lineterminator="\n"
            )
            writer.writeheader()
        writer.writerow(row)
        sys.stdout.flush()
