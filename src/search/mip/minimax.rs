//! Minimize the largest absolute residual of binary equations. A
//! quadratic energy distinguishes ties on the infinity-norm plateau.
use super::{LinearProgram, MipResult};
use crate::Rng;
use std::time::Instant;

pub(super) struct Residuals {
    bits: Vec<usize>,
    cols: Vec<[i32; 16]>,
    base: [i32; 16],
    slacks: Vec<[usize; 2]>,
    obj: usize,
}
impl Residuals {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if lp.num_vars > 128 || lp.num_cons > 64 {
            return None;
        }
        let obj = lp.c.iter().position(|&v| v > 0.)?;
        if lp.is_int[obj] || lp.c.iter().filter(|&&v| v != 0.).count() != 1 {
            return None;
        }
        let bits: Vec<_> = (0..lp.num_vars).filter(|&j| lp.is_int[j]).collect();
        let mut cols = vec![[0i32; 16]; bits.len()];
        let mut base = [0i32; 16];
        let mut slacks = vec![];
        let mut used = vec![false; lp.num_vars];
        if !(4..=80).contains(&bits.len()) || bits.iter().any(|&j| lp.lx[j] != 0. || lp.ux[j] != 1.)
        {
            return None;
        }
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            let mut pair = [None; 2];
            let a = slacks.len();
            if a >= 16 || lp.lc[i].fract() != 0. || lp.lc[i].abs() > 3000. {
                return None;
            }
            base[a] = -lp.lc[i] as i32;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                let v = lp.row_val[k];
                if lp.is_int[j] {
                    if v.abs() > 100. || v.fract() != 0. {
                        return None;
                    }
                    cols[bits.binary_search(&j).ok()?][a] = v as i32;
                } else {
                    if std::mem::replace(&mut used[j], true)
                        || j == obj
                        || v.abs() != 1.
                        || pair[usize::from(v < 0.)].replace(j).is_some()
                    {
                        return None;
                    }
                }
            }
            slacks.push([pair[0]?, pair[1]?]);
        }
        if slacks.len() < 2 || bits.len() + 2 * slacks.len() + 1 != lp.num_vars {
            return None;
        }
        Some(Self {
            bits,
            cols,
            base,
            slacks,
            obj,
        })
    }
    pub(super) fn improve(self, lp: &LinearProgram, r: &mut MipResult, end: Option<Instant>) {
        let Self {
            bits,
            cols,
            base,
            slacks,
            obj,
        } = self;
        let mut rng = Rng(307);
        let mut best = (r.primal_obj - lp.c0) / lp.c[obj];
        let mut x = r.x.clone();
        if !best.is_finite() {
            x.fill(0.);
        }
        let mut d = base;
        for (a, &j) in bits.iter().enumerate() {
            x[j] = f64::from(x[j] > 0.5);
            if x[j] > 0.5 {
                for (v, &c) in d.iter_mut().zip(&cols[a]) {
                    *v += c;
                }
            }
        }
        // 16 * (3000 + 80 * 100)^2 fits i32. All proposals
        // toggle one bit or exchange a zero and a one.
        let energy = |d: &[i32; 16]| d.iter().map(|x| x * x).sum::<i32>();
        for _ in 0..500 {
            if best <= 0. {
                break;
            }
            if end.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            let mut score = energy(&d);
            for step in 0..12000 {
                let i = rng.index(bits.len());
                let j = rng.index(bits.len());
                let single = rng.index(12) == 0;
                if !single && x[bits[i]] == x[bits[j]] {
                    continue;
                }
                let s = if x[bits[i]] > 0.5 { -1 } else { 1 };
                let mut next = d;
                for (k, q) in next.iter_mut().enumerate() {
                    *q += s * (cols[i][k] - if single { 0 } else { cols[j][k] });
                }
                let v = energy(&next);
                let temp = 2500. * (-4. * step as f64 / 12000.).exp();
                if v > score && rng.unit() > (f64::from(score - v) / temp).exp() {
                    continue;
                }
                d = next;
                score = v;
                x[bits[i]] = 1. - x[bits[i]];
                if !single {
                    x[bits[j]] = 1. - x[bits[j]];
                }
                let peak = d.iter().map(|x| x.abs()).max().unwrap() as f64;
                if peak < best {
                    x[obj] = peak;
                    for (p, &v) in slacks.iter().zip(&d) {
                        x[p[0]] = (-v).max(0) as f64;
                        x[p[1]] = v.max(0) as f64;
                    }
                    r.offer(lp, x.clone());
                    best = (r.primal_obj - lp.c0) / lp.c[obj];
                }
            }
        }
    }
}
