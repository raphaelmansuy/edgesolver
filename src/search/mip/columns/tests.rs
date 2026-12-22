use super::*;

fn partition(seed: u64) -> LinearProgram {
    let (n, m) = (10, 5);
    let mut state = seed;
    let mut draw = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state >> 32
    };
    let cost = (0..n).map(|_| (draw() % 41) as f64).collect();
    let mut terms = vec![];
    let mut upper = vec![];
    let mut lower = vec![];
    for i in 0..m {
        let scale = 2f64.powi((draw() % 16) as i32 - 8);
        upper.push(scale);
        lower.push(if i == m - 1 { f64::NEG_INFINITY } else { scale });
        terms.push((i, i, scale));
        for j in m..n {
            if draw() % 3 == 0 {
                terms.push((i, j, scale))
            }
        }
    }
    LinearProgram::from_triplets(
        n,
        m,
        0.,
        cost,
        vec![0.; n],
        vec![1.; n],
        lower,
        upper,
        vec![true; n],
        vec![String::new(); n],
        terms,
    )
}

fn prices(lp: &LinearProgram) -> Prices {
    Prices {
        bound: f64::NEG_INFINITY,
        iters: 0,
        y: (0..lp.num_cons)
            .map(|i| [17., -31., 120., 2., 41.][i] / lp.uc[i])
            .collect(),
    }
}

#[test]
fn proof_matches_enumeration_even_for_adverse_prices() {
    for seed in 1..=128 {
        let lp = partition(seed);
        let true_min = (0..1 << lp.num_vars)
            .filter_map(|bits: usize| {
                let x: Vec<_> = (0..lp.num_vars).map(|j| ((bits >> j) & 1) as f64).collect();
                let (viol, z) = super::super::eval_primal(&lp, &x);
                (viol == 0.).then_some(z)
            })
            .fold(f64::INFINITY, f64::min);
        let mut remaining = 100_000;
        let (x, proof) = recover(
            &lp,
            &prices(&lp),
            Instant::now() + Duration::from_secs(1),
            &mut remaining,
        )
        .unwrap();
        assert_eq!(proof, Some(true_min));
        assert_eq!(super::super::eval_primal(&lp, &x), (0., true_min));
        assert!(remaining < 100_000);
    }
}

#[test]
fn time_node_and_formulation_guards() {
    let mut lp = partition(47);
    let p = prices(&lp);
    let end = Instant::now() + Duration::from_secs(1);
    let mut remaining = 100_000;
    assert!(recover(&lp, &p, Instant::now(), &mut remaining).is_none());
    let mut few = 4;
    assert!(recover(&lp, &p, end, &mut few).is_none());
    assert_eq!(few, 3);
    lp.c[0] += 0.5;
    assert!(recover(&lp, &p, end, &mut remaining).unwrap().1.is_none());
    lp.row_val[0] *= 2.;
    assert!(recover(&lp, &p, end, &mut remaining).is_none());
    lp.row_val[0] /= 2.;
    lp.lx[0] = 1.;
    assert!(recover(&lp, &p, end, &mut remaining).is_none());
}

#[test]
fn full_pricing_charges_a_profitable_omitted_column() {
    // Local master prices can imply a value of 10. The unpriced
    // alternative covers both rows for 2.
    let n = 4096;
    let mut c = vec![5.; n];
    c[n - 1] = 2.;
    let mut entries: Vec<_> = (0..n - 1).map(|j| (j % 2, j, 1.)).collect();
    entries.extend([(0, n - 1, 1.), (1, n - 1, 1.)]);
    let lp = LinearProgram::from_triplets(
        n,
        2,
        0.,
        c,
        vec![0.; n],
        vec![1.; n],
        vec![1.; 2],
        vec![1.; 2],
        vec![true; n],
        vec![String::new(); n],
        entries,
    );
    let local = restrict(&lp, &[0, 1]);
    assert!(local.safe_dual_bound(&[5., 5.], &local.lx, &local.ux) > 9.);
    assert!(lp.safe_dual_bound(&[5., 5.], &lp.lx, &lp.ux) <= 2.);
    let p = price(&lp, Instant::now() + Duration::from_secs(1)).unwrap();
    assert!(p.bound <= 2. && p.bound >= 1.99999);
    let mut rem = 100_000;
    let (r, closed) = propose(&lp, None, &mut rem).unwrap();
    assert!(closed);
    assert_eq!(r.bound, 2.);
    assert_eq!(r.point.unwrap()[n - 1], 1.);
}
