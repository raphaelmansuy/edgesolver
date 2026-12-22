"""Emit the Rust source for a single ablation. Run at the repo root."""

from pathlib import Path
import subprocess
import sys

root = Path("src/search/mip/construction")


def direct():
    # Only exact supports qualify. No fees are transferred between sets.
    source = (root / "calendar.rs").read_text()
    start = source.index("let subsets:")
    end = source.index("let slots = ||", start)
    return (
        source[:start]
        + "let subsets = vec![days.clone()];\n            "
        + source[end:]
    )


def cache():
    # Keep the checked cache implementation. Use the previous repair loop
    # and input ordering instead of annealing over activation penalties.
    path = root / "bundles.rs"
    old = subprocess.check_output(["git", "show", f"2e8a5d9:{path}"], text=True)
    source = path.read_text()
    tail = old[old.index("pub(super) fn build") :]
    tail = tail.replace(
        "let mut calendars = vec![];",
        "let mut resources = Resources::new(lp, &model);\n    let mut calendars = vec![];",
    )
    tail = tail.replace(
        "model.schedule(lp, &lo, &hi)", "resources.schedule(&model, &lo, &hi)"
    )
    assert "resources.schedule" in tail and "let mut resources" in tail
    start = "impl Layer {"
    return (
        old[: old.index(start)]
        + source[source.index(start) : source.index("// A fee can depend")]
        + tail
    )


if __name__ == "__main__":
    print({"direct": direct, "cache": cache}[sys.argv[1]](), end="")
