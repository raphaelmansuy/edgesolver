"""Export root price vectors from the first eight full pricing calls."""

from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess


def program():
    v = Path("src/search/vrp_cg.rs").read_text()
    s = Path("tests/phase25_first_principles_closures.rs").read_text()
    v = v[: v.index("/// Concurrent `HGS-SISR`")] + v[v.index("fn half_route_limit") :]
    k = v.index("pub fn cvrp_bpc_exact_bound")
    v = v[:k] + v[k:].replace(
        "if lb_cur > best_lb {",
        """if project {
        println!("{} {} {} {:?} {:?}",n,iter,lb_cur,pi_p,ng.nbrs);
        if iter==7 {break}
    }
    if lb_cur > best_lb {""",
    )
    return (
        """#![allow(dead_code,unused_variables)]
use edgesolver::{lp,mip,Status};
use std::time::Duration;
mod simplex{"""
        + Path("src/search/simplex.rs").read_text()
        + """ }
mod vrp{"""
        + v
        + """}
use vrp::cvrp_bpc_exact_bound;
fn main(){"""
        + s[
            s.index("    for (path, bks") : s.index("        assert!(lb <= bks")
        ].replace("Duration::from_secs(secs)", "Duration::from_secs(10)")
        + "}}"
    )


def main():
    with TemporaryDirectory() as temp:
        root = Path(temp)
        src = root / "routing.rs"
        src.write_text(program())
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
                root / "routing",
            ],
            check=True,
        )
        raw = subprocess.check_output([root / "routing"], text=True)
    result = {}
    for line in raw.splitlines():
        n, iteration, bound, vec = line.split(" ", 3)
        if n not in result:
            result[n] = []
        if int(iteration) == len(result[n]) and len(result[n]) < 8:
            vec, neighbors = vec.split("] [", 1)
            result[n].append(
                [float(bound), json.loads(vec + "]"), json.loads("[" + neighbors)]
            )
    assert set(result) == {"105", "114"} and all(len(x) == 8 for x in result.values())
    print(json.dumps(result, separators=(",", ":")))


if __name__ == "__main__":
    main()
