"""Instrument an isolated copy of both kernels and export the site proof."""

import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from run78 import TARGETS, source

MIP = Path("src/search/mip")
C = MIP / "construction"


def program():
    parent = (MIP / "construction.rs").read_text()
    rng = Path("src/lib.rs").read_text()
    ipm = Path("src/search/ipm.rs").read_text()
    output = """#![allow(dead_code)]
use edgesolver::{lp::LinearProgram,mip::eval_primal};
use std::time::Instant;
"""
    output += rng[rng.index("struct Rng") :]
    output += parent[
        parent.index("fn valid(") : parent.index("pub(super) fn propose")
    ].replace("pub(super) struct", "struct")
    price = (
        (C / "chains/median.rs")
        .read_text()
        .replace(
            "work += 1;",
            """
        work+=1;
        println!("[{:?},{},{:?}]",node.fixed,branch.unwrap_or(999),node.lambda);
        if work==1{eprintln!("root price {}",price as f64/S as f64);}
    """,
        )
    )
    chains = (
        (C / "chains.rs")
        .read_text()
        .replace("mod median;", "mod median{" + price + "}")
        .replace(
            "let mut costs = vec![];",
            """
        println!("{:?}",vars.iter().map(|&j|&lp.var_names[j]).collect::<Vec<_>>());
        println!("{:?}",chains.iter().map(|c|&lp.var_names[c[1].1.unwrap()]).collect::<Vec<_>>());
        let mut costs = vec![];
    """,
        )
    )
    output += "mod chains{" + chains + "}"
    elastic = (
        (C / "elastic.rs")
        .read_text()
        .replace("super::super::eval_primal", "super::eval_primal")
    )
    elastic = elastic.replace(
        "use crate::search::ipm::{cholesky_factor, cholesky_solve};",
        ipm[
            ipm.index("pub(super) fn cholesky_factor") : ipm.index("fn infeasible_sol")
        ],
    )
    elastic = elastic.replace(
        "mod interval;", "mod interval{" + (C / "elastic/interval.rs").read_text() + "}"
    )
    chain = (
        (C / "elastic/chain.rs")
        .read_text()
        .replace(
            "    let sections = verify",
            """    let start=Instant::now();
    eprintln!("heuristic {}",cutoff);
    let sections = verify""",
        )
        .replace(
            "    suffix(&mut cells",
            """
    let local=cells.iter().map(|c|c.choices[0].price+c.right.map_or(0.,|v|sections[v.j][0].price)).sum::<f64>();
    eprintln!("local {} {:?}",local,start.elapsed());
    suffix(&mut cells""",
        )
        .replace(
            "    let chain = Chain",
            """    eprintln!("suffix {} {:?}",bound,start.elapsed());
    let chain = Chain""",
        )
        .replace(
            "    for scale in [6000.",
            """    eprintln!("beam {} {:?}",target,start.elapsed());
    for scale in [6000.""",
        )
        .replace(
            "        bound = bound.max(value);",
            """        bound=bound.max(value);
        eprintln!("enclosure {} {} {:?}",scale,bound,start.elapsed());""",
        )
    )
    output += (
        "mod elastic{" + elastic.replace("mod chain;", "mod chain{" + chain + "}") + "}"
    )
    return (
        output
        + """
fn main(){
    for (i,name) in std::env::args().skip(1).enumerate(){
        let model=edgesolver::mps::parse(&std::fs::read_to_string(name).unwrap()).unwrap();
        let s=Instant::now();
        let end=s+std::time::Duration::from_secs(20);
        let build=if i==0 {elastic::build}else{chains::build};
        let result=build(&model.lp,&mut Rng(0xaffe),end,end).unwrap();
        eprintln!("bound {} reconstructed {:?} {:?}",result.bound,eval_primal(&model.lp,&result.point.unwrap()),s.elapsed());
    }
}
"""
    )


def main():
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        src = root / "probe.rs"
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
                root / "probe",
            ],
            check=True,
        )
        raw = subprocess.check_output([root / "probe", *map(source, TARGETS)])
    sites, roots, *records = map(json.loads, raw.splitlines())
    tree = {tuple(f): (j if j != 999 else lam) for f, j, lam in records}

    def build(f):
        v = tree.pop(tuple(f))
        if isinstance(v, list):
            return v
        assert f[v] == 0
        return [v, *(build(f[:v] + [w] + f[v + 1 :]) for w in [-1, 1])]

    obj = [sites, roots, build([0] * len(sites))]
    assert not tree
    print(json.dumps(obj, separators=(",", ":")))


if __name__ == "__main__":
    main()
