// Compiled by probe.py alongside temporary instrumented copies of the solver.
use edgesolver::{lp::LinearProgram, mps::parse};
use std::time::Instant;
mod expose;
#[path = "../../src/search/mip/service.rs"]
mod service;
mod unit;

fn transform(lp: &LinearProgram, reverse_rows: bool, reverse_cols: bool) -> LinearProgram {
    let n = lp.num_vars;
    let m = lp.num_cons;
    let col = |j| if reverse_cols { n - 1 - j } else { j };
    let row = |i| if reverse_rows { m - 1 - i } else { i };
    let factor = |i: usize| [0.25, 4., 8., 0.125][i % 4];
    let mut matrix = Vec::new();
    for i in 0..m {
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            matrix.push((row(i), col(lp.col_idx[k]), factor(i) * lp.row_val[k]));
        }
    }
    let values = |v: &[f64]| (0..n).map(|j| v[col(j)]).collect();
    let sides = |v: &[f64]| (0..m).map(|i| v[row(i)] * factor(row(i))).collect();
    LinearProgram::from_triplets(
        n,
        m,
        lp.c0,
        values(&lp.c),
        values(&lp.lx),
        values(&lp.ux),
        sides(&lp.lc),
        sides(&lp.uc),
        (0..n).map(|j| lp.is_int[col(j)]).collect(),
        (0..n).map(|j| format!("v{j}")).collect(),
        matrix,
    )
}

fn main() {
    println!(
        "instance,unit,normalized,rescaled_unit,rescaled_normalized,reverse_rows,reverse_columns"
    );
    for path in std::env::args().skip(1) {
        let lp = parse(&std::fs::read_to_string(&path).unwrap()).unwrap().lp;
        eprintln!("file {path}");
        let start = Instant::now();
        let b = service::bound(&lp, None);
        eprintln!("micros {}", start.elapsed().as_micros());
        let before = unit::bound(&lp, None);
        assert_eq!(before, b);
        if let Some(v) = b {
            eprintln!("bound {v}");
            assert_eq!(expose::bound(&lp, None), b);
            let scaled = transform(&lp, false, false);
            let after = service::bound(&scaled, None);
            assert_eq!(after, b);
            let name = std::path::Path::new(&path)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap();
            let number = |x: Option<f64>| x.map(|a| a.to_string()).unwrap_or_default();
            println!(
                "{name},{v},{v},{},{v},{},{}",
                number(unit::bound(&scaled, None)),
                number(service::bound(&transform(&lp, true, false), None)),
                number(service::bound(&transform(&lp, false, true), None))
            );
        }
    }
}
