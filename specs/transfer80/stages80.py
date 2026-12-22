"""Rebuild the price vector and isolate primal passes and dual updates."""

import gzip
import json
from bounds80 import PRODUCTION, price
from run80 import HERE
from probe import C, probe


def export():
    module = (C / "intervals.rs").read_text()
    module = module.replace(
        "for epoch in 0..5000 {",
        """for epoch in 0..5000 {
            if [100,500,1000,2500,4999].contains(&epoch) {
                println!("primal,{epoch},{best}");
            }""",
    )
    module = module.replace(
        "for (p, &g) in price.iter_mut()",
        """if [0,10,100,500,1000,2500,5999].contains(&step) {
                println!("dual,{},{}",step+1,lp.safe_dual_bound(&cert,&lp.lx,&lp.ux));
            }
            for (p, &g) in price.iter_mut()""",
    )
    result = (
        probe(
            PRODUCTION,
            module,
            """
pub fn probe(lp:&LinearProgram){
    let end=Instant::now()+std::time::Duration::from_secs(60);
    let r=build(lp,&mut Rng(0xaffe),end).unwrap();
    let (err,z)=super::eval_primal(lp,&r.point.unwrap());
    assert!(err<1e-7);
    println!("primal,5000,{z}");
    let m=Model::read(lp).unwrap();
    let y=m.prices(lp,end);
    assert_eq!(lp.safe_dual_bound(&y,&lp.lx,&lp.ux),r.bound);
    println!("{y:?}");
}
""",
        )
        .decode()
        .splitlines()
    )
    y = json.loads(result.pop())
    assert len(result) == 20 and result[5:12] == result[13:]
    assert price(y) >= float(result[11].split(",")[2])
    (HERE / "prices.json.gz").write_bytes(
        gzip.compress(json.dumps(y, separators=(",", ":")).encode(), mtime=0)
    )
    print("side,iterations,best")
    print(*result[:5], result[12], *result[5:12], sep="\n")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    export()
