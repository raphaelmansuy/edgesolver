//! Eliminate signed binary pairs and their replicated cubic products.
//! Modulo two, a signed monomial depends only on its nonzero support.
//! Price all supports by a blocked subset transform, then lift the best
//! masks by choosing signs. Only the support relaxation gives a bound.
use super::super::{MipResult, Status};
use super::{Instant, LinearProgram, incident, matches_row, positive, row, unique_columns, valid};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq)]
struct Term {
    col: usize,
    vars: [usize; 3],
    sign: i32,
}
impl Term {
    fn value(self, state: &[i32]) -> i32 {
        let [a, b, c] = self.vars;
        self.sign * state[a] * state[b] * state[c]
    }
    fn support(self) -> usize {
        self.vars.iter().fold(0, |m, j| m | 1 << j)
    }
}

struct Equation {
    slack: usize,
    target: i32,
    terms: Vec<Term>,
}

struct Model {
    pairs: Vec<(usize, usize)>,
    signed: Vec<(usize, usize, i32)>,
    magnitudes: Vec<(usize, usize)>,
    equations: Vec<Equation>,
    minimum: u32,
    cost: i32,
    penalty: i32,
}

fn upper(lp: &LinearProgram, j: usize, b: f64, terms: &[(usize, f64)]) -> bool {
    incident(lp, j).any(|i| lp.uc[i] == b && matches_row(lp, i, terms))
}

// If any factor is zero the magnitude rows force the product to
// zero. Otherwise the eight signed facets pin it to +1 or -1.
fn product(
    lp: &LinearProgram,
    col: usize,
    code: &[Option<(usize, i32)>],
    abs: &[Option<usize>],
) -> Option<Term> {
    valid(lp.lx[col] == -1. && code[col].is_none())?;
    let mut term = None;
    let mut covered = 0u8;
    let mut zero = vec![];
    for i in incident(lp, col) {
        let size = lp.row_ptr[i + 1] - lp.row_ptr[i];
        if size == 2
            && lp.uc[i] == 0.
            && let Some((j, _)) = row(lp, i).find(|&(j, a)| abs[j].is_some() && a == -1.)
            && upper(lp, col, 0., &[(col, 1.), (j, -1.)])
            && upper(lp, col, 0., &[(col, -1.), (j, -1.)])
        {
            zero.push(abs[j]?);
        }
        if size != 4 {
            continue;
        }
        let mut out = 0;
        let mut factors = vec![];
        for (j, a) in row(lp, i) {
            valid(a.abs() == 1.)?;
            if j == col {
                out = a as i32
            } else {
                let (k, s) = code[j]?;
                factors.push((j, k, s * a as i32));
            }
        }
        factors.sort_unstable_by_key(|p| p.0);
        let mut vars = [0; 3];
        let mut sign = -out;
        let mut bits = 0;
        for (k, &(_, v, a)) in factors.iter().enumerate() {
            vars[k] = v;
            sign *= a;
            if a > 0 {
                bits |= 1 << k
            }
        }
        let t = Term { col, vars, sign };
        valid(*term.get_or_insert(t) == t)?;
        if lp.uc[i] == 2. {
            covered |= 1 << bits
        }
        if lp.lc[i] == -2. {
            covered |= 1 << (bits ^ 7)
        }
    }
    let t = term?;
    valid(covered == 255 && t.vars.iter().all(|j| zero.contains(j)))?;
    Some(t)
}

