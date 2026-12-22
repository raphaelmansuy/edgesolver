"""Run isolated source probes. No diagnostic code is linked into the CLI."""

from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess
from run79 import source

C = Path("src/search/mip/construction")


def probe(name, module, body):
    parent = C.with_suffix(".rs").read_text()
    rng = Path("src/lib.rs").read_text()
    module = module.replace("super::super::eval_primal", "super::eval_primal")
    program = (
        """#![allow(dead_code)]
use edgesolver::{lp::LinearProgram,mip::eval_primal};
use std::time::Instant;
"""
        + rng[rng.index("struct Rng") :]
        + parent[
            parent.index("fn valid(") : parent.index("pub(super) fn propose")
        ].replace("pub(super) struct", "struct")
        + "mod test{"
        + module
        + "\n"
        + body
        + """}
fn main(){let p=edgesolver::mps::parse(&std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap()).unwrap();test::probe(&p.lp)}"""
    )
    with TemporaryDirectory() as temp:
        src = Path(temp) / "probe.rs"
        src.write_text(program)
        subprocess.run(
            [
                "rustc",
                "--edition",
                "2024",
                "-O",
                src,
                "--extern",
                "edgesolver=target/release/libedgesolver.rlib",
                "-L",
                "dependency=target/release/deps",
                "-o",
                src.with_suffix(""),
            ],
            check=True,
        )
        data = subprocess.check_output([src.with_suffix(""), source(name)])
    return data
