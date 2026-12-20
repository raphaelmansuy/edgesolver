"""Build a temporary, distance-only diagnostic copy. Never used by the main benchmark."""

import shutil
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as td:
    work = Path(td)
    for name in ("src", "examples"):
        shutil.copytree(root / name, work / name)
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copy2(root / name, work / name)
    file = work / "src/search/routing.rs"
    text = file.read_text()
    # Recreate the 0.2 split-only treatment if newer route search is available.
    text = text.replace("&& !run.opt.generic", "&& false")
    target = "(vehicles + 1, cost + path + self.depot[v])"
    assert text.count(target) == 1
    # A constant zero in the first label position compares distance alone.
    text = text.replace(target, "(0, cost + path + self.depot[v])")
    file.write_text(
        text.replace("let (vehicles, cost) = labels[i]", "let (_, cost) = labels[i]")
    )
    subprocess.run(
        [
            "cargo",
            "build",
            "--locked",
            "--offline",
            "--release",
            "--example",
            "market",
            "--target-dir",
            work / "target",
        ],
        cwd=work,
        check=True,
    )
    shutil.copy2(
        work / "target/release/examples/market", root / "tmp/zz-distance-probe"
    )
