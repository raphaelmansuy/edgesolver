//! Unit set cover. Reduce cardinality by one and walk among assignments
//! of that size. Increase the weights of persistently uncovered demands.
use super::{Instant, LinearProgram, Proposal, Rng, incident, row, unique_columns, valid};

struct Walk<'a> {
    lp: &'a LinearProgram,
    x: Vec<f64>,
    load: Vec<usize>,
    weight: Vec<i64>,
    score: Vec<i64>,
    holes: Vec<usize>,
    pos: Vec<usize>,
}

impl Walk<'_> {
    // score is lost demand for selected sets, gained demand otherwise.
    fn flip(&mut self, j: usize) {
        let add = self.x[j] == 0.;
        self.x[j] = 1. - self.x[j];
        for i in incident(self.lp, j) {
            let w = self.weight[i];
            if add {
                self.load[i] += 1
            } else {
                self.load[i] -= 1
            }
            match (add, self.load[i]) {
                (true, 1) | (false, 0) => {
                    if add {
                        let k = self.pos[i];
                        self.holes.swap_remove(k);
                        if k < self.holes.len() {
                            self.pos[self.holes[k]] = k;
                        }
                    } else {
                        self.pos[i] = self.holes.len();
                        self.holes.push(i)
                    }
                    for (k, _) in row(self.lp, i) {
                        if k != j {
                            self.score[k] += if add { -w } else { w }
                        }
                    }
                }
                (true, 2) | (false, 1) => {
                    for (k, _) in row(self.lp, i) {
                        if k != j && self.x[k] > 0. {
                            self.score[k] += if add { -w } else { w };
                            break;
                        }
                    }
                }
                _ => (),
            }
        }
    }

    fn search(&mut self, rng: &mut Rng, end: Instant, bound: f64) -> Option<Vec<f64>> {
        let mut best = None;
        let mut age = vec![0; self.x.len()];
        let mut last = None;
        let mut selected = vec![];
        for t in 1..=1_000_000 {
            if t % 16 == 1 && Instant::now() >= end {
                break;
            }
            let feasible = self.holes.is_empty();
            if feasible {
                best = Some(self.x.clone());
                if selected.len() as f64 <= bound.max(1.) {
                    break;
                }
            }
            if best.is_some() {
                let k = selected
                    .iter()
                    .enumerate()
                    .min_by_key(|&(_, &j)| (Some(j) == last, self.score[j], age[j]))?
                    .0;
                let j = selected.swap_remove(k);
                self.flip(j);
                age[j] = t;
                last = None;
                if feasible || self.holes.is_empty() {
                    continue;
                }
            }
            let i = self.holes[rng.index(self.holes.len())];
            let j = row(self.lp, i)
                .map(|(j, _)| j)
                .max_by_key(|&j| (age[j] != t, self.score[j], -age[j]))?;
            self.flip(j);
            age[j] = t;
            selected.push(j);
            last = Some(j);
            if best.is_none() {
                continue;
            }
            for &i in &self.holes {
                self.weight[i] += 1;
                for (j, _) in row(self.lp, i) {
                    self.score[j] += 1
                }
            }
        }
        best
    }
}

// Three demands with no common set require two selections in their
// union. Look for triangles of overlapping, nearly tight demands.
fn separate(lp: &LinearProgram, x: &[f64], end: Instant) -> Vec<crate::lp::LinearRow> {
    let m = lp.num_cons;
    let tight: Vec<_> = (0..m)
        .map(|i| {
            lp.row_ptr[i + 1] - lp.row_ptr[i] <= 64
                && row(lp, i).map(|(j, _)| x[j]).sum::<f64>() < 1.08
        })
        .collect();
    let mut hits = vec![0u8; lp.num_vars];
    let mut cuts = vec![];
    let mut neighbors = vec![];
    for i in 0..m {
        if !tight[i] {
            continue;
        }
        neighbors.clear();
        for (j, _) in row(lp, i) {
            if x[j] > 0.04 && (lp.col_ptr[j + 1] - lp.col_ptr[j]) <= 256 {
                neighbors.extend(incident(lp, j).filter(|&k| k > i && tight[k]));
            }
        }
        neighbors.sort_unstable();
        neighbors.dedup();
        if neighbors.len() > 80 {
            continue;
        }
        if Instant::now() >= end {
            break;
        }
        for (t, &k) in neighbors.iter().enumerate() {
            let mut cols = vec![];
            let mut value = 0.;
            for (j, _) in row(lp, i).chain(row(lp, k)) {
                if hits[j] == 0 {
                    cols.push(j);
                    value += x[j]
                }
                hits[j] += 1;
            }
            if value < 1.99 {
                'third: for &h in &neighbors[t + 1..] {
                    let mut z = value;
                    for (j, _) in row(lp, h) {
                        match hits[j] {
                            2 => continue 'third,
                            0 => z += x[j],
                            _ => (),
                        }
                        if z >= 1.99 {
                            continue 'third;
                        }
                    }
                    let mut union = cols.clone();
                    union.extend(row(lp, h).filter_map(|(j, _)| (hits[j] == 0).then_some(j)));
                    union.sort_unstable();
                    cuts.push((z, union));
                    if cuts.len() >= 10000 {
                        break;
                    }
                }
            }
            for j in cols {
                hits[j] = 0
            }
        }
        if cuts.len() >= 10000 {
            break;
        }
    }
    cuts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    cuts.dedup_by(|a, b| a.1 == b.1);
    cuts.into_iter()
        .take(60)
        .map(|(_, v)| (v.into_iter().map(|j| (j, 1.)).collect(), 2., f64::INFINITY))
        .collect()
}

