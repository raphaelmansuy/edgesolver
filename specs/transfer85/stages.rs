// Benchmark parsing independently. The fingerprint covers both sparse
// layouts, including order, signed zeros, variable names and domains.
use edgesolver::{Status, mip::MipResult, mps};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::Instant,
};
fn main() {
    for path in std::env::args().skip(1) {
        let src = std::fs::read_to_string(&path).unwrap();
        let t = Instant::now();
        let parsed = mps::parse(&src).unwrap();
        let parse = t.elapsed().as_micros();
        let a = &parsed.lp;
        let mut h = DefaultHasher::new();
        (
            &parsed.name,
            parsed.maximize,
            parsed.integer_obj,
            a.num_vars,
            a.num_cons,
            a.c0.to_bits(),
            &a.var_names,
            &a.is_int,
        )
            .hash(&mut h);
        (&a.row_ptr, &a.col_ptr, &a.row_idx, &a.col_idx).hash(&mut h);
        for vec in [&a.c, &a.lc, &a.uc, &a.lx, &a.ux, &a.row_val, &a.col_val] {
            vec.len().hash(&mut h);
            for x in vec {
                x.to_bits().hash(&mut h)
            }
        }
        let r = MipResult {
            status: Status::Unknown,
            x: vec![0.; a.num_vars],
            primal_obj: f64::INFINITY,
            dual_bound: f64::NEG_INFINITY,
            violation: 0.,
            nodes: 0,
            lp_iters: 0,
            fj_moves: 0,
        };
        let t = Instant::now();
        let sol = mps::format_result(&parsed, r);
        let format = t.elapsed().as_micros();
        assert_eq!(sol.decisions.len(), a.num_vars);
        println!(
            "{},{},{},{},{},{:016x},{},{}",
            std::path::Path::new(&path)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap(),
            src.len(),
            a.num_vars,
            a.num_cons,
            a.row_val.len(),
            h.finish(),
            parse,
            format
        );
    }
}
