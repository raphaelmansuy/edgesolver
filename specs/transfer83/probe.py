"""Build a temporary, instrumented copy of the release kernel. No solver edits."""

from pathlib import Path
import subprocess as sp
from run83 import PANEL, source, HERE

work = Path("tmp/83")
kernel = Path("src/search/mip/service.rs").read_text()


def insert(s, needle, line):
    assert s.count(needle) == 1
    return s.replace(needle, line + "\n" + needle)


s = insert(kernel, "for (i, sign) in rows {", 'println!("rows {:?}", rows);')
s = insert(
    s,
    "// Reverse shortest paths.",
    'println!("tail {:?}", tail);println!("gate {:?}",gate);',
)
s = insert(s, "certify(cost, &clients, &prices)", 'println!("prices {:?}",prices);')
s = s.replace(
    'println!("rows {:?}", rows);',
    'println!("rows {:?}", rows.iter().map(|&(i,s)|[i as i64,s as i64]).collect::<Vec<_>>());',
)
(work / "expose.rs").write_text(
    s.replace("println!", "eprintln!").replace("from_millis(80)", "from_secs(10)")
)
assert kernel.count("let scale = lp.row_val[first].abs();") == 1
(work / "unit.rs").write_text(
    kernel.replace("let scale = lp.row_val[first].abs();", "let scale:f64=1.;").replace(
        "Some(first)", "Some(_first)"
    )
)
(work / "bench.rs").write_text((HERE / "layout.rs").read_text())
sp.run(
    [
        "rustc",
        "--edition",
        "2024",
        "-O",
        str(work / "bench.rs"),
        "--extern",
        "edgesolver=target/release/libedgesolver.rlib",
        "-L",
        "dependency=target/release/deps",
        "-o",
        str(work / "bench"),
    ],
    check=True,
)
with (work / "proof").open("w") as out:
    sp.run(
        [str(work / "bench"), *(str(source(n)) for n in PANEL)], stderr=out, check=True
    )
