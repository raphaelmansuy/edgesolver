//! Exact meet-in-the-middle solver for low-dimensional binary packing.
//! Equality rows may have one nonnegative unit slack charged in the objective.
//! Eliminate these slacks and query the best compatible half-assignment in
//! an orthogonal range tree. All arithmetic is integral and bounded by 2^53.
use super::{LinearProgram, MipResult, checked_optimum};
use crate::time::Instant;

const DIM: usize = 8;
type Weights = [i32; DIM];
#[derive(Clone, Copy, Default)]
struct Point {
    used: Weights,
    gain: i64,
    mask: u32,
}
struct Block {
    min: Weights,
    best: Point,
    children: Option<Box<[Block; 2]>>,
    points: Vec<Point>,
}
impl Block {
    fn build(mut points: Vec<Point>, depth: usize, dim: usize) -> Self {
        let mut min = [i32::MAX; DIM];
        let mut best = points[0];
        for p in &points {
            for (l, &v) in min.iter_mut().zip(&p.used) {
                *l = (*l).min(v);
            }
            if p.gain > best.gain {
                best = *p;
            }
        }
        let children = if points.len() > 16 {
            let half = points.len() / 2;
            points.select_nth_unstable_by_key(half, |p| p.used[depth % dim]);
            let right = points.split_off(half);
            let mut pair = Box::new([
                Self::build(std::mem::take(&mut points), depth + 1, dim),
                Self::build(right, depth + 1, dim),
            ]);
            if pair[0].best.gain < pair[1].best.gain {
                pair.swap(0, 1);
            }
            Some(pair)
        } else {
            None
        };
        Self {
            min,
            best,
            children,
            points,
        }
    }
    fn query(&self, limit: &Weights, a: Point, inc: &mut (i64, u32)) {
        let fits = |v: &Weights| v.iter().zip(limit).all(|(x, b)| x <= b);
        if a.gain + self.best.gain <= inc.0 || !fits(&self.min) {
            return;
        }
        if fits(&self.best.used) {
            *inc = (a.gain + self.best.gain, a.mask | self.best.mask);
        } else if let Some(pair) = &self.children {
            for child in pair.iter() {
                child.query(limit, a, inc);
            }
        } else {
            for b in &self.points {
                if a.gain + b.gain > inc.0 && fits(&b.used) {
                    *inc = (a.gain + b.gain, a.mask | b.mask);
                }
            }
        }
    }
}

fn subsets(items: &[Point], limit: &Weights) -> Vec<Point> {
    let mut out = vec![Point::default()];
    for b in items {
        for i in 0..out.len() {
            let mut a = out[i];
            for (w, t) in a.used.iter_mut().zip(b.used) {
                *w += t;
            }
            if a.used.iter().zip(limit).all(|(x, y)| x <= y) {
                a.gain += b.gain;
                a.mask |= b.mask;
                out.push(a);
            }
        }
    }
    out
}

pub(super) fn solve(lp: &LinearProgram, deadline: Option<Instant>) -> Option<MipResult> {
    let m = lp.num_cons;
    let n = lp.num_vars;
    let small = |v: f64| v.fract() == 0. && v.abs() <= 1e6;
    if !(1..=DIM).contains(&m)
        || !(8..=32 + DIM).contains(&n)
        || lp.c0 != 0.
        || lp.lx.iter().any(|&v| v != 0.)
        || lp.c.iter().any(|&v| !small(v))
    {
        return None;
    }
    let mut cap = [0; DIM];
    let mut slack = [None; DIM];
    let mut vars = vec![];
    for j in 0..n {
        if lp.is_int[j] && lp.ux[j] == 1. {
            vars.push(j);
            continue;
        }
        let k = lp.col_ptr[j];
        if lp.is_int[j]
            || lp.ux[j] != f64::INFINITY
            || lp.col_ptr[j + 1] != k + 1
            || lp.col_val[k] != 1.
            || slack[lp.row_idx[k]].replace(j).is_some()
        {
            return None;
        }
    }
    if !(8..=32).contains(&vars.len()) {
        return None;
    }
    let mut offset = 0;
    for i in 0..m {
        if !small(lp.uc[i]) || lp.uc[i] < 0. {
            return None;
        }
        cap[i] = lp.uc[i] as i32;
        if let Some(j) = slack[i] {
            if lp.lc[i] != lp.uc[i] {
                return None;
            }
            offset += lp.c[j] as i64 * cap[i] as i64;
        } else if lp.lc[i] != f64::NEG_INFINITY {
            return None;
        }
    }
    let mut items = Vec::new();
    for (bit, &j) in vars.iter().enumerate() {
        let mut p = Point {
            gain: -lp.c[j] as i64,
            mask: 1 << bit,
            ..Point::default()
        };
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            let i = lp.row_idx[k];
            let a = lp.col_val[k];
            if !small(a) || a < 0. {
                return None;
            }
            p.used[i] = a as i32;
            if let Some(s) = slack[i] {
                p.gain += a as i64 * lp.c[s] as i64;
            }
        }
        if p.gain > 0 {
            items.push(p);
        }
    }
    let (a, b) = items.split_at(items.len() / 2);
    let right = Block::build(subsets(b, &cap), 0, m);
    let mut inc = (0, 0);
    for (idx, p) in subsets(a, &cap).into_iter().enumerate() {
        if idx % 64 == 0 && deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let limit = std::array::from_fn(|i| cap[i] - p.used[i]);
        right.query(&limit, p, &mut inc);
    }
    let mut x = vec![0.; n];
    for (bit, &j) in vars.iter().enumerate() {
        x[j] = ((inc.1 >> bit) & 1) as f64;
    }
    for (i, j) in slack.iter().copied().enumerate().take(m) {
        if let Some(j) = j {
            let used: f64 = (lp.row_ptr[i]..lp.row_ptr[i + 1])
                .map(|k| lp.row_val[k] * x[lp.col_idx[k]])
                .sum();
            x[j] = lp.uc[i] - used;
        }
    }
    checked_optimum(lp, x, (offset - inc.0) as f64)
}
