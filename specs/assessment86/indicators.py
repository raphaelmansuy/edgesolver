"""Check native indicator support. Keep the inputs unchanged."""

import csv
import subprocess
import highspy as hs
from pyscipopt import Model
from bench import INDICATORS, source, digest


def results():
    for n in sorted(INDICATORS):
        path = source(n)
        edge = subprocess.run(
            ["target/release/edgesolver", path, "hxTimeLimit=2"],
            capture_output=True,
            text=True,
        )
        h = hs.Highs()
        h.silent()
        high = h.readModel(str(path))
        s = Model()
        s.hideOutput()
        s.readProblem(str(path))
        assert edge.returncode and "unknown section INDICATORS" in edge.stderr
        assert high == hs.HighsStatus.kError
        count = sum(c.getConshdlrName() == "indicator" for c in s.getConss())
        assert count > 0
        yield [
            n,
            digest(path),
            edge.stderr.strip(),
            str(high),
            s.getNVars(),
            s.getNConss(),
            count,
        ]


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    import sys

    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow("instance sha256 edge highs scip_vars scip_rows scip_indicators".split())
    w.writerows(results())
