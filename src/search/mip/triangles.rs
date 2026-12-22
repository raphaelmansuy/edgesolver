//! Integer pair packing. For three pairwise upper bounds, summing gives
//! 2(x+y+z) <= u_xy+u_yz+u_xz. Odd sums admit a strictly stronger row.
use super::{Instant, LinearProgram, LinearRow};

pub(super) fn cuts(lp: &LinearProgram, deadline: Option<Instant>) -> Vec<LinearRow> {
    let mut out = Vec::new();
    if lp.num_cons > 10000
        || lp.num_vars > 20000
        || lp.row_val.len() != 2 * lp.num_cons
        || !lp.is_int.iter().all(|&x| x)
    {
        return out;
    }
    let mut edges = vec![Vec::new(); lp.num_vars];
    for i in 0..lp.num_cons {
        let k = lp.row_ptr[i];
        if lp.row_ptr[i + 1] != k + 2
            || lp.row_val[k] != 1.
            || lp.row_val[k + 1] != 1.
            || !lp.uc[i].is_finite()
            || lp.uc[i].abs() > 1e14
        {
            return out;
        }
        let (a, b) = (lp.col_idx[k], lp.col_idx[k + 1]);
        if a != b {
            edges[a.min(b)].push((a.max(b), lp.uc[i].floor() as i64));
        }
    }
    for row in &mut edges {
        row.sort_unstable();
        row.dedup_by_key(|e| e.0);
    }
    let mut mark = vec![None; lp.num_vars];
    let mut remaining = 250_000;
    for (a, row) in edges.iter().enumerate() {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        for &(c, w) in row {
            mark[c] = Some(w);
        }
        for &(b, u) in row {
            for &(c, v) in &edges[b] {
                if remaining == 0 || out.len() + lp.num_cons >= 10000 {
                    return out;
                }
                remaining -= 1;
                if let Some(w) = mark[c]
                    && (u + v + w) % 2 != 0
                {
                    out.push((
                        vec![(a, 1.), (b, 1.), (c, 1.)],
                        f64::NEG_INFINITY,
                        (u + v + w).div_euclid(2) as f64,
                    ));
                }
            }
        }
        for &(c, _) in row {
            mark[c] = None;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn odd_pair_capacities_include_negative_and_fractional_sides() {
        let mut p = LinearProgram::from_triplets(
            3,
            3,
            0.,
            vec![0.; 3],
            vec![-5.; 3],
            vec![5.; 3],
            vec![f64::NEG_INFINITY; 3],
            vec![1.8, -1., -3.],
            vec![true; 3],
            vec![],
            vec![
                (0, 2, 1.),
                (0, 1, 1.),
                (1, 0, 1.),
                (1, 2, 1.),
                (2, 0, 1.),
                (2, 1, 1.),
            ],
        );
        assert_eq!(cuts(&p, None)[0].2, -2.);
        assert!(cuts(&p, Some(Instant::now())).is_empty());
        p.uc[1] = 0.;
        assert!(cuts(&p, None).is_empty());
        p.uc[1] = -1.;
        p.is_int[1] = false;
        assert!(cuts(&p, None).is_empty());
    }
}
