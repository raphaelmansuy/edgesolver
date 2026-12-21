"""Fresh independent solves on unmodified MPS files, separate from timed races."""

import json
import sys
from pathlib import Path

import highspy as hs

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "closure"))
from bounds import digest, linear_models, longer, scip_bound  # noqa: E402


if __name__ == "__main__":
    results = {}
    for name, threshold in (("tr12-30", 130430), ("binkar10_1", 6742.2)):
        path = linear_models()[name]
        h = hs.Highs()
        h.silent()
        h.setOptionValue("threads", 1)
        assert h.readModel(str(path)) == hs.HighsStatus.kOk
        result = longer(h, threshold)
        result.update(incumbent=h.getObjectiveValue(), seconds=h.getRunTime())
        results[name] = dict(sha256=digest(path), highs=result)
        if name == "tr12-30":
            results[name]["scip"] = scip_bound(path)
        print(results[name], file=sys.stderr)
    print(json.dumps(results, indent=2))
