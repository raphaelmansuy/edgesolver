use edgesolver::{
    mps::parse,
    presolve::{PresolveOutcome, presolve},
};
use std::time::Instant;
#[path = "../../src/search/lp.rs"]
mod lp;
use lp::LinearProgram;
mod candidate;
mod parent;

fn main() {
    println!("instance,n,m,nnz,iterations,initial,sort,select,sort_us,select_us");
    for f in std::env::args().skip(1) {
        let orig = parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
        let PresolveOutcome::Reduced(p) = presolve(&orig.lp) else {
            continue;
        };
        let a = p.lp;
        let b = LinearProgram {
            num_vars: a.num_vars,
            num_cons: a.num_cons,
            c0: a.c0,
            c: a.c,
            lx: a.lx,
            ux: a.ux,
            lc: a.lc,
            uc: a.uc,
            is_int: a.is_int,
            var_names: a.var_names,
            row_ptr: a.row_ptr,
            col_idx: a.col_idx,
            row_val: a.row_val,
            col_ptr: a.col_ptr,
            row_idx: a.row_idx,
            col_val: a.col_val,
        };
        let sol = b.solve_rpdhg(None, None, None, 1e-5, 160, None);
        let mut elapsed = [[0u128; 7]; 2];
        let mut values = [0.; 2];
        for i in 0..7 {
            for k in 0..2 {
                let j = (i + k) % 2;
                let start = Instant::now();
                let fun = if j == 0 {
                    parent::bound
                } else {
                    candidate::bound
                };
                values[j] = fun(&b, &b.lx, &b.ux, &sol.y, None);
                elapsed[j][i] = start.elapsed().as_micros();
            }
        }
        for t in &mut elapsed {
            t.sort_unstable();
        }
        println!(
            "{},{},{},{},{},{},{},{},{},{}",
            orig.name,
            b.num_vars,
            b.num_cons,
            b.row_val.len(),
            sol.iterations,
            sol.safe_dual_bound,
            values[0],
            values[1],
            elapsed[0][3],
            elapsed[1][3]
        );
    }
}
