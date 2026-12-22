"""Fresh, deterministic circuits with independently enumerable dyadic optima."""

from fractions import Fraction
from itertools import product
from pathlib import Path
import csv
import random
import sys
from trials import solve

NAMES = [f"mix-{seed}" for seed in range(8)]


def path(name):
    return Path("tmp/74") / (name + ".lp")


def generate(name):
    seed = NAMES.index(name)
    rng = random.Random(74000 + seed)
    n = 7 + seed % 5
    fees = [rng.randrange(1, 13) for _ in range(n)]
    capacity = sum(fees) // 3
    rows = [
        "v0 = 0",
        "v1 = 1",
        " + ".join(f"{w} b{j}" for j, w in enumerate(fees)) + f" <= {capacity}",
    ]
    gates = []
    for i in range(2, 3 * n + 2):
        a, b = rng.sample(range(i), 2)
        c = rng.randrange(i)
        j = rng.randrange(n)
        q = rng.randrange(1, 4)
        gates.append((a, b, c, j, q))
        mix = f"v{i} - {q / 4} v{a} - {1 - q / 4} v{b}"
        rows.extend(
            [
                f"{mix} - b{j} <= 0",
                f"{mix} + b{j} >= 0",
                f"v{i} - v{c} + b{j} <= 1",
                f"v{i} - v{c} - b{j} >= -1",
            ]
        )
    obj = {j: rng.randrange(1, 12) for j in rng.sample(range(2, 3 * n + 2), n)}
    rng.shuffle(rows)
    body = "Minimize\n obj: " + " + ".join(f"{w} v{i}" for i, w in obj.items())
    body += "\nSubject To\n" + "".join(f" r{j}: {s}\n" for j, s in enumerate(rows))
    body += "Bounds\n" + "".join(f" 0 <= v{i} <= 1\n" for i in range(3 * n + 2))
    body += "Binary\n " + " ".join(f"b{i}" for i in range(n)) + "\nEnd\n"
    path(name).parent.mkdir(parents=True, exist_ok=True)
    path(name).write_text(body)

    def evaluate(bits):
        val = [Fraction(0), Fraction(1)]
        for a, b, c, j, q in gates:
            val.append(val[c] if bits[j] else (q * val[a] + (4 - q) * val[b]) / 4)
        return sum(w * val[i] for i, w in obj.items())

    return min(
        evaluate(bits)
        for bits in product([0, 1], repeat=n)
        if sum(b * w for b, w in zip(bits, fees)) <= capacity
    )


if __name__ == "__main__":
    for i, name in enumerate(NAMES):
        opt = generate(name)
        rec = solve(
            (name, 0, 1, "edge"),
            path(name),
            prefix="circuits74-new-",
            binary=sys.argv[1],
        )
        rec["exact"] = str(opt)
        if i == 0:
            writer = csv.DictWriter(sys.stdout, fieldnames=rec, lineterminator="\n")
            writer.writeheader()
        writer.writerow(rec)
