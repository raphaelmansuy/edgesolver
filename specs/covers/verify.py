"""Recheck all primal witnesses on their original decimal MPS files."""

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "joint"))
from check_points import verify  # noqa: E402

if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for name, point in json.loads((HERE / "points.json").read_text()).items():
        path = next(
            p
            for folder in sys.argv[1:]
            if (p := Path(folder) / (name + ".mps")).exists()
        )
        print(name, *verify(path, point))