impl Model {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        valid(
            (4..=48).contains(&lp.is_int.iter().filter(|&&b| b).count())
                && n <= 10000
                && lp.row_val.len() <= 200000
                && lp.c0 == 0.
                && lp.ux.iter().all(|&v| v == 1.)
                && (0..n).all(|j| {
                    lp.c[j] >= 0.
                        && (lp.lx[j] == 0. || (lp.lx[j] == -1. && lp.c[j] == 0. && !lp.is_int[j]))
                })
                && unique_columns(lp),
        )?;
        let mut pairs = BTreeMap::new();
        let mut signed = vec![];
        let mut magnitudes = vec![];
        let mut code = vec![None; n];
        let mut abs = vec![None; n];
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            valid(lp.lc[i] == 0. && lp.row_ptr[i + 1] - lp.row_ptr[i] == 3)?;
            let mut bits: Vec<_> = row(lp, i).filter(|&(j, _)| lp.is_int[j]).collect();
            bits.sort_by_key(|p| p.0);
            let &[(a, p), (b, q)] = bits.as_slice() else {
                return None;
            };
            let (j, t) = row(lp, i).find(|&(j, _)| !lp.is_int[j])?;
            valid(
                t == 1. && p.abs() == 1. && q.abs() == 1. && code[j].is_none() && abs[j].is_none(),
            )?;
            let len = pairs.len();
            let k = *pairs.entry((a, b)).or_insert(len);
            if p == -q && lp.lx[j] == -1. {
                code[j] = Some((k, q as i32));
                signed.push((j, k, q as i32))
            } else {
                valid(p == -1. && q == -1. && lp.lx[j] == 0.)?;
                abs[j] = Some(k);
                magnitudes.push((j, k))
            }
        }
        valid((2..=24).contains(&pairs.len()) && !signed.is_empty())?;
        let mut ordered = vec![(0, 0); pairs.len()];
        for (pair, i) in pairs {
            ordered[i] = pair
        }
        let counts = |terms: &[(usize, usize)]| {
            let mut freq = vec![0; ordered.len()];
            for &(_, k) in terms {
                freq[k] += 1
            }
            freq
        };
        let freq = counts(&magnitudes);
        valid(freq[0] > 0 && freq.iter().all(|&v| v == freq[0]))?;
        // A positive magnitude is the sum of the two binary parts.
        // Its upper bound of one excludes simultaneous activation.
        let demand = (0..lp.num_cons).find(|&i| {
            lp.row_ptr[i + 1] - lp.row_ptr[i] == magnitudes.len()
                && row(lp, i).all(|(j, a)| abs[j].is_some() && a == 1.)
        })?;
        let minimum = (positive(lp.lc[demand])? as u32).div_ceil(freq[0]);
        let mut paid = vec![];
        let mut charged = vec![false; n];
        let mut unit = None;
        for &(j, k, _) in &signed {
            for i in incident(lp, j) {
                if lp.uc[i] != 0.
                    || lp.row_ptr[i + 1] - lp.row_ptr[i] != 2
                    || !row(lp, i).any(|p| p == (j, 1.))
                {
                    continue;
                }
                let (u, _) = row(lp, i).find(|&(u, v)| lp.c[u] > 0. && v == -1.)?;
                valid(
                    !std::mem::replace(&mut charged[u], true)
                        && upper(lp, j, 0., &[(j, -1.), (u, -1.)]),
                )?;
                valid(*unit.get_or_insert(lp.c[u]) == lp.c[u])?;
                paid.push((u, k));
            }
        }
        valid(counts(&paid) == freq)?;
        let cost = positive(unit?)? * freq[0] as i32;
        magnitudes.extend(paid);
        let mut equations = vec![];
        let mut penalty = None;
        for i in 0..lp.num_cons {
            if lp.row_ptr[i + 1] - lp.row_ptr[i] <= 4
                || !row(lp, i).any(|(j, a)| lp.lx[j] == -1. && a == 1.)
            {
                continue;
            }
            let (slack, _) = row(lp, i).find(|&(j, a)| lp.c[j] > 0. && a == -1.)?;
            valid(
                !std::mem::replace(&mut charged[slack], true)
                    && *penalty.get_or_insert(lp.c[slack]) == lp.c[slack],
            )?;
            let mut terms = vec![];
            let mut opposite = vec![(slack, -1.)];
            for (j, a) in row(lp, i).filter(|&(j, _)| j != slack) {
                valid(a == 1.)?;
                terms.push(product(lp, j, &code, &abs)?);
                opposite.push((j, -1.));
            }
            valid(
                lp.uc[i].abs() <= 1.
                    && lp.uc[i].fract() == 0.
                    && upper(lp, slack, -lp.uc[i], &opposite),
            )?;
            equations.push(Equation {
                slack,
                target: lp.uc[i] as i32,
                terms,
            });
            valid(equations.len() <= 64)?;
        }
        Some(Self {
            pairs: ordered,
            signed,
            magnitudes,
            equations,
            minimum,
            cost,
            penalty: positive(penalty?)?,
        })
    }

    fn lift(&self, lp: &LinearProgram, s: &[i32]) -> Option<Vec<f64>> {
        let mut x = vec![0.; lp.num_vars];
        for (&(a, b), &v) in self.pairs.iter().zip(s) {
            x[a] = v.max(0) as f64;
            x[b] = (-v).max(0) as f64
        }
        for &(j, k, v) in &self.signed {
            x[j] = (s[k] * v) as f64
        }
        for &(j, k) in &self.magnitudes {
            x[j] = s[k].abs() as f64
        }
        for e in &self.equations {
            let mut total = 0;
            for &t in &e.terms {
                let v = t.value(s);
                x[t.col] = v as f64;
                total += v
            }
            let residual = (total - e.target).abs();
            valid(residual <= 1)?;
            x[e.slack] = residual as f64;
        }
        Some(x)
    }

    fn price(&self, end: Instant) -> Option<(i32, Vec<usize>)> {
        let mut poly = BTreeMap::new();
        for (i, e) in self.equations.iter().enumerate() {
            let bit = 1u64 << i;
            if e.target != 0 {
                *poly.entry(0).or_insert(0) ^= bit
            }
            for &t in &e.terms {
                *poly.entry(t.support()).or_insert(0) ^= bit
            }
        }
        let mut best = i32::MAX;
        let mut masks = vec![];
        // Split high and low variables so the transform fits in 32 KiB.
        let width = 1usize << self.pairs.len().min(12);
        let mut block = vec![0u64; width];
        for high in (0..1usize << self.pairs.len()).step_by(width) {
            if Instant::now() >= end {
                return None;
            }
            block.fill(0);
            for (&set, &bits) in &poly {
                if set & !(width - 1) & !high == 0 {
                    block[set & (width - 1)] ^= bits;
                }
            }
            let mut size = 1;
            while size < width {
                for chunk in block.chunks_exact_mut(2 * size) {
                    let (lo, hi) = chunk.split_at_mut(size);
                    for (a, b) in hi.iter_mut().zip(lo) {
                        *a ^= *b
                    }
                }
                size *= 2;
            }
            for (low, &bits) in block.iter().enumerate() {
                let mask = high | low;
                let active = mask.count_ones();
                if active < self.minimum {
                    continue;
                }
                let value = self.cost * active as i32 + self.penalty * bits.count_ones() as i32;
                if value < best {
                    best = value;
                    masks.clear()
                }
                if value == best && masks.len() < 128 {
                    masks.push(mask)
                }
            }
        }
        valid(!masks.is_empty())?;
        Some((best, masks))
    }
}