fn price(lp: &LinearProgram, end: Instant) -> (f64, u64) {
    let mut x = vec![0.; lp.num_vars];
    let mut y = vec![0.; lp.num_cons];
    let mut best = 0f64;
    let mut model = lp.clone();
    let mut iters = 0;
    // Every added row has unit coefficients. Use diagonal row/column
    // steps, warm-start after each batch, then polish the final relaxation.
    const ROUNDS: usize = 12;
    for round in 0..=ROUNDS {
        let mut act = vec![0.; model.num_cons];
        let step: Vec<_> = (0..lp.num_vars)
            .map(|j| 0.99 / (model.col_ptr[j + 1] - model.col_ptr[j]).max(1) as f64)
            .collect();
        let sigma: Vec<_> = model
            .row_ptr
            .windows(2)
            .map(|p| 1. / (p[1] - p[0]).max(1) as f64)
            .collect();
        y.resize(model.num_cons, 0.);
        let steps = if round < ROUNDS { 384 } else { 10000 };
        for t in 0..steps {
            if t % 16 == 0 && Instant::now() >= end {
                return (best, iters);
            }
            iters += 1;
            act.fill(0.);
            for j in 0..lp.num_vars {
                let rc = incident(&model, j).fold(1., |r, i| r - y[i]);
                let v = (x[j] - step[j] * rc).clamp(0., 1.);
                let pred = 2. * v - x[j];
                x[j] = v;
                if pred != 0. {
                    for i in incident(&model, j) {
                        act[i] += pred;
                    }
                }
            }
            for i in 0..model.num_cons {
                y[i] = (y[i] + sigma[i] * (model.lc[i] - act[i])).max(0.);
            }
            if t % 64 == 63 {
                // The recognizer requires binary columns, unit costs and zero offset.
                best = best.max(model.safe_dual_bound(&y, &lp.lx, &lp.ux).ceil());
            }
        }
        if round < ROUNDS {
            let cuts = separate(lp, &x, end);
            if !cuts.is_empty() {
                model = model.with_extra_rows(&cuts);
            }
        }
    }
    (best, iters)
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Proposal> {
    let (n, m) = (lp.num_vars, lp.num_cons);
    valid(
        m > 0
            && lp.row_val.len() <= 200000
            && n <= 10000
            && m <= 50000
            && lp.c0 == 0.
            && lp.c.iter().all(|&c| c == 1.)
            && lp.is_int.iter().all(|&b| b)
            && lp.lx.iter().all(|&x| x == 0.)
            && lp.ux.iter().all(|&x| x == 1.)
            && lp.lc.iter().all(|&b| b == 1.)
            && lp.uc.iter().all(|&b| b == f64::INFINITY)
            && lp.row_val.iter().all(|&v| v == 1.)
            && unique_columns(lp),
    )?;
    let mut walk = Walk {
        lp,
        x: vec![0.; n],
        load: vec![0; m],
        weight: vec![1; m],
        score: (0..n).map(|j| incident(lp, j).count() as i64).collect(),
        holes: (0..m).collect(),
        pos: (0..m).collect(),
    };
    let now = Instant::now();
    let (bound, iters) = price(lp, now + end.saturating_duration_since(now) / 2);
    let point = walk.search(rng, end, bound);
    Some(Proposal {
        point,
        bound,
        iters,
    })
}

#[test]
fn triples_require_empty_intersection_and_preserve_all_covers() {
    use super::super::eval_primal;
    for common in [false, true] {
        let t = if common { " + d" } else { "" };
        let text = format!(
            "Min a + b + c + d\nSubject To\n a + b + d >= 1\n b + c + d >= 1\n a + c{t} >= 1\nBinary a b c d\nEnd"
        );
        let lp = crate::lp_fmt::parse(&text).unwrap().lp;
        let end = Instant::now() + std::time::Duration::from_secs(1);
        let cuts = separate(&lp, &[0.5, 0.5, 0.5, 0.], end);
        assert_eq!(cuts.is_empty(), common);
        let stronger = lp.with_extra_rows(&cuts);
        let mut opt = f64::INFINITY;
        for mask in 0..16 {
            let x = [0, 1, 2, 3].map(|j| ((mask >> j) & 1) as f64);
            let (v, z) = eval_primal(&lp, &x);
            if v == 0. {
                assert_eq!(eval_primal(&stronger, &x), (v, z));
                opt = opt.min(z);
            }
        }
        let p = build(&lp, &mut Rng(0), end).unwrap();
        assert_eq!(p.bound, opt);
        assert_eq!(eval_primal(&lp, &p.point.unwrap()), (0., opt));
    }
}
