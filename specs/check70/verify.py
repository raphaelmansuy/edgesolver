"""Exercise source-to-proof equivalence on generated variants and negative controls."""

import itertools
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from contextlib import redirect_stdout
from io import StringIO
from time import perf_counter

sys.path.insert(0, str(Path("scripts").resolve()))
from check_vipr import verify  # noqa: E402


def run():
    if not __debug__:
        raise RuntimeError("Enable assertions")
    start = perf_counter()
    checked = 0
    with TemporaryDirectory() as d:
        source = Path(d) / "sample.lp"
        result = Path(d) / "sample.json"
        for sense, sep, coef, bound, decl in itertools.product(
            ["Maximize", "Minimize"],
            [" ", "\n"],
            ["1", "1.0e+0"],
            ["- 1 <= X <= 7", "0 <= X <= 7"],
            ["General", "Generals"],
        ):
            text = f"{sense}\n obj: {coef} X\nSubject To{sep}cap: X <= 2\n floor: X >= 1\nBounds{sep}{bound}\n{decl}{sep}X\nEnd\n"
            source.write_text(text)
            proof = Path(d) / f"{checked}.vipr"
            result.write_bytes(
                subprocess.check_output(
                    ["target/release/edgesolver", source, "--proof", proof]
                )
            )
            z = json.loads(result.read_text())["objective"]
            assert z == (2 if sense == "Maximize" else 1)
            with redirect_stdout(StringIO()):
                verify(source, result, proof, "tmp/viprchk")
            checked += 1
        for bad in [
            text.replace("X <= 2", "X <= 3"),
            text.replace("Minimize", "Maximize"),
            text.replace("floor: X >= 1", "floor: X >= 2"),
            text.replace("Generals X", "").replace("Generals\nX", ""),
        ]:
            source.write_text(bad)
            try:
                verify(source, result, proof, "tmp/viprchk")
            except ValueError:
                continue
            raise AssertionError("mutated model accepted")
    try:
        verify(
            Path("specs/review69/probes/integer.lp"),
            Path("specs/check70/integer.json"),
            Path("specs/review69/integer.vipr.txt"),
            "tmp/viprchk",
        )
    except ValueError as exc:
        assert "constraint count mismatch" in str(exc)
    else:
        raise AssertionError("old proof omitted a constraint")
    print(
        f"{checked} VIPR proofs checked, four source mutations rejected in {perf_counter() - start:.3f}s"
    )


if __name__ == "__main__":
    run()
