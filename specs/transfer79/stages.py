"""Hold work fixed while changing pressure grid, polishing and move count."""

from probe import probe, C


def water():
    m = (
        (C / "hydraulic.rs")
        .read_text()
        .replace(
            "mod energy;", "mod energy{" + (C / "hydraulic/energy.rs").read_text() + "}"
        )
    )
    m = m.replace(
        "end: Instant, step: f64)", "end: Instant, step: f64, polish: bool)"
    ).replace("tree(lp, end, step)", "tree(lp, end, step, true)")
    i = m.index("for i in 0..n {", m.index("// Spend the common")) + len(
        "for i in 0..n {"
    )
    m = m[:i] + "if !polish {break;}" + m[i:]
    return probe(
        "dws008-01",
        m,
        """
pub fn probe(lp:&LinearProgram){
    let model=Network::read(lp).unwrap();
    let end=Instant::now()+std::time::Duration::from_secs(30);
    for step in [1.,0.5,0.25,0.2] {
        for polish in [false,true] {
            let x=model.tree(lp,end,step,polish).unwrap();
            let (err,z)=super::eval_primal(lp,&x);
            assert!(err<=1e-7);
            println!("hydraulic,{step},{polish},{z},{err}");
        }
    }
    assert!(model.energy(lp).unwrap()>0.);
    let inlet=model.pipes[0][1].as_ref().unwrap();
    let mut bad=lp.clone();
    bad.uc[inlet.link]+=100.;
    assert!(Network::read(&bad).and_then(|net| net.energy(&bad)).is_none());
    let mut bad=lp.clone();
    bad.is_int[inlet.pumps[0].faces[0].flag]=false;
    assert!(Network::read(&bad).and_then(|net| net.energy(&bad)).is_none());
}
""",
    )


def schedule():
    m = (
        (C / "cumulative.rs")
        .read_text()
        .replace(
            "mod price;", "mod price{" + (C / "cumulative/price.rs").read_text() + "}"
        )
    )
    # Pass the cap through the search call, keeping all three seeds identical across budgets.
    m = (
        m.replace("0..20_000_000", "0..moves")
        .replace(
            "end: Instant) -> Option<Vec<usize>>",
            "end: Instant, moves:usize) -> Option<Vec<usize>>",
        )
        .replace("s.search(rng, end)?", "s.search(rng, end, 20_000_000)?")
    )
    return probe(
        "csched007",
        m,
        """
pub fn probe(lp:&LinearProgram){
    let model=Schedule::read(lp).unwrap();
    let end=Instant::now()+std::time::Duration::from_secs(60);
    for moves in [200_000,2_000_000,5_000_000,20_000_000] {
        for seed in 0..3 {
            let x=model.search(&mut Rng(seed^0xaffe),end,moves);
            assert!(Instant::now()<end);
            if let Some(p)=x {
                let mut load=vec![0;model.levels.len()];
                model.load(&p,&mut load);
                let cost:usize=model.jobs.iter().zip(p).map(|(j,t)|t-j.first).sum();
                let err=*load.iter().max().unwrap();
                assert!(err<=0);
                println!("schedule,{moves},{seed},{cost},0");
            } else {
                println!("schedule,{moves},{seed},,");
            }
        }
    }
}
""",
    )


if __name__ == "__main__":
    print("model,grid_or_moves,polish_or_seed,objective,residual")
    print(water().decode() + schedule().decode(), end="")
