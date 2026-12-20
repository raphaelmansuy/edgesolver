"""Exercise real Metal dispatches. Each column and row sums to four.
Summing all inequalities proves sum(x)<=n, attained at x=1.
"""

import csv
import struct
import subprocess
import sys
import time

import highspy
import numpy as np

if not __debug__:
    raise RuntimeError("Replay needs assertions")


def run(n):
    idx = np.arange(n, dtype="<u4")
    cols = np.column_stack([idx, (idx + 1) % n, (idx + 11) % n]).astype("<u4").ravel()
    ptr = np.arange(n + 1, dtype="<u4") * 3
    values = np.tile([2.0, 1.0, 1.0], n)
    ones = np.ones(n, dtype="<f8")
    c, lo, hi, lc, uc = -ones, ones * 0, ones * 2, ones * 0, ones * 4
    data = struct.pack("<QQQd", n, n, 3 * n, 0.0) + b"".join(
        v.tobytes() for v in (c, lo, hi, lc, uc, ptr, cols, values)
    )
    h = highspy.Highs()
    h.silent()
    h.setOptionValue("threads", 4)
    h.addVars(n, lo, hi)
    h.changeColsCost(n, idx, c)
    h.addRows(n, lc, uc, len(values), ptr, cols, values)
    t = time.perf_counter()
    h.run()
    elapsed = time.perf_counter() - t
    assert h.getModelStatus() == highspy.HighsModelStatus.kOptimal

    def replay(label, rep, elapsed, iterations, x, y):
        assert np.isfinite(x).all() and np.isfinite(y).all()
        ax = 2 * x + np.roll(x, -1) + np.roll(x, -11)
        err = max(0.0, -x.min(), x.max() - 2, ax.max() - 4, -ax.min())
        reduced_cost = c - 2 * y - np.roll(y, 1) - np.roll(y, 11)
        lower = 4 * np.minimum(y, 0).sum() + 2 * np.minimum(reduced_cost, 0).sum()
        obj = -x.sum()
        assert lower <= -n + 1e-7 and obj >= -n - err * n
        return [
            n,
            label,
            rep,
            elapsed,
            iterations,
            obj,
            lower,
            err,
            err <= 1e-6 and max(abs(obj + n), abs(lower + n)) <= n * 1e-6,
        ]

    sol = h.getSolution()
    yield replay(
        "highs",
        0,
        elapsed,
        h.getInfo().simplex_iteration_count,
        np.array(sol.col_value),
        np.array(sol.row_dual),
    )
    for rep in range(6):
        bins = [
            ("before", "tmp/roadmap/metal-before"),
            ("after", "target/release/edgesolver-metal"),
        ]
        for label, binary in bins[:: (-1) ** rep]:
            t = time.perf_counter()
            out = subprocess.run(
                [binary, "lp-bin", "1e-6", "3"],
                input=data,
                stdout=subprocess.PIPE,
                timeout=10,
                check=True,
            ).stdout
            elapsed = time.perf_counter() - t
            status, iters = struct.unpack("<QQ", out[:16])
            assert status == 1 and len(out) == 16 + 16 * n, (status, iters)
            x, y = np.frombuffer(out[16:], "<f8").reshape(2, n)
            yield replay(label, rep, elapsed, iters, x, y)


if __name__ == "__main__":
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "n solver repeat seconds iterations objective lower_bound violation accepted".split()
    )
    for size in (512, 4096):
        w.writerows(run(size))
