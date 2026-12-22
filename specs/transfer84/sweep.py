"""Isolate the weighted selection change at exactly the same incoming prices."""

from pathlib import Path
import subprocess
from run84 import HERE, source
from contextlib import ExitStack

work = Path("tmp/84")
module = "src/search/mip/dual_sweep.rs"
for name, code in [
    (
        "parent",
        subprocess.check_output(["git", "show", "6b9f534:" + module], text=True),
    ),
    ("candidate", Path(module).read_text()),
]:
    # Both implementations receive identical interval arithmetic. Include
    # the LP module directly to access its internal raw pricing routine.
    (work / f"{name}.rs").write_text(code)

(work / "fixed.rs").write_text((HERE / "fixed.rs").read_text())
subprocess.run(
    [
        "rustc",
        "--edition",
        "2024",
        "-O",
        "-A",
        "dead_code",
        str(work / "fixed.rs"),
        "--extern",
        "edgesolver=target/release/libedgesolver.rlib",
        "-L",
        "dependency=target/release/deps",
        "-o",
        str(work / "fixed"),
    ],
    check=True,
)
with ExitStack() as stack:
    targets = ["fast0507", "nw04", "rail507", "proteindesign121hz512p9", "eilA101-2"]
    subprocess.run(
        [str(work / "fixed"), *(str(stack.enter_context(source(n))) for n in targets)],
        check=True,
    )