pub(in crate::search::mip) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    budget: u64,
) -> Option<MipResult> {
    let model = Model::read(lp)?;
    let end = deadline.unwrap_or_else(|| Instant::now() + std::time::Duration::from_secs(2));
    let (bound, masks) = model.price(end)?;
    let mut r = MipResult::unknown(lp.num_vars);
    r.retain_bound(bound as f64);
    let mut state = vec![0; model.pairs.len()];
    for mask in masks {
        for signs in 0..1usize << mask.count_ones() {
            if r.nodes >= budget || Instant::now() >= end {
                return Some(r);
            }
            let mut bits = signs;
            for (k, s) in state.iter_mut().enumerate() {
                *s = if mask >> k & 1 == 0 {
                    0
                } else {
                    let v = 1 - 2 * (bits & 1) as i32;
                    bits >>= 1;
                    v
                };
            }
            r.nodes += 1;
            if let Some(x) = model.lift(lp, &state) {
                r.offer(lp, x);
                if r.primal_obj == bound as f64 && r.violation == 0. {
                    r.status = Status::Optimal;
                    return Some(r);
                }
            }
        }
    }
    Some(r)
}

#[test]
fn every_product_facet_is_required_for_support_pricing() {
    // Three signed pairs. Four copies of the same product, with a
    // residual at least the absolute value of their sum.
    let mut rows = vec![];
    for j in 0..3 {
        let a = 2 * j;
        rows.push((vec![(a, -1.), (a + 1, 1.), (6 + j, 1.)], 0., 0.));
        rows.push((vec![(a, -1.), (a + 1, -1.), (9 + j, 1.)], 0., 0.));
        for v in [-1., 1.] {
            rows.push((vec![(6 + j, v), (12 + j, -1.)], f64::NEG_INFINITY, 0.));
        }
    }
    rows.push((vec![(9, 1.), (10, 1.), (11, 1.)], 2., f64::INFINITY));
    for j in 15..19 {
        for k in 9..12 {
            for v in [-1., 1.] {
                rows.push((vec![(j, v), (k, -1.)], f64::NEG_INFINITY, 0.));
            }
        }
        for a in [-1., 1.] {
            for b in [-1., 1.] {
                rows.push((vec![(6, a), (7, b), (8, 1.), (j, -a * b)], -2., 2.));
            }
        }
    }
    for v in [-1., 1.] {
        rows.push((
            vec![(15, v), (16, v), (17, v), (18, v), (19, -1.)],
            f64::NEG_INFINITY,
            0.,
        ));
    }
    let mut c = vec![0.; 20];
    c[12..15].fill(1.);
    c[19] = 10.;
    let mut lo = vec![0.; 20];
    lo[6..9].fill(-1.);
    lo[15..19].fill(-1.);
    let mut bits = vec![false; 20];
    bits[..6].fill(true);
    let mut lp = LinearProgram::from_triplets(
        20,
        0,
        0.,
        c,
        lo,
        vec![1.; 20],
        vec![],
        vec![],
        bits,
        (0..20).map(|i| format!("x{i}")).collect(),
        vec![],
    )
    .with_extra_rows(&rows);
    let r = solve(&lp, None, 10).unwrap();
    assert_eq!(r.status, Status::Optimal);
    assert_eq!((r.dual_bound, r.primal_obj), (2., 2.));
    let facet = lp.uc.iter().position(|&v| v == 2.).unwrap();
    lp.uc[facet] = 3.;
    assert!(solve(&lp, None, 10).is_none());
}
