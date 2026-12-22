use super::*;

fn model(
    cost: Vec<f64>,
    bits: usize,
    lo: Vec<f64>,
    hi: Vec<f64>,
    terms: Vec<(usize, usize, f64)>,
) -> LinearProgram {
    let n = cost.len();
    LinearProgram::from_triplets(
        n,
        lo.len(),
        0.,
        cost,
        vec![0.; n],
        (0..n)
            .map(|j| if j < bits { 1. } else { f64::INFINITY })
            .collect(),
        lo,
        hi,
        (0..n).map(|j| j < bits).collect(),
        vec![String::new(); n],
        terms,
    )
}

#[test]
fn never_double_spend_a_switch() {
    let opts = vec![vec![(0, 1)], vec![(0, 3)]];
    assert_eq!(certify(vec![8], &opts, &[6, 7]), None);
    assert_eq!(certify(vec![8], &opts, &[6, 6]), Some(12. / 4096.));
    assert_eq!(certify(vec![8], &opts, &[6]), None);
    assert_eq!(certify(vec![8], &[vec![]], &[1]), None);
    assert_eq!(certify(vec![i64::MAX], &opts, &[i64::MAX, 2]), None);
}

#[test]
fn through_intermediate_or_ungated_bypass() {
    // a+b>=4, a<=10z, z<=y, with cost 5y + a + 2b.
    let mut lp = model(
        vec![5., 1., 2., 0.],
        1,
        vec![4., f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![f64::INFINITY, 0., 0.],
        vec![
            (0, 1, 1.),
            (0, 2, 1.),
            (1, 1, 1.),
            (1, 3, -10.),
            (2, 3, 1.),
            (2, 0, -1.),
        ],
    );
    assert_eq!(bound(&lp, None), Some(8.));
    lp.c[2] = 3.;
    assert_eq!(bound(&lp, None), Some(9.));
    assert_eq!(bound(&lp, Some(Instant::now())), None);
    lp.uc[1] = 1e-12;
    assert_eq!(bound(&lp, None), Some(4.));
    lp.uc[1] = 0.;
    lp.lx[2] = -1e-12;
    assert_eq!(bound(&lp, None), None);
}

#[test]
fn signed_cover_against_all_subsets() {
    for seed in 0..128usize {
        let costs: Vec<_> = (0..7)
            .map(|j| 1. + ((j * 13 + seed) % 17) as f64 / 3.)
            .collect();
        let mut lo = vec![];
        let mut hi = vec![];
        let mut terms = vec![];
        for i in 0..6 {
            let s = if (seed + i).is_multiple_of(2) {
                1.
            } else {
                -1.
            };
            lo.push(if s > 0. { 1. } else { f64::NEG_INFINITY });
            hi.push(if s < 0. { -1. } else { f64::INFINITY });
            for j in 0..7 {
                let a = if j == i {
                    7.
                } else {
                    ((seed * (i + 1) + j * 7 + i * j) % 5) as f64 - 1.
                };
                terms.push((i, j, a * s));
            }
        }
        let lp = model(costs, 7, lo, hi, terms);
        let lb = bound(&lp, None).unwrap();
        let mut best = f64::INFINITY;
        for mask in 0..128 {
            let x: Vec<_> = (0..7).map(|j| ((mask >> j) & 1) as f64).collect();
            let mut activity = vec![0.; 6];
            lp.mul_a(&x, &mut activity);
            if (0..6).all(|i| activity[i] >= lp.lc[i] && activity[i] <= lp.uc[i]) {
                best = best.min(x.iter().zip(&lp.c).map(|(x, c)| x * c).sum());
            }
        }
        assert!(best.is_finite() && lb <= best + 1e-12);
    }
}

#[test]
fn cyclic_transport_against_enumerated_openings() {
    for seed in 0..128usize {
        // Three balance nodes on a directed ring. At node i supply
        // needs gate g[i], which may also activate other sources.
        let mut c = vec![];
        for j in 0..9 {
            c.push(((seed * 37 + j * 13 + seed * j) % 19 + 1) as f64)
        }
        let mut terms = vec![];
        let mut demand = vec![];
        let mut g = vec![];
        for i in 0..3 {
            demand.push(((seed + i * 3) % 5 + 1) as f64);
            g.push((seed >> (2 * i)) % 3);
            terms.extend([
                (i, 3 + i, 1.),
                (i, 6 + i, -1.),
                ((i + 1) % 3, 6 + i, 1.),
                (3 + i, 3 + i, 1.),
                (3 + i, g[i], -20.),
            ]);
        }
        let mut lo = demand.clone();
        lo.extend([f64::NEG_INFINITY; 3]);
        let mut hi = demand.clone();
        hi.extend([0.; 3]);
        let lp = model(c.clone(), 3, lo, hi, terms);
        let mut best = f64::INFINITY;
        for mask in 1..8 {
            let mut cost: f64 = (0..3).filter(|j| mask & (1 << j) != 0).map(|j| c[j]).sum();
            for (i, d) in demand.iter().enumerate() {
                let mut unit = f64::INFINITY;
                for j in 0..3 {
                    if mask & (1 << g[j]) != 0 {
                        let path: f64 = (0..(i + 3 - j) % 3).map(|k| c[6 + (j + k) % 3]).sum();
                        unit = unit.min(c[3 + j] + path);
                    }
                }
                cost += unit * d;
            }
            best = best.min(cost);
        }
        assert!(bound(&lp, None).unwrap() <= best);
    }
}

#[test]
fn demand_obeys_original_row_after_division_rounding() {
    assert_eq!(0.5f64 / 0.1, 5.);
    assert_eq!(demand(0.5, 0.1), Some(4));
    assert_eq!(demand(0.5, 0.125), Some(4));
    assert_eq!(demand(3. * f64::from_bits(1), f64::from_bits(1)), Some(3));
    assert_eq!(demand(f64::INFINITY, 1.), None);
}
