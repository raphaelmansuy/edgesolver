"""Run fixed-work variants and export a price witness from an isolated probe."""

from pathlib import Path
import json
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent


def program():
    parent = Path("src/search/mip/construction.rs").read_text()
    rng = Path("src/lib.rs").read_text()
    source = Path("src/search/mip/construction/patterns.rs").read_text()
    source = source.replace("super::super::eval_primal", "super::eval_primal")
    source = source.replace(
        "let fee = tables.entry(set)",
        'println!("map {:?} {:?}",lp.var_names[r.penalty],set);let fee = tables.entry(set)',
    )
    source = source.replace(
        "fn price(&mut self, m: &Model, end: Instant)",
        "fn price(&mut self, m: &Model, end: Instant, perturb:bool)",
    )
    source = source.replace("if sweep > 0", "if perturb && sweep > 0")
    source = source.replace(
        "'sweeps: for sweep", "let mut witness=None; 'sweeps: for sweep"
    )
    source = source.replace(
        "best = best.max(total);",
        """
            if total>best && perturb {witness=Some(self.messages.clone());}
            best=best.max(total);
            if [99,499,999,1999,3999].contains(&sweep) {
                println!("bound {} {} {}",perturb,sweep+1,best);
            }""",
    )
    source = source.replace(
        "-(-best).div_euclid(SCALE)",
        """if let Some(v)=witness {println!("prices {:?}",v);}
        -(-best).div_euclid(SCALE)""",
    )
    source = (
        source.replace("fn search(&self, rng:", "fn search(&self, soften:bool, rng:")
        .replace("40_000_000", "8_000_000")
        .replace("beta = 0.15", "if soften {beta = 0.15")
        .replace(
            "min(1.);\n                pressure", "min(1.);}\n                pressure"
        )
    )
    return (
        """
use edgesolver::{lp::LinearProgram,mip::eval_primal};
use std::time::Instant;
"""
        + rng[rng.index("struct Rng") :]
        + parent[parent.index("fn valid(") : parent.index("pub(super) struct Proposal")]
        + """
struct Proposal;
mod test {
"""
        + source[: source.index("pub(super) fn build")]
        + """
pub fn probe(lp:&LinearProgram){
    let m=Model::read(lp).unwrap();
    let end=Instant::now()+std::time::Duration::from_secs(120);
    for g in &m.groups{
        println!("group {:?} {:?}",lp.var_names[g.slack], g.slots.iter().map(|&(j,_)|&lp.var_names[j]).collect::<Vec<_>>());
        println!("bits {:?}",g.slots.iter().map(|&(_,b)|b).collect::<Vec<_>>());
    }
    for r in &m.factors{println!("factor {:?}",r.ids);}
    for enabled in [false,true] {
        Dual::new(&m).price(&m,end,enabled);
        for seed in 0..3 {
            let state=m.search(enabled,&mut Rng(seed^0xaffe),end);
            let x=m.lift(lp,&state).unwrap();
            let (e,z)=eval_primal(lp,&x);
            assert_eq!(e,0.);
            println!("search {} {} {}",enabled,seed,z);
            println!("point {:?}",lp.var_names.iter().zip(x).filter_map(|(n,v)|(v==1.).then_some(n)).collect::<Vec<_>>());
        }
    }
    assert!(Instant::now()<end);
}
}
fn main(){let lp=edgesolver::mps::parse(&std::fs::read_to_string("tmp/71/uct-subprob.mps").unwrap()).unwrap().lp;test::probe(&lp)}
"""
    )


def main():
    with TemporaryDirectory() as directory:
        path = Path(directory) / "probe.rs"
        path.write_text(program())
        binary = path.with_suffix("")
        subprocess.run(
            [
                "rustc",
                "--edition",
                "2024",
                "-Awarnings",
                "-O",
                "--extern",
                "edgesolver=target/release/libedgesolver.rlib",
                "-L",
                "dependency=target/release/deps",
                str(path),
                "-o",
                str(binary),
            ],
            check=True,
        )
        result = subprocess.check_output([str(binary)], text=True)
    archive = {
        k: [] for k in ("group", "bits", "factor", "map", "point", "search", "bound")
    }
    for line in result.splitlines():
        name, payload = line.split(" ", 1)
        if name in ("map", "group"):
            a, b = payload.split(" ", 1)
            archive[name].append([json.loads(a), json.loads(b)])
        elif name == "prices":
            archive[name] = json.loads(payload)
        elif name in ("search", "bound"):
            print(line)
            archive[name].append([json.loads(v) for v in payload.split()])
        else:
            archive[name].append(json.loads(payload))
    (HERE / "witness.json").write_text(
        json.dumps(archive, separators=(",", ":")) + "\n"
    )


if __name__ == "__main__":
    main()
