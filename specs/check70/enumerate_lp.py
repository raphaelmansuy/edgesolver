"""Check signed integer LPs by enumeration, source comparison and VIPR."""

from contextlib import redirect_stdout
from io import StringIO
from itertools import product
import json
from pathlib import Path
from random import Random
from subprocess import check_output
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path("scripts").resolve()))
from check_vipr import verify  # noqa: E402

NAMES = ["A", "itemE", "x_33"]


def dot(c, x):
    return sum(a * v for a, v in zip(c, x))


def term(c, scientific):
    exponent = "e+00" if scientific else ""
    return " ".join(
        f"{'-' if v < 0 else '+'} {abs(v)}{exponent} {name}"
        for v, name in zip(c, NAMES)
    )


def run():
    if not __debug__:
        raise RuntimeError("Enable assertions")
    rng = Random(308)
    with TemporaryDirectory() as directory:
        for t in range(128):
            domain = [(-rng.randrange(1, 5), rng.randrange(1, 6)), (0, 1), (-1, 4)]
            c, a, b = [
                [rng.choice([-4, -3, -1, 1, 2, 3, 4]) for _ in NAMES] for _ in range(3)
            ]
            r, s = rng.randrange(6), -rng.randrange(6)
            points = product(*(range(lo, hi + 1) for lo, hi in domain))
            best = (min if t % 2 else max)(
                dot(c, x) for x in points if dot(a, x) <= r and dot(b, x) >= s
            )
            br = "\n" if t % 4 < 2 else " "
            exp = t % 3 == 0
            text = (
                f"{'Minimize' if t % 2 else 'Maximize'}\n obj: {term(c, exp)}\n"
                f"Subject To{br}r1: {term(a, exp)} <= {r}\n r2: {term(b, exp)} >= {s}\n"
                f"Bounds{br}- {-domain[0][0]} <= A <= {domain[0][1]}\n"
                f" -1 <= x_33 <= 4\nGeneral{br}A x_33\nBinary{br}itemE\nEnd\n"
            )
            source = Path(directory) / f"{t}.lp"
            source.write_text(text)
            cert = source.with_suffix(".vipr")
            report = source.with_suffix(".json")
            report.write_bytes(
                check_output(["target/release/edgesolver", source, "--proof", cert])
            )
            result = json.loads(report.read_text())
            assert (
                result["status"] == "Optimal" and abs(result["objective"] - best) < 1e-6
            ), (text, best, result)
            with redirect_stdout(StringIO()):
                verify(source, report, cert, "tmp/viprchk")
    print("128 optima matched enumeration and independently checked VIPR proofs")


if __name__ == "__main__":
    run()
