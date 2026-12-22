#![allow(dead_code, unused_imports)]
mod lp;
mod presolve;
mod simplex;
mod sparse_simplex;

use edgesolver::{
    mps,
    presolve::{PresolveOutcome, presolve},
};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let model = mps::parse(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .lp;
    let PresolveOutcome::Reduced(pre) = presolve(&model) else {
        panic!()
    };
    let p = pre.lp;
    let lp = lp::LinearProgram {
        num_vars: p.num_vars,
        num_cons: p.num_cons,
        c0: p.c0,
        c: p.c,
        lx: p.lx,
        ux: p.ux,
        lc: p.lc,
        uc: p.uc,
        is_int: p.is_int,
        var_names: p.var_names,
        row_ptr: p.row_ptr,
        col_idx: p.col_idx,
        row_val: p.row_val,
        col_ptr: p.col_ptr,
        row_idx: p.row_idx,
        col_val: p.col_val,
    };
    for limit in [1792, 2048, 4096] {
        let r =
            sparse_simplex::solve_sparse_dual_simplex(&lp, None, None, None, limit, false, None);
        if let Some(r) = r {
            let s = r.sol;
            println!(
                "limit {limit} {:?} pivots {} lower {} basis {}",
                s.status,
                s.iterations,
                s.safe_dual_bound,
                r.basis.is_some()
            );
            assert!(s.safe_dual_bound <= 28928379.621);
        } else {
            println!("limit {limit} no result");
        }
    }
}
