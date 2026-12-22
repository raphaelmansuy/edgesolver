#![allow(dead_code)]
// Same original operator, same iteration budget, alternate AB/BA.
use edgesolver::mps;
use std::time::Instant;
#[path = "../../src/search/lp.rs"]
mod candidate;
#[path = "../../tmp/85/parent_lp.rs"]
mod parent;
fn consistent(p: &[usize], v: &[f64]) -> bool {
    p.windows(2).all(|w| {
        v[w[0]..w[1]]
            .windows(2)
            .all(|a| a[0].is_sign_negative() == a[1].is_sign_negative())
    })
}
fn main() {
    println!("instance,nnz,shortcut,trial,build,time_us,iters,primal_res,dual_res,safe_bound");
    for file in std::env::args().skip(1) {
        let name = std::path::Path::new(&file)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let a = mps::parse(&std::fs::read_to_string(&file).unwrap())
            .unwrap()
            .lp;
        let shortcut = a.row_val.len() >= 80000
            && (consistent(&a.row_ptr, &a.row_val) || consistent(&a.col_ptr, &a.col_val));
        macro_rules! make {
            ($b:ident) => {
                $b::LinearProgram {
                    num_vars: a.num_vars,
                    num_cons: a.num_cons,
                    c0: a.c0,
                    c: a.c.clone(),
                    lc: a.lc.clone(),
                    uc: a.uc.clone(),
                    lx: a.lx.clone(),
                    ux: a.ux.clone(),
                    is_int: a.is_int.clone(),
                    var_names: vec![],
                    row_ptr: a.row_ptr.clone(),
                    col_ptr: a.col_ptr.clone(),
                    row_idx: a.row_idx.clone(),
                    col_idx: a.col_idx.clone(),
                    row_val: a.row_val.clone(),
                    col_val: a.col_val.clone(),
                }
            };
        }
        let old = make!(parent);
        let new = make!(candidate);
        for t in 0..2 {
            macro_rules! run {
                ($op:ident) => {{
                    let start = Instant::now();
                    let r = $op.solve_rpdhg(None, None, None, 1e-6, 40, None);
                    println!(
                        "{name},{},{shortcut},{t},{},{},{},{},{},{}",
                        a.row_val.len(),
                        stringify!($op),
                        start.elapsed().as_micros(),
                        r.iterations,
                        r.primal_res,
                        r.dual_res,
                        r.safe_dual_bound
                    );
                }};
            }
            if t == 0 {
                run!(old);
                run!(new);
            } else {
                run!(new);
                run!(old);
            }
        }
    }
}
