// Compiled with the production propagation routine and clique generator by proof81.py.
use edgesolver::{
    crossover::ipm_crossover_to_basis,
    ipm::solve_ipm,
    lp::LinearProgram,
    mps::parse,
    presolve::{PresolveOutcome, presolve},
};
use std::time::Instant;
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let p = parse(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let raw = &p.lp;
    if args[2] == "groups" {
        let groups = conflict::cover(raw, &raw.lx, &raw.ux, &raw.c, None);
        for g in groups {
            println!(
                "{}",
                g.iter()
                    .map(|&j| raw.var_names[j].clone())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        return;
    }
    let PresolveOutcome::Reduced(p) = presolve(raw) else {
        panic!()
    };
    let lp = p.lp.with_extra_rows(&p.sym_cuts);
    let (mut l, mut u) = (lp.lx.clone(), lp.ux.clone());
    assert!(fbbt(&lp, &mut l, &mut u));
    let iters = args[2].parse().unwrap();
    let s = solve_ipm(&lp, Some(&l), Some(&u), 1e-6, iters, None).unwrap();
    println!("{:?}", lp.c0);
    for data in [&lp.c, &l, &u, &lp.lc, &lp.uc, &lp.row_val, &s.y] {
        println!("{data:?}");
    }
    println!("{:?}\n{:?}", lp.row_ptr, lp.col_idx);
    println!("{} {} {:?}", s.iterations, s.safe_dual_bound, s.status);
    if args.len() > 3 {
        let v = ipm_crossover_to_basis(&lp, Some(&l), Some(&u), &s, true, None)
            .unwrap()
            .sol;
        println!(
            "{} {} {:?} {}",
            v.iterations, v.safe_dual_bound, v.status, v.primal_obj
        );
    }
}
