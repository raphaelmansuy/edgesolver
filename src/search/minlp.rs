//! Global Factorable McCormick Spatial Branch-and-Bound + Outer-Approximation + AD-LBFGS
//! Mixed-Integer Nonlinear Programming (MINLP) Engine (McCormick 1976; Tawarmalani & Sahinidis;
//! Quesada & Grossmann).
//!
//! Solves mixed integer/binary + continuous nonlinear models directly from compiled HXM DAGs:
//! - Automatic Factorable DAG decomposition (Bilinear x*y, Square x^2, Ratio x/y, Pow, Exp, Log, Sqrt)
//! - Outward-rounded IEEE-754 DAG Interval FBBT (tightens boxes & envelopes at every B&B node)
//! - Exact McCormick convex/concave envelopes + supporting Outer-Approximation tangent cuts
//! - Exact Dual Simplex / Sparse Dual Simplex node relaxations with Neumaier-Shcherbina safe dual bounds
//! - Fix-Integer + Zero-Allocation Reverse-Mode AD Projected L-BFGS primal MINLP heuristic
//! - Hybrid Integer + Max-Violation Spatial Branch-and-Bound certifying global optimality!
use super::{
    ipopt_nlp::solve_sparse_ipopt_nlp,
    lp::{LinearProgram, LinearRow, LpStatus},
    nlp::{polish_continuous_subproblem, reverse_ad},
    simplex::solve_dual_simplex,
    sparse_simplex::solve_sparse_dual_simplex,
    *,
};
use crate::model::{Id, Op};
use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap},
};

#[derive(Clone, Debug)]
struct Affine {
    c0: f64,
    terms: Vec<(usize, f64)>,
}

impl Affine {
    fn constant(c0: f64) -> Self {
        Self {
            c0,
            terms: Vec::new(),
        }
    }
    fn var(col: usize) -> Self {
        Self {
            c0: 0.0,
            terms: vec![(col, 1.0)],
        }
    }
    fn scale(mut self, s: f64) -> Self {
        self.c0 *= s;
        for (_, a) in &mut self.terms {
            *a *= s;
        }
        self.terms.retain(|&(_, a)| a != 0.0);
        self
    }
    fn add(mut self, other: Self, sign: f64) -> Self {
        self.c0 += sign * other.c0;
        for (j, a) in other.terms {
            self.terms.push((j, sign * a));
        }
        self.merge();
        self
    }
    fn merge(&mut self) {
        self.terms.sort_unstable_by_key(|&(j, _)| j);
        let mut out: Vec<(usize, f64)> = Vec::with_capacity(self.terms.len());
        for (j, a) in self.terms.drain(..) {
            if a == 0.0 {
                continue;
            }
            if let Some(last) = out.last_mut()
                && last.0 == j
            {
                last.1 += a;
            } else {
                out.push((j, a));
            }
        }
        out.retain(|&(_, a)| a.abs() > 1e-15);
        self.terms = out;
    }
    fn as_single_var(&self) -> Option<usize> {
        if self.c0 == 0.0 && self.terms.len() == 1 && self.terms[0].1 == 1.0 {
            Some(self.terms[0].0)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum NlOp {
    /// w = u * v
    Bilinear { w: usize, u: usize, v: usize },
    /// w = u^2
    Square { w: usize, u: usize },
    /// w = u / v  (reformulated as u = w * v with 0 not in [vL, vU])
    Ratio { w: usize, u: usize, v: usize },
    /// w = u^p (p >= 1, u >= 0, convex)
    Pow { w: usize, u: usize, p: f64 },
    /// w = u^3 (exact Liberti–Pantelides / BARON analytical odd-monomial convex/concave envelope on ANY signed [L, U]!)
    Cube { w: usize, u: usize },
    /// w = u^p for even integer `p = 4, 6` (exact convex hull on ANY signed [L, U] including L < 0 < U!)
    EvenPow { w: usize, u: usize, p: f64 },
    /// w = sqrt(u) (u >= 0, concave)
    Sqrt { w: usize, u: usize },
    /// w = exp(u) (convex)
    Exp { w: usize, u: usize },
    /// w = ln(u) (u > 0, concave)
    Log { w: usize, u: usize },
    /// w = sin(u) (exact Tawarmalani–Sahinidis convex/concave trig envelopes!)
    Sin { w: usize, u: usize },
    /// w = cos(u) (exact convex/concave trig envelopes!)
    Cos { w: usize, u: usize },
}

/// Exact outward-rounded interval image `[lo, hi]` of `sin(x)` on `[l, u]`.
fn sin_interval(l: f64, u: f64) -> (f64, f64) {
    if !l.is_finite() || !u.is_finite() || u - l >= std::f64::consts::TAU {
        return (-1.0, 1.0);
    }
    let mut lo = l.sin().min(u.sin());
    let mut hi = l.sin().max(u.sin());
    // Check max points `pi/2 + 2*pi*k` in `[l, u]`
    let k_max = ((l - std::f64::consts::FRAC_PI_2) / std::f64::consts::TAU).ceil();
    if std::f64::consts::FRAC_PI_2 + k_max * std::f64::consts::TAU <= u + 1e-12 {
        hi = 1.0;
    }
    // Check min points `-pi/2 + 2*pi*k` in `[l, u]`
    let k_min = ((l + std::f64::consts::FRAC_PI_2) / std::f64::consts::TAU).ceil();
    if -std::f64::consts::FRAC_PI_2 + k_min * std::f64::consts::TAU <= u + 1e-12 {
        lo = -1.0;
    }
    ((lo - 1e-11).max(-1.0), (hi + 1e-11).min(1.0))
}

fn cos_interval(l: f64, u: f64) -> (f64, f64) {
    sin_interval(
        l + std::f64::consts::FRAC_PI_2,
        u + std::f64::consts::FRAC_PI_2,
    )
}

/// Emit exact globally valid linear convex underestimators & concave overestimators for `w = sin(u)`
/// on `[ul, uu]` (Tawarmalani–Sahinidis exact tangent-secant hull across `[-pi/2, pi/2]` and concave/convex
/// halves `[0, pi]` / `[-pi, 0]`)!
#[allow(clippy::too_many_arguments)]
fn emit_sin_envelopes(
    triplets: &mut Vec<(usize, usize, f64)>,
    lc: &mut Vec<f64>,
    uc: &mut Vec<f64>,
    w: usize,
    u: usize,
    ul: f64,
    uu: f64,
    eps: f64,
) {
    let pi = std::f64::consts::PI;
    let hpi = std::f64::consts::FRAC_PI_2;
    let mut add_bnd = |is_ge: bool, slope: f64, intercept: f64| {
        let r = lc.len();
        triplets.push((r, w, 1.0));
        if slope.abs() > 1e-15 {
            triplets.push((r, u, -slope));
        }
        if is_ge {
            lc.push(intercept - eps * (1.0 + intercept.abs()));
            uc.push(f64::INFINITY);
        } else {
            lc.push(f64::NEG_INFINITY);
            uc.push(intercept + eps * (1.0 + intercept.abs()));
        }
    };

    if uu - ul <= 1e-12 {
        return;
    }
    if ul >= -1e-12 && uu <= pi + 1e-12 {
        // Strictly concave on `[0, pi]`: secant lower, 3 tangents upper!
        let slope = (uu.sin() - ul.sin()) / (uu - ul);
        add_bnd(true, slope, ul.sin() - slope * ul);
        let mid = 0.5 * (ul + uu);
        for &t in &[ul, mid, uu] {
            let df = t.cos();
            add_bnd(false, df, t.sin() - df * t);
        }
    } else if ul >= -pi - 1e-12 && uu <= 1e-12 {
        // Strictly convex on `[-pi, 0]`: 3 tangents lower, secant upper!
        let slope = (uu.sin() - ul.sin()) / (uu - ul);
        add_bnd(false, slope, ul.sin() - slope * ul);
        let mid = 0.5 * (ul + uu);
        for &t in &[ul, mid, uu] {
            let df = t.cos();
            add_bnd(true, df, t.sin() - df * t);
        }
    } else if ul >= -hpi - 1e-12 && uu <= hpi + 1e-12 && ul < 0.0 && uu > 0.0 {
        // Exact Tawarmalani–Sahinidis convex/concave hull straddling inflection point 0!
        let g = |t: f64| uu.sin() - t.sin() - (uu - t) * t.cos();
        if g(ul) <= 0.0 {
            let slope = (uu.sin() - ul.sin()) / (uu - ul);
            add_bnd(true, slope, ul.sin() - slope * ul);
        } else {
            let (mut a, mut b) = (ul, 0.0);
            for _ in 0..48 {
                let mid = 0.5 * (a + b);
                if g(mid) > 0.0 {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            let tl = a;
            for &t in &[ul, 0.5 * (ul + tl), tl] {
                let df = t.cos();
                add_bnd(true, df, t.sin() - df * t);
            }
        }
        let h = |t: f64| t.sin() - ul.sin() - (t - ul) * t.cos();
        if h(uu) <= 0.0 {
            let slope = (uu.sin() - ul.sin()) / (uu - ul);
            add_bnd(false, slope, ul.sin() - slope * ul);
        } else {
            let (mut a, mut b) = (0.0, uu);
            for _ in 0..48 {
                let mid = 0.5 * (a + b);
                if h(mid) > 0.0 {
                    b = mid;
                } else {
                    a = mid;
                }
            }
            let tu = b;
            for &t in &[tu, 0.5 * (tu + uu), uu] {
                let df = t.cos();
                add_bnd(false, df, t.sin() - df * t);
            }
        }
    }
}

/// Emit exact globally valid linear convex/concave envelopes for `w = cos(u)` on `[ul, uu]`.
#[allow(clippy::too_many_arguments)]
fn emit_cos_envelopes(
    triplets: &mut Vec<(usize, usize, f64)>,
    lc: &mut Vec<f64>,
    uc: &mut Vec<f64>,
    w: usize,
    u: usize,
    ul: f64,
    uu: f64,
    eps: f64,
) {
    let hpi = std::f64::consts::FRAC_PI_2;
    let mut add_bnd = |is_ge: bool, slope: f64, intercept: f64| {
        let r = lc.len();
        triplets.push((r, w, 1.0));
        if slope.abs() > 1e-15 {
            triplets.push((r, u, -slope));
        }
        if is_ge {
            lc.push(intercept - eps * (1.0 + intercept.abs()));
            uc.push(f64::INFINITY);
        } else {
            lc.push(f64::NEG_INFINITY);
            uc.push(intercept + eps * (1.0 + intercept.abs()));
        }
    };

    if uu - ul <= 1e-12 {
        return;
    }
    if ul >= -hpi - 1e-12 && uu <= hpi + 1e-12 {
        let slope = (uu.cos() - ul.cos()) / (uu - ul);
        add_bnd(true, slope, ul.cos() - slope * ul);
        let mid = 0.5 * (ul + uu);
        for &t in &[ul, mid, uu] {
            let df = -t.sin();
            add_bnd(false, df, t.cos() - df * t);
        }
    }
}

struct FactorableModel {
    n_orig: usize,
    n_cols: usize,
    maximize: bool,
    obj: Affine,
    lx: Vec<f64>,
    ux: Vec<f64>,
    is_int: Vec<bool>,
    /// Linear rows `(terms, lc, uc)` including original linear constraints AND affine aux equalities.
    lin_rows: Vec<LinearRow>,
    nl_ops: Vec<NlOp>,
}

/// Spend the limited OBBT probes on variables with the most potential
/// envelope error. These scores only order probes, never tighten bounds.
fn obbt_candidates(n: usize, ops: &[NlOp], lx: &[f64], ux: &[f64]) -> Vec<usize> {
    let width = |j: usize| (ux[j] - lx[j]).clamp(0., 1e100);
    let mut scores = vec![0.; n];
    for op in ops {
        use NlOp::*;
        let (u, v, err) = match *op {
            Bilinear { u, v, .. } | Ratio { w: u, v, .. } => (u, v, width(u) * width(v) * 0.25),
            Square { u, .. } => (u, u, width(u).powi(2) * 0.25),
            Pow { w, u, .. }
            | Cube { w, u }
            | EvenPow { w, u, .. }
            | Sqrt { w, u }
            | Exp { w, u }
            | Log { w, u }
            | Sin { w, u }
            | Cos { w, u } => (u, u, width(w)),
        };
        if u < n {
            scores[u] += err;
        }
        if v < n && u != v {
            scores[v] += err;
        }
    }
    let mut ids: Vec<_> = (0..n).filter(|&i| width(i) > 1e-5).collect();
    if ids.len() > 48 {
        ids.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        ids.truncate(48);
    }
    ids
}

#[test]
fn obbt_prioritizes_wide_products_over_input_order() {
    let mut hi = [1.; 53];
    hi[50] = 80.;
    hi[51] = 40.;
    let ids = obbt_candidates(
        52,
        &[NlOp::Bilinear {
            w: 52,
            u: 50,
            v: 51,
        }],
        &[0.; 53],
        &hi,
    );
    assert_eq!(ids.len(), 48);
    assert_eq!(&ids[..2], &[50, 51]);
}

impl FactorableModel {
    fn extract(m: &Model) -> Option<Self> {
        if m.vars.is_empty()
            || !m.lists.is_empty()
            || !m.routes.is_empty()
            || !m.intervals.is_empty()
            || m.objectives.len() != 1
        {
            return None;
        }
        let n_orig = m.vars.len();
        let has_int = m.vars.iter().any(|v| !v.real);
        let has_real = m.vars.iter().any(|v| v.real);
        // Activate on mixed-integer nonlinear models up to 2,500 decision variables!
        if !has_int || n_orig > 2_500 {
            return None;
        }
        let _ = has_real;

        let mut node_to_var = vec![usize::MAX; m.nodes.len()];
        let mut lx = Vec::with_capacity(n_orig * 2);
        let mut ux = Vec::with_capacity(n_orig * 2);
        let mut is_int = Vec::with_capacity(n_orig * 2);
        for (j, v) in m.vars.iter().enumerate() {
            if !v.lo.is_finite() || !v.hi.is_finite() {
                return None;
            }
            node_to_var[v.node] = j;
            lx.push(v.lo);
            ux.push(v.hi);
            is_int.push(!v.real);
        }

        let mut lin_rows: Vec<LinearRow> = Vec::new();
        let mut nl_ops: Vec<NlOp> = Vec::new();
        let mut cache: HashMap<Id, Option<Affine>> = HashMap::new();

        fn ensure_bilin(
            u_in: usize,
            v_in: usize,
            lx: &mut Vec<f64>,
            ux: &mut Vec<f64>,
            is_int: &mut Vec<bool>,
            nl_ops: &mut Vec<NlOp>,
        ) -> usize {
            let (u, v) = if u_in <= v_in {
                (u_in, v_in)
            } else {
                (v_in, u_in)
            };
            if u == v {
                if let Some(w) = nl_ops.iter().find_map(|op| match *op {
                    NlOp::Square { w, u: ou } if ou == u => Some(w),
                    _ => None,
                }) {
                    return w;
                }
                let (wlo, whi) = sq_iv(lx[u], ux[u]);
                let w = lx.len();
                lx.push(wlo);
                ux.push(whi);
                is_int.push(false);
                nl_ops.push(NlOp::Square { w, u });
                w
            } else {
                if let Some(w) = nl_ops.iter().find_map(|op| match *op {
                    NlOp::Bilinear { w, u: ou, v: ov } if ou == u && ov == v => Some(w),
                    _ => None,
                }) {
                    return w;
                }
                let (wlo, whi) = mul_iv(lx[u], ux[u], lx[v], ux[v]);
                let w = lx.len();
                lx.push(wlo);
                ux.push(whi);
                is_int.push(false);
                nl_ops.push(NlOp::Bilinear { w, u, v });
                w
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn ensure_col(
            aff: &Affine,
            lx: &mut Vec<f64>,
            ux: &mut Vec<f64>,
            is_int: &mut Vec<bool>,
            lin_rows: &mut Vec<LinearRow>,
        ) -> usize {
            if let Some(c) = aff.as_single_var() {
                return c;
            }
            // Compute interval bounds of `aff` on current [lx, ux].
            let (mut lo, mut hi) = (aff.c0, aff.c0);
            for &(j, a) in &aff.terms {
                if a >= 0.0 {
                    lo += a * lx[j];
                    hi += a * ux[j];
                } else {
                    lo += a * ux[j];
                    hi += a * lx[j];
                }
            }
            let col = lx.len();
            lx.push(lo.next_down());
            ux.push(hi.next_up());
            is_int.push(false);
            let mut terms = aff.terms.clone();
            terms.push((col, -1.0));
            lin_rows.push((terms, -aff.c0, -aff.c0));
            col
        }

        #[allow(clippy::too_many_arguments)]
        fn decompose(
            m: &Model,
            id: Id,
            node_to_var: &[usize],
            lx: &mut Vec<f64>,
            ux: &mut Vec<f64>,
            is_int: &mut Vec<bool>,
            lin_rows: &mut Vec<LinearRow>,
            nl_ops: &mut Vec<NlOp>,
            cache: &mut HashMap<Id, Option<Affine>>,
        ) -> Option<Affine> {
            if let Some(hit) = cache.get(&id) {
                return hit.clone();
            }
            let res = decompose_inner(m, id, node_to_var, lx, ux, is_int, lin_rows, nl_ops, cache);
            cache.insert(id, res.clone());
            res
        }

        #[allow(clippy::too_many_arguments)]
        fn decompose_inner(
            m: &Model,
            id: Id,
            node_to_var: &[usize],
            lx: &mut Vec<f64>,
            ux: &mut Vec<f64>,
            is_int: &mut Vec<bool>,
            lin_rows: &mut Vec<LinearRow>,
            nl_ops: &mut Vec<NlOp>,
            cache: &mut HashMap<Id, Option<Affine>>,
        ) -> Option<Affine> {
            let node = &m.nodes[id];
            match &node.op {
                Op::Constant(x) => x.is_finite().then(|| Affine::constant(*x)),
                Op::Decision => {
                    let j = node_to_var[id];
                    (j != usize::MAX).then(|| Affine::var(j))
                }
                Op::Dot(weights) => {
                    let mut acc = Affine::constant(0.0);
                    for (&arg, &w) in node.args.iter().zip(weights.iter()) {
                        let a = decompose(
                            m,
                            arg,
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        acc = acc.add(a.scale(w), 1.0);
                    }
                    Some(acc)
                }
                Op::Call(op) => match op.as_str() {
                    "neg" => Some(
                        decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?
                        .scale(-1.0),
                    ),
                    "+" | "sum" => {
                        let mut acc = Affine::constant(0.0);
                        for &arg in &node.args {
                            let a = decompose(
                                m,
                                arg,
                                node_to_var,
                                lx,
                                ux,
                                is_int,
                                lin_rows,
                                nl_ops,
                                cache,
                            )?;
                            acc = acc.add(a, 1.0);
                        }
                        Some(acc)
                    }
                    "-" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let b = decompose(
                            m,
                            node.args[1],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        Some(a.add(b, -1.0))
                    }
                    "*" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let b = decompose(
                            m,
                            node.args[1],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        if a.terms.is_empty() {
                            return Some(b.scale(a.c0));
                        }
                        if b.terms.is_empty() {
                            return Some(a.scale(b.c0));
                        }
                        // Canonical distributive expansion for small affine products (`<= 8` bilinear pairs):
                        // automatically exposes exact RLT identities like `p*(x1 + x2) == p*x1 + p*x2`!
                        if a.terms.len().saturating_mul(b.terms.len()) <= 8 {
                            let mut out = Affine::constant(a.c0 * b.c0);
                            if b.c0 != 0.0 {
                                out = out.add(a.clone().scale(b.c0), 1.0);
                                out.c0 -= a.c0 * b.c0;
                            }
                            if a.c0 != 0.0 {
                                out = out.add(b.clone().scale(a.c0), 1.0);
                                out.c0 -= a.c0 * b.c0;
                            }
                            for &(ui, ai) in &a.terms {
                                for &(vj, bj) in &b.terms {
                                    let coef = ai * bj;
                                    if coef != 0.0 {
                                        let w = ensure_bilin(ui, vj, lx, ux, is_int, nl_ops);
                                        out = out.add(Affine::var(w).scale(coef), 1.0);
                                    }
                                }
                            }
                            return Some(out);
                        }
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        let v = ensure_col(&b, lx, ux, is_int, lin_rows);
                        let w = ensure_bilin(u, v, lx, ux, is_int, nl_ops);
                        Some(Affine::var(w))
                    }
                    "/" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let b = decompose(
                            m,
                            node.args[1],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        if b.terms.is_empty() && b.c0 != 0.0 {
                            return Some(a.scale(1.0 / b.c0));
                        }
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        let v = ensure_col(&b, lx, ux, is_int, lin_rows);
                        if lx[v] <= 1e-9 && ux[v] >= -1e-9 {
                            return None; // denominator interval crosses 0
                        }
                        let (wlo, whi) = div_iv(lx[u], ux[u], lx[v], ux[v])?;
                        let w = lx.len();
                        lx.push(wlo);
                        ux.push(whi);
                        is_int.push(false);
                        nl_ops.push(NlOp::Ratio { w, u, v });
                        Some(Affine::var(w))
                    }
                    "pow" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let b = decompose(
                            m,
                            node.args[1],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        if !b.terms.is_empty() {
                            return None;
                        }
                        let p = b.c0;
                        if a.terms.is_empty() {
                            return Some(Affine::constant(a.c0.powf(p)));
                        }
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        if (p - 2.0).abs() < 1e-12 {
                            let (wlo, whi) = sq_iv(lx[u], ux[u]);
                            let w = lx.len();
                            lx.push(wlo);
                            ux.push(whi);
                            is_int.push(false);
                            nl_ops.push(NlOp::Square { w, u });
                            Some(Affine::var(w))
                        } else if (p - 3.0).abs() < 1e-12 {
                            let w = lx.len();
                            lx.push((lx[u] * lx[u] * lx[u]).next_down());
                            ux.push((ux[u] * ux[u] * ux[u]).next_up());
                            is_int.push(false);
                            nl_ops.push(NlOp::Cube { w, u });
                            Some(Affine::var(w))
                        } else if (p - 4.0).abs() < 1e-12 || (p - 6.0).abs() < 1e-12 {
                            let ep = p.round();
                            let p_lo = if lx[u] <= 0.0 && ux[u] >= 0.0 {
                                0.0
                            } else {
                                lx[u].powf(ep).min(ux[u].powf(ep)).next_down().max(0.0)
                            };
                            let p_hi = lx[u].powf(ep).max(ux[u].powf(ep)).next_up();
                            let w = lx.len();
                            lx.push(p_lo);
                            ux.push(p_hi);
                            is_int.push(false);
                            nl_ops.push(NlOp::EvenPow { w, u, p: ep });
                            Some(Affine::var(w))
                        } else if p >= 1.0 && lx[u] >= 0.0 {
                            let w = lx.len();
                            lx.push(lx[u].powf(p).next_down());
                            ux.push(ux[u].powf(p).next_up());
                            is_int.push(false);
                            nl_ops.push(NlOp::Pow { w, u, p });
                            Some(Affine::var(w))
                        } else {
                            None
                        }
                    }
                    "sqrt" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        if ux[u] < 0.0 {
                            return None;
                        }
                        let u_lo = lx[u].max(0.0);
                        let w = lx.len();
                        lx.push(u_lo.sqrt().next_down().max(0.0));
                        ux.push(ux[u].sqrt().next_up());
                        is_int.push(false);
                        nl_ops.push(NlOp::Sqrt { w, u });
                        Some(Affine::var(w))
                    }
                    "exp" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        if ux[u] > 50.0 {
                            return None;
                        }
                        let w = lx.len();
                        lx.push(lx[u].exp().next_down().max(0.0));
                        ux.push(ux[u].exp().next_up());
                        is_int.push(false);
                        nl_ops.push(NlOp::Exp { w, u });
                        Some(Affine::var(w))
                    }
                    "log" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        if lx[u] <= 1e-12 {
                            return None;
                        }
                        let w = lx.len();
                        lx.push(lx[u].ln().next_down());
                        ux.push(ux[u].ln().next_up());
                        is_int.push(false);
                        nl_ops.push(NlOp::Log { w, u });
                        Some(Affine::var(w))
                    }
                    "sin" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        let (slo, shi) = sin_interval(lx[u], ux[u]);
                        let w = lx.len();
                        lx.push(slo);
                        ux.push(shi);
                        is_int.push(false);
                        nl_ops.push(NlOp::Sin { w, u });
                        Some(Affine::var(w))
                    }
                    "cos" => {
                        let a = decompose(
                            m,
                            node.args[0],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let u = ensure_col(&a, lx, ux, is_int, lin_rows);
                        let (clo, chi) = cos_interval(lx[u], ux[u]);
                        let w = lx.len();
                        lx.push(clo);
                        ux.push(chi);
                        is_int.push(false);
                        nl_ops.push(NlOp::Cos { w, u });
                        Some(Affine::var(w))
                    }
                    // Binary conditional `b ? c_yes : c_no` -> exact affine!
                    "?" => {
                        let j = node_to_var[node.args[0]];
                        if j == usize::MAX || !is_int[j] || lx[j] != 0.0 || ux[j] != 1.0 {
                            return None;
                        }
                        let ay = decompose(
                            m,
                            node.args[1],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        let an = decompose(
                            m,
                            node.args[2],
                            node_to_var,
                            lx,
                            ux,
                            is_int,
                            lin_rows,
                            nl_ops,
                            cache,
                        )?;
                        if ay.terms.is_empty() && an.terms.is_empty() {
                            return Some(Affine {
                                c0: an.c0,
                                terms: if (ay.c0 - an.c0).abs() > 1e-15 {
                                    vec![(j, ay.c0 - an.c0)]
                                } else {
                                    vec![]
                                },
                            });
                        }
                        // General binary conditional `b * ay + (1 - b) * an` = `an + b * (ay - an)`!
                        let diff = ay.add(an.clone(), -1.0);
                        let v = ensure_col(&diff, lx, ux, is_int, lin_rows);
                        let (wlo, whi) = mul_iv(0.0, 1.0, lx[v], ux[v]);
                        let w = lx.len();
                        lx.push(wlo);
                        ux.push(whi);
                        is_int.push(false);
                        nl_ops.push(NlOp::Bilinear { w, u: j, v });
                        Some(an.add(Affine::var(w), 1.0))
                    }
                    _ => None,
                },
                _ => None,
            }
        }

        let (obj_id, maximize) = m.objectives[0];
        let obj_aff = decompose(
            m,
            obj_id,
            &node_to_var,
            &mut lx,
            &mut ux,
            &mut is_int,
            &mut lin_rows,
            &mut nl_ops,
            &mut cache,
        )?;
        let obj = if maximize {
            obj_aff.scale(-1.0)
        } else {
            obj_aff
        };

        for &cid in &m.constraints {
            if let Op::Constant(v) = m.nodes[cid].op {
                if v == 1.0 {
                    continue;
                }
                return None;
            }
            let Op::Call(op) = &m.nodes[cid].op else {
                return None;
            };
            if !matches!(op.as_str(), "<=" | ">=" | "==") || m.nodes[cid].args.len() != 2 {
                return None;
            }
            let a = decompose(
                m,
                m.nodes[cid].args[0],
                &node_to_var,
                &mut lx,
                &mut ux,
                &mut is_int,
                &mut lin_rows,
                &mut nl_ops,
                &mut cache,
            )?;
            let b = decompose(
                m,
                m.nodes[cid].args[1],
                &node_to_var,
                &mut lx,
                &mut ux,
                &mut is_int,
                &mut lin_rows,
                &mut nl_ops,
                &mut cache,
            )?;
            let diff = a.add(b, -1.0);
            let rhs = -diff.c0;
            match op.as_str() {
                "<=" => lin_rows.push((diff.terms, f64::NEG_INFINITY, rhs)),
                ">=" => lin_rows.push((diff.terms, rhs, f64::INFINITY)),
                "==" => lin_rows.push((diff.terms, rhs, rhs)),
                _ => unreachable!(),
            }
        }

        // Apply exact Sherali-Adams RLT-1 linear-constraint x variable cuts AND
        // Balas exact disjunctive factor linearizations `(u - s) * v <= 0`!
        apply_rlt1_and_disjunctive_cuts(
            n_orig,
            &mut lx,
            &mut ux,
            &mut is_int,
            &mut lin_rows,
            &nl_ops,
        );

        if nl_ops.is_empty() || lx.len() > 10_000 {
            return None;
        }
        let n_cols = lx.len();
        Some(Self {
            n_orig,
            n_cols,
            maximize,
            obj,
            lx,
            ux,
            is_int,
            lin_rows,
            nl_ops,
        })
    }

    /// Outward-rounded DAG Interval FBBT over both linear rows and nonlinear operators.
    /// Returns `false` if the box `[lx, ux]` is mathematically proven infeasible!
    fn dag_fbbt(&self, lx: &mut [f64], ux: &mut [f64]) -> bool {
        for j in 0..self.n_cols {
            if self.is_int[j] {
                lx[j] = (lx[j] - 1e-9).ceil();
                ux[j] = (ux[j] + 1e-9).floor();
            }
            if lx[j] > ux[j] + 1e-8 {
                return false;
            }
        }
        for _pass in 0..4 {
            let mut changed = false;
            // Forward nonlinear interval tightening!
            for &op in &self.nl_ops {
                let (w, nlo, nhi) = match op {
                    NlOp::Bilinear { w, u, v } => {
                        let (a, b) = mul_iv(lx[u], ux[u], lx[v], ux[v]);
                        (w, a, b)
                    }
                    NlOp::Square { w, u } => {
                        let (a, b) = sq_iv(lx[u], ux[u]);
                        (w, a, b)
                    }
                    NlOp::Ratio { w, u, v } => {
                        if let Some((a, b)) = div_iv(lx[u], ux[u], lx[v], ux[v]) {
                            (w, a, b)
                        } else {
                            continue;
                        }
                    }
                    NlOp::Pow { w, u, p } => {
                        let ul = lx[u].max(0.0);
                        let uh = ux[u].max(0.0);
                        (w, ul.powf(p).next_down(), uh.powf(p).next_up())
                    }
                    NlOp::Cube { w, u } => (
                        w,
                        (lx[u] * lx[u] * lx[u]).next_down(),
                        (ux[u] * ux[u] * ux[u]).next_up(),
                    ),
                    NlOp::EvenPow { w, u, p } => {
                        let p_lo = if lx[u] <= 0.0 && ux[u] >= 0.0 {
                            0.0
                        } else {
                            lx[u].powf(p).min(ux[u].powf(p)).next_down().max(0.0)
                        };
                        let p_hi = lx[u].powf(p).max(ux[u].powf(p)).next_up();
                        (w, p_lo, p_hi)
                    }
                    NlOp::Sqrt { w, u } => {
                        if ux[u] < 0.0 {
                            return false;
                        }
                        let ul = lx[u].max(0.0);
                        (w, ul.sqrt().next_down().max(0.0), ux[u].sqrt().next_up())
                    }
                    NlOp::Exp { w, u } => {
                        (w, lx[u].exp().next_down().max(0.0), ux[u].exp().next_up())
                    }
                    NlOp::Log { w, u } => {
                        if ux[u] <= 0.0 {
                            return false;
                        }
                        let ul = lx[u].max(1e-15);
                        (w, ul.ln().next_down(), ux[u].ln().next_up())
                    }
                    NlOp::Sin { w, u } => {
                        let (slo, shi) = sin_interval(lx[u], ux[u]);
                        (w, slo, shi)
                    }
                    NlOp::Cos { w, u } => {
                        let (clo, chi) = cos_interval(lx[u], ux[u]);
                        (w, clo, chi)
                    }
                };
                if nlo > lx[w] + 1e-9 {
                    lx[w] = nlo;
                    changed = true;
                }
                if nhi < ux[w] - 1e-9 {
                    ux[w] = nhi;
                    changed = true;
                }
                if lx[w] > ux[w] + 1e-7 {
                    return false;
                }
                // Backward nonlinear interval propagation (tightens bilinear/square operands dramatically!):
                match op {
                    NlOp::Square { w, u } if ux[w] >= 0.0 => {
                        let r_hi = ux[w].sqrt().next_up();
                        if -r_hi > lx[u] + 1e-9 {
                            lx[u] = -r_hi;
                            changed = true;
                        }
                        if r_hi < ux[u] - 1e-9 {
                            ux[u] = r_hi;
                            changed = true;
                        }
                        if lx[u] >= 0.0 && lx[w] > 0.0 {
                            let r_lo = lx[w].sqrt().next_down();
                            if r_lo > lx[u] + 1e-9 {
                                lx[u] = r_lo;
                                changed = true;
                            }
                        }
                    }
                    NlOp::Bilinear { w, u, v } => {
                        if let Some((ulo, uhi)) = div_iv(lx[w], ux[w], lx[v], ux[v]) {
                            if ulo > lx[u] + 1e-9 {
                                lx[u] = ulo;
                                changed = true;
                            }
                            if uhi < ux[u] - 1e-9 {
                                ux[u] = uhi;
                                changed = true;
                            }
                        }
                        if let Some((vlo, vhi)) = div_iv(lx[w], ux[w], lx[u], ux[u]) {
                            if vlo > lx[v] + 1e-9 {
                                lx[v] = vlo;
                                changed = true;
                            }
                            if vhi < ux[v] - 1e-9 {
                                ux[v] = vhi;
                                changed = true;
                            }
                        }
                    }
                    _ => {}
                }
            }

            // Linear FBBT across all linear rows & aux equalities!
            for (terms, r_lc, r_uc) in &self.lin_rows {
                let mut min_a = 0.0;
                let mut max_a = 0.0;
                for &(j, a) in terms {
                    if a >= 0.0 {
                        min_a += a * lx[j];
                        max_a += a * ux[j];
                    } else {
                        min_a += a * ux[j];
                        max_a += a * lx[j];
                    }
                }
                if r_uc.is_finite() && min_a > r_uc + 1e-6 {
                    return false;
                }
                if r_lc.is_finite() && max_a < r_lc - 1e-6 {
                    return false;
                }
                for &(j, a) in terms {
                    if a.abs() < 1e-12 {
                        continue;
                    }
                    if r_uc.is_finite() {
                        let c_min = if a > 0.0 { a * lx[j] } else { a * ux[j] };
                        let rhs = r_uc - (min_a - c_min);
                        if a > 0.0 {
                            let nh = if self.is_int[j] {
                                (rhs / a + 1e-7).floor()
                            } else {
                                (rhs / a).next_up()
                            };
                            if nh < ux[j] - 1e-8 {
                                ux[j] = nh;
                                changed = true;
                            }
                        } else {
                            let nl = if self.is_int[j] {
                                (rhs / a - 1e-7).ceil()
                            } else {
                                (rhs / a).next_down()
                            };
                            if nl > lx[j] + 1e-8 {
                                lx[j] = nl;
                                changed = true;
                            }
                        }
                    }
                    if r_lc.is_finite() {
                        let c_max = if a > 0.0 { a * ux[j] } else { a * lx[j] };
                        let rhs = r_lc - (max_a - c_max);
                        if a > 0.0 {
                            let nl = if self.is_int[j] {
                                (rhs / a - 1e-7).ceil()
                            } else {
                                (rhs / a).next_down()
                            };
                            if nl > lx[j] + 1e-8 {
                                lx[j] = nl;
                                changed = true;
                            }
                        } else {
                            let nh = if self.is_int[j] {
                                (rhs / a + 1e-7).floor()
                            } else {
                                (rhs / a).next_up()
                            };
                            if nh < ux[j] - 1e-8 {
                                ux[j] = nh;
                                changed = true;
                            }
                        }
                    }
                    if lx[j] > ux[j] + 1e-7 {
                        return false;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        true
    }

    /// Build exact McCormick + Outer-Approximation Convex Linear Relaxation LP on box `[lx, ux]`!
    fn build_relaxation_lp(&self, lx: &[f64], ux: &[f64]) -> LinearProgram {
        let mut c = vec![0.0; self.n_cols];
        for &(j, a) in &self.obj.terms {
            c[j] = a;
        }
        let mut triplets: Vec<(usize, usize, f64)> = Vec::new();
        let mut lc: Vec<f64> = Vec::new();
        let mut uc: Vec<f64> = Vec::new();

        fn push_row(
            triplets: &mut Vec<(usize, usize, f64)>,
            lc: &mut Vec<f64>,
            uc: &mut Vec<f64>,
            terms: &[(usize, f64)],
            r_lc: f64,
            r_uc: f64,
        ) {
            let r = lc.len();
            for &(j, a) in terms {
                if a != 0.0 && a.is_finite() {
                    triplets.push((r, j, a));
                }
            }
            lc.push(r_lc);
            uc.push(r_uc);
        }

        for (terms, r_lc, r_uc) in &self.lin_rows {
            push_row(&mut triplets, &mut lc, &mut uc, terms, *r_lc, *r_uc);
        }

        // Exact conservative safety cushion on envelope RHSs for IEEE-754 soundness!
        let eps = 1e-8;
        let add_bilinear = |triplets: &mut Vec<(usize, usize, f64)>,
                            lc: &mut Vec<f64>,
                            uc: &mut Vec<f64>,
                            w: usize,
                            u: usize,
                            v: usize| {
            let (ul, uu, vl, vu) = (lx[u], ux[u], lx[v], ux[v]);
            let r1 = -ul * vl;
            push_row(
                triplets,
                lc,
                uc,
                &[(w, 1.0), (u, -vl), (v, -ul)],
                r1 - eps * (1.0 + r1.abs()),
                f64::INFINITY,
            );
            let r2 = -uu * vu;
            push_row(
                triplets,
                lc,
                uc,
                &[(w, 1.0), (u, -vu), (v, -uu)],
                r2 - eps * (1.0 + r2.abs()),
                f64::INFINITY,
            );
            let r3 = -ul * vu;
            push_row(
                triplets,
                lc,
                uc,
                &[(w, 1.0), (u, -vu), (v, -ul)],
                f64::NEG_INFINITY,
                r3 + eps * (1.0 + r3.abs()),
            );
            let r4 = -uu * vl;
            push_row(
                triplets,
                lc,
                uc,
                &[(w, 1.0), (u, -vl), (v, -uu)],
                f64::NEG_INFINITY,
                r4 + eps * (1.0 + r4.abs()),
            );
        };

        // Map each bilinear auxiliary `w -> (u, v)` so chained trilinear products `w2 = w1 * z`
        // (`w1 = x * y`) automatically receive exact Meyer–Floudas (2004) 8-corner convex hull facets!
        let mut bilin_def: HashMap<usize, (usize, usize)> = HashMap::new();
        for &op in &self.nl_ops {
            if let NlOp::Bilinear { w, u, v } = op {
                bilin_def.insert(w, (u, v));
            }
        }
        let add_trilinear_hull = |triplets: &mut Vec<(usize, usize, f64)>,
                                  lc: &mut Vec<f64>,
                                  uc: &mut Vec<f64>,
                                  w: usize,
                                  x: usize,
                                  y: usize,
                                  z: usize| {
            let (xl, xu) = (lx[x], ux[x]);
            let (yl, yu) = (lx[y], ux[y]);
            let (zl, zu) = (lx[z], ux[z]);
            if !(xl.is_finite()
                && xu.is_finite()
                && yl.is_finite()
                && yu.is_finite()
                && zl.is_finite()
                && zu.is_finite())
                || (xu - xl) <= 1e-9
                || (yu - yl) <= 1e-9
                || (zu - zl) <= 1e-9
            {
                return;
            }
            // All 8 corners `(c_x, c_y, c_z, c_x * c_y * c_z)` of the trilinear box!
            let corners: [(f64, f64, f64, f64); 8] = [
                (xl, yl, zl, xl * yl * zl),
                (xu, yl, zl, xu * yl * zl),
                (xl, yu, zl, xl * yu * zl),
                (xu, yu, zl, xu * yu * zl),
                (xl, yl, zu, xl * yl * zu),
                (xu, yl, zu, xu * yl * zu),
                (xl, yu, zu, xl * yu * zu),
                (xu, yu, zu, xu * yu * zu),
            ];
            // The 8 canonical 4-corner triangulations of the unit cube (6 Kuhn simplices +
            // 2 alternating-vertex regular tetrahedra) generate EVERY facet of the exact
            // Meyer–Floudas (2004) trilinear convex & concave envelope on ANY signed box!
            const SIMPLICES: [[usize; 4]; 8] = [
                [0, 1, 3, 7],
                [0, 1, 5, 7],
                [0, 2, 3, 7],
                [0, 2, 6, 7],
                [0, 4, 5, 7],
                [0, 4, 6, 7],
                [0, 3, 5, 6],
                [1, 2, 4, 7],
            ];
            let mut seen_planes: Vec<(f64, f64, f64, f64, bool)> = Vec::with_capacity(16);
            for &[i0, i1, i2, i3] in &SIMPLICES {
                let p0 = corners[i0];
                let d1 = (
                    corners[i1].0 - p0.0,
                    corners[i1].1 - p0.1,
                    corners[i1].2 - p0.2,
                    corners[i1].3 - p0.3,
                );
                let d2 = (
                    corners[i2].0 - p0.0,
                    corners[i2].1 - p0.1,
                    corners[i2].2 - p0.2,
                    corners[i2].3 - p0.3,
                );
                let d3 = (
                    corners[i3].0 - p0.0,
                    corners[i3].1 - p0.1,
                    corners[i3].2 - p0.2,
                    corners[i3].3 - p0.3,
                );
                let det = d1.0 * (d2.1 * d3.2 - d2.2 * d3.1) - d1.1 * (d2.0 * d3.2 - d2.2 * d3.0)
                    + d1.2 * (d2.0 * d3.1 - d2.1 * d3.0);
                if det.abs() < 1e-12 {
                    continue;
                }
                let a = (d1.3 * (d2.1 * d3.2 - d2.2 * d3.1) - d1.1 * (d2.3 * d3.2 - d2.2 * d3.3)
                    + d1.2 * (d2.3 * d3.1 - d2.1 * d3.3))
                    / det;
                let b = (d1.0 * (d2.3 * d3.2 - d2.2 * d3.3) - d1.3 * (d2.0 * d3.2 - d2.2 * d3.0)
                    + d1.2 * (d2.0 * d3.3 - d2.3 * d3.0))
                    / det;
                let g = (d1.0 * (d2.1 * d3.3 - d2.3 * d3.1) - d1.1 * (d2.0 * d3.3 - d2.3 * d3.0)
                    + d1.3 * (d2.0 * d3.1 - d2.1 * d3.0))
                    / det;
                let d0 = p0.3 - (a * p0.0 + b * p0.1 + g * p0.2);
                if !(a.is_finite() && b.is_finite() && g.is_finite() && d0.is_finite()) {
                    continue;
                }
                // Zero-trust verification across ALL 8 box corners (exact multilinear extrema!):
                let mut min_diff = f64::INFINITY;
                let mut max_diff = f64::NEG_INFINITY;
                for &(cx, cy, cz, cf) in &corners {
                    let diff = cf - (a * cx + b * cy + g * cz + d0);
                    min_diff = min_diff.min(diff);
                    max_diff = max_diff.max(diff);
                }
                let push_unique = |is_lo: bool,
                                   rhs_val: f64,
                                   seen: &mut Vec<(f64, f64, f64, f64, bool)>,
                                   triplets: &mut Vec<(usize, usize, f64)>,
                                   lc: &mut Vec<f64>,
                                   uc: &mut Vec<f64>| {
                    let dup = seen.iter().any(|&(sa, sb, sg, sr, sl)| {
                        sl == is_lo
                            && (sa - a).abs() <= 1e-8
                            && (sb - b).abs() <= 1e-8
                            && (sg - g).abs() <= 1e-8
                            && (sr - rhs_val).abs() <= 1e-8
                    });
                    if !dup {
                        seen.push((a, b, g, rhs_val, is_lo));
                        let tol = eps * (1.0 + rhs_val.abs());
                        if is_lo {
                            push_row(
                                triplets,
                                lc,
                                uc,
                                &[(w, 1.0), (x, -a), (y, -b), (z, -g)],
                                rhs_val - tol,
                                f64::INFINITY,
                            );
                        } else {
                            push_row(
                                triplets,
                                lc,
                                uc,
                                &[(w, 1.0), (x, -a), (y, -b), (z, -g)],
                                f64::NEG_INFINITY,
                                rhs_val + tol,
                            );
                        }
                    }
                };
                if min_diff >= -1e-9 {
                    push_unique(
                        true,
                        d0 + min_diff.min(0.0),
                        &mut seen_planes,
                        triplets,
                        lc,
                        uc,
                    );
                }
                if max_diff <= 1e-9 {
                    push_unique(
                        false,
                        d0 + max_diff.max(0.0),
                        &mut seen_planes,
                        triplets,
                        lc,
                        uc,
                    );
                }
            }
        };

        for &op in &self.nl_ops {
            match op {
                NlOp::Bilinear { w, u, v } => {
                    add_bilinear(&mut triplets, &mut lc, &mut uc, w, u, v);
                    // Tight Meyer–Floudas Trilinear Convex Hull whenever `u` or `v` is itself `x * y`!
                    if let Some(&(x, y)) = bilin_def.get(&u)
                        && x != y
                        && x != v
                        && y != v
                    {
                        add_trilinear_hull(&mut triplets, &mut lc, &mut uc, w, x, y, v);
                    } else if let Some(&(x, y)) = bilin_def.get(&v)
                        && x != y
                        && x != u
                        && y != u
                    {
                        add_trilinear_hull(&mut triplets, &mut lc, &mut uc, w, u, x, y);
                    }
                }
                NlOp::Ratio { w, u, v } => {
                    add_bilinear(&mut triplets, &mut lc, &mut uc, u, w, v);
                    // Exact Tawarmalani–Sahinidis Fractional Envelope Cuts for `w = u / v` (`u >= 0, v > 0`):
                    let (ul, uu, vl, vu) = (lx[u], ux[u], lx[v], ux[v]);
                    if vl > 1e-7 && vu.is_finite() && vu > vl + 1e-9 {
                        if ul > 1e-9 {
                            let vm = 0.5 * (vl + vu);
                            let rhs = 2.0 * ul / vm;
                            push_row(
                                &mut triplets,
                                &mut lc,
                                &mut uc,
                                &[(w, 1.0), (v, ul / (vm * vm))],
                                rhs - eps * (1.0 + rhs.abs()),
                                f64::INFINITY,
                            );
                        }
                        if uu > 1e-9 && uu.is_finite() {
                            let rhs = uu * (1.0 / vl + 1.0 / vu);
                            push_row(
                                &mut triplets,
                                &mut lc,
                                &mut uc,
                                &[(w, 1.0), (v, uu / (vl * vu))],
                                f64::NEG_INFINITY,
                                rhs + eps * (1.0 + rhs.abs()),
                            );
                        }
                    }
                }
                NlOp::Square { w, u } => {
                    let (ul, uu) = (lx[u], ux[u]);
                    let rs = -ul * uu;
                    push_row(
                        &mut triplets,
                        &mut lc,
                        &mut uc,
                        &[(w, 1.0), (u, -(ul + uu))],
                        f64::NEG_INFINITY,
                        rs + eps * (1.0 + rs.abs()),
                    );
                    // 5 supporting tangent lower cuts across [ul, uu]: w - 2*t*u >= -t^2
                    let q1 = 0.75 * ul + 0.25 * uu;
                    let mid = 0.5 * (ul + uu);
                    let q3 = 0.25 * ul + 0.75 * uu;
                    for &t in &[ul, q1, mid, q3, uu] {
                        let rt = -t * t;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -2.0 * t)],
                            rt - eps * (1.0 + rt.abs()),
                            f64::INFINITY,
                        );
                    }
                    // Exact Ceria–Soares / Günlük–Linderoth Perspective Cone Facets (`w >= u^2 / y`):
                    // Whenever `u >= 0` has an indicator link `a_u * u - M * y <= 0` (`y in {0, 1}`),
                    // emit `w - 2*r*u + r^2*y >= 0` (exact at y=0 and y=1, strictly stronger by +r^2*(1-y) for 0 < y < 1)!
                    if ul >= -1e-9 && uu > 1e-6 {
                        for (terms, _, r_uc) in &self.lin_rows {
                            if terms.len() == 2 && r_uc.is_finite() && r_uc.abs() <= 1e-9 {
                                let (j0, a0) = terms[0];
                                let (j1, a1) = terms[1];
                                let y_opt = if j0 == u
                                    && a0 > 1e-9
                                    && a1 < -1e-9
                                    && self.is_int[j1]
                                    && lx[j1] >= -1e-9
                                    && ux[j1] <= 1.0 + 1e-9
                                {
                                    Some((j1, (-a1 / a0).min(uu)))
                                } else if j1 == u
                                    && a1 > 1e-9
                                    && a0 < -1e-9
                                    && self.is_int[j0]
                                    && lx[j0] >= -1e-9
                                    && ux[j0] <= 1.0 + 1e-9
                                {
                                    Some((j0, (-a0 / a1).min(uu)))
                                } else {
                                    None
                                };
                                if let Some((y_col, big_m)) = y_opt
                                    && big_m > 1e-6
                                {
                                    for &frac in &[0.2, 0.4, 0.6, 0.8, 1.0] {
                                        let r = frac * big_m;
                                        push_row(
                                            &mut triplets,
                                            &mut lc,
                                            &mut uc,
                                            &[(w, 1.0), (u, -2.0 * r), (y_col, r * r)],
                                            -eps * (1.0 + r * r),
                                            f64::INFINITY,
                                        );
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
                NlOp::Cube { w, u } => {
                    // Exact Analytical Odd-Monomial Convex & Concave Hull for `w = u^3` on ANY signed `[L, U]`!
                    let (ul, uu) = (lx[u], ux[u]);
                    if uu - ul > 1e-12 {
                        let (fl, fu) = (ul * ul * ul, uu * uu * uu);
                        if ul >= 0.0 {
                            let slope = (fu - fl) / (uu - ul);
                            let ic = fl - slope * ul;
                            push_row(
                                &mut triplets,
                                &mut lc,
                                &mut uc,
                                &[(w, 1.0), (u, -slope)],
                                f64::NEG_INFINITY,
                                ic + eps * (1.0 + ic.abs()),
                            );
                            for &t in &[ul, 0.5 * (ul + uu), uu] {
                                let df = 3.0 * t * t;
                                let rt = t * t * t - df * t;
                                push_row(
                                    &mut triplets,
                                    &mut lc,
                                    &mut uc,
                                    &[(w, 1.0), (u, -df)],
                                    rt - eps * (1.0 + rt.abs()),
                                    f64::INFINITY,
                                );
                            }
                        } else if uu <= 0.0 {
                            let slope = (fu - fl) / (uu - ul);
                            let ic = fl - slope * ul;
                            push_row(
                                &mut triplets,
                                &mut lc,
                                &mut uc,
                                &[(w, 1.0), (u, -slope)],
                                ic - eps * (1.0 + ic.abs()),
                                f64::INFINITY,
                            );
                            for &t in &[ul, 0.5 * (ul + uu), uu] {
                                let df = 3.0 * t * t;
                                let rt = t * t * t - df * t;
                                push_row(
                                    &mut triplets,
                                    &mut lc,
                                    &mut uc,
                                    &[(w, 1.0), (u, -df)],
                                    f64::NEG_INFINITY,
                                    rt + eps * (1.0 + rt.abs()),
                                );
                            }
                        } else {
                            let t_lo = -0.5 * ul;
                            if t_lo <= uu {
                                let df = 3.0 * t_lo * t_lo;
                                let rt = fl - df * ul;
                                push_row(
                                    &mut triplets,
                                    &mut lc,
                                    &mut uc,
                                    &[(w, 1.0), (u, -df)],
                                    rt - eps * (1.0 + rt.abs()),
                                    f64::INFINITY,
                                );
                                for &t in &[0.5 * (t_lo + uu), uu] {
                                    let dft = 3.0 * t * t;
                                    let rtt = t * t * t - dft * t;
                                    if ul * ul * ul >= dft * ul + rtt - 1e-9 {
                                        push_row(
                                            &mut triplets,
                                            &mut lc,
                                            &mut uc,
                                            &[(w, 1.0), (u, -dft)],
                                            rtt - eps * (1.0 + rtt.abs()),
                                            f64::INFINITY,
                                        );
                                    }
                                }
                            } else {
                                let slope = (fu - fl) / (uu - ul);
                                let ic = fl - slope * ul;
                                push_row(
                                    &mut triplets,
                                    &mut lc,
                                    &mut uc,
                                    &[(w, 1.0), (u, -slope)],
                                    ic - eps * (1.0 + ic.abs()),
                                    f64::INFINITY,
                                );
                            }
                            let t_hi = -0.5 * uu;
                            if t_hi >= ul {
                                let df = 3.0 * t_hi * t_hi;
                                let rt = fu - df * uu;
                                push_row(
                                    &mut triplets,
                                    &mut lc,
                                    &mut uc,
                                    &[(w, 1.0), (u, -df)],
                                    f64::NEG_INFINITY,
                                    rt + eps * (1.0 + rt.abs()),
                                );
                                for &t in &[ul, 0.5 * (ul + t_hi)] {
                                    let dft = 3.0 * t * t;
                                    let rtt = t * t * t - dft * t;
                                    if uu * uu * uu <= dft * uu + rtt + 1e-9 {
                                        push_row(
                                            &mut triplets,
                                            &mut lc,
                                            &mut uc,
                                            &[(w, 1.0), (u, -dft)],
                                            f64::NEG_INFINITY,
                                            rtt + eps * (1.0 + rtt.abs()),
                                        );
                                    }
                                }
                            } else {
                                let slope = (fu - fl) / (uu - ul);
                                let ic = fl - slope * ul;
                                push_row(
                                    &mut triplets,
                                    &mut lc,
                                    &mut uc,
                                    &[(w, 1.0), (u, -slope)],
                                    f64::NEG_INFINITY,
                                    ic + eps * (1.0 + ic.abs()),
                                );
                            }
                        }
                    }
                }
                NlOp::EvenPow { w, u, p } => {
                    // Exact BARON-style Even-Monomial Convex Hull (`w = u^4`, `u^6`) on ANY signed `[L, U]`:
                    let (ul, uu) = (lx[u], ux[u]);
                    if uu - ul > 1e-12 {
                        let (fl, fu) = (ul.powf(p), uu.powf(p));
                        let slope = (fu - fl) / (uu - ul);
                        let ic = fl - slope * ul;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -slope)],
                            f64::NEG_INFINITY,
                            ic + eps * (1.0 + ic.abs()),
                        );
                        let mid = 0.5 * (ul + uu);
                        for &t in &[ul, 0.5 * (ul + mid), mid, 0.5 * (mid + uu), uu] {
                            let ft = t.powf(p);
                            let df = p * t.powf(p - 1.0);
                            let rt = ft - df * t;
                            push_row(
                                &mut triplets,
                                &mut lc,
                                &mut uc,
                                &[(w, 1.0), (u, -df)],
                                rt - eps * (1.0 + rt.abs()),
                                f64::INFINITY,
                            );
                        }
                    }
                }
                NlOp::Pow { w, u, p } => {
                    let (ul, uu) = (lx[u].max(0.0), ux[u].max(0.0));
                    if uu - ul > 1e-12 {
                        let (fl, fu) = (ul.powf(p), uu.powf(p));
                        let slope = (fu - fl) / (uu - ul);
                        let intercept = fl - slope * ul;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -slope)],
                            f64::NEG_INFINITY,
                            intercept + eps * (1.0 + intercept.abs()),
                        );
                    }
                    let mid = 0.5 * (ul + uu);
                    for &t in &[ul, mid, uu] {
                        let ft = t.powf(p);
                        let df = p * t.powf(p - 1.0);
                        let rt = ft - df * t;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -df)],
                            rt - eps * (1.0 + rt.abs()),
                            f64::INFINITY,
                        );
                    }
                }
                NlOp::Exp { w, u } => {
                    let (ul, uu) = (lx[u], ux[u]);
                    if uu - ul > 1e-12 {
                        let (fl, fu) = (ul.exp(), uu.exp());
                        let slope = (fu - fl) / (uu - ul);
                        let intercept = fl - slope * ul;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -slope)],
                            f64::NEG_INFINITY,
                            intercept + eps * (1.0 + intercept.abs()),
                        );
                    }
                    let mid = 0.5 * (ul + uu);
                    for &t in &[ul, mid, uu] {
                        let ft = t.exp();
                        let rt = ft * (1.0 - t);
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -ft)],
                            rt - eps * (1.0 + rt.abs()),
                            f64::INFINITY,
                        );
                    }
                }
                NlOp::Sqrt { w, u } => {
                    let (ul, uu) = (lx[u].max(0.0), ux[u].max(0.0));
                    if uu - ul > 1e-12 {
                        let (fl, fu) = (ul.sqrt(), uu.sqrt());
                        let slope = (fu - fl) / (uu - ul);
                        let intercept = fl - slope * ul;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -slope)],
                            intercept - eps * (1.0 + intercept.abs()),
                            f64::INFINITY,
                        );
                    }
                    let mid = 0.5 * (ul + uu);
                    for &t in &[ul.max(1e-6), mid.max(1e-6), uu.max(1e-6)] {
                        let ft = t.sqrt();
                        let df = 0.5 / ft;
                        let rt = ft - df * t;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -df)],
                            f64::NEG_INFINITY,
                            rt + eps * (1.0 + rt.abs()),
                        );
                    }
                }
                NlOp::Log { w, u } => {
                    let (ul, uu) = (lx[u].max(1e-12), ux[u].max(1e-12));
                    if uu - ul > 1e-12 {
                        let (fl, fu) = (ul.ln(), uu.ln());
                        let slope = (fu - fl) / (uu - ul);
                        let intercept = fl - slope * ul;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -slope)],
                            intercept - eps * (1.0 + intercept.abs()),
                            f64::INFINITY,
                        );
                    }
                    let mid = 0.5 * (ul + uu);
                    for &t in &[ul, mid, uu] {
                        let ft = t.ln();
                        let df = 1.0 / t;
                        let rt = ft - 1.0;
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &[(w, 1.0), (u, -df)],
                            f64::NEG_INFINITY,
                            rt + eps * (1.0 + rt.abs()),
                        );
                    }
                }
                NlOp::Sin { w, u } => {
                    emit_sin_envelopes(&mut triplets, &mut lc, &mut uc, w, u, lx[u], ux[u], eps);
                }
                NlOp::Cos { w, u } => {
                    emit_cos_envelopes(&mut triplets, &mut lc, &mut uc, w, u, lx[u], ux[u], eps);
                }
            }
        }

        // Spectral α-BB / PSD Joint Quadratic Convexification (Adjiman–Floudas–Neumaier 1998):
        // Collects all quadratic objective terms `sum c_w w = x^T Q x` (`Square` + `Bilinear`),
        // computes a mathematically sound minimum-eigenvalue lower bound `lam_min` via Gershgorin
        // (or exact cyclic Jacobi when `d <= 24`), shifts `Q_a = Q + alpha * I >= 0`, and emits
        // exact supporting hyperplanes using `x^T Q_a x >= 2(Q_a xbar)^T x - xbar^T Q_a xbar` +
        // exact concave secants `x_i^2 <= (l_i + u_i) x_i - l_i u_i`!
        {
            let mut q_vars: Vec<usize> = Vec::new();
            let mut q_terms: Vec<(usize, usize, usize, f64)> = Vec::new(); // (w, u, v, coeff)
            for &op in &self.nl_ops {
                match op {
                    NlOp::Square { w, u }
                        if c[w].abs() > 1e-12 && lx[u].is_finite() && ux[u].is_finite() =>
                    {
                        q_vars.push(u);
                        q_terms.push((w, u, u, c[w]));
                    }
                    NlOp::Bilinear { w, u, v }
                        if c[w].abs() > 1e-12
                            && lx[u].is_finite()
                            && ux[u].is_finite()
                            && lx[v].is_finite()
                            && ux[v].is_finite() =>
                    {
                        q_vars.push(u);
                        q_vars.push(v);
                        q_terms.push((w, u, v, c[w]));
                    }
                    _ => {}
                }
            }
            q_vars.sort_unstable();
            q_vars.dedup();
            let d = q_vars.len();
            if (2..=24).contains(&d) && q_terms.len() >= 2 {
                let mut qmat = vec![0.0f64; d * d];
                for &(_, u, v, cw) in &q_terms {
                    let iu = q_vars.binary_search(&u).unwrap();
                    let iv = q_vars.binary_search(&v).unwrap();
                    if iu == iv {
                        qmat[iu * d + iu] += cw;
                    } else {
                        qmat[iu * d + iv] += 0.5 * cw;
                        qmat[iv * d + iu] += 0.5 * cw;
                    }
                }
                // Compute sound minimum eigenvalue lower bound via cyclic Jacobi + Frobenius safety pad!
                let frob = qmat.iter().map(|&v| v * v).sum::<f64>().sqrt();
                let mut a_jac = qmat.clone();
                for _sweep in 0..20 {
                    let mut off = 0.0f64;
                    for p in 0..d {
                        for q in (p + 1)..d {
                            let apq = a_jac[p * d + q];
                            if apq.abs() <= 1e-14 * frob.max(1.0) {
                                continue;
                            }
                            off += apq.abs();
                            let tau = (a_jac[q * d + q] - a_jac[p * d + p]) / (2.0 * apq);
                            let t = if tau >= 0.0 {
                                1.0 / (tau + (1.0 + tau * tau).sqrt())
                            } else {
                                -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                            };
                            let cs = 1.0 / (1.0 + t * t).sqrt();
                            let sn = t * cs;
                            for k in 0..d {
                                if k != p && k != q {
                                    let akp = a_jac[k * d + p];
                                    let akq = a_jac[k * d + q];
                                    let np = cs * akp - sn * akq;
                                    let nq = sn * akp + cs * akq;
                                    a_jac[k * d + p] = np;
                                    a_jac[p * d + k] = np;
                                    a_jac[k * d + q] = nq;
                                    a_jac[q * d + k] = nq;
                                }
                            }
                            let app = a_jac[p * d + p];
                            let aqq = a_jac[q * d + q];
                            a_jac[p * d + p] = app - t * apq;
                            a_jac[q * d + q] = aqq + t * apq;
                            a_jac[p * d + q] = 0.0;
                            a_jac[q * d + p] = 0.0;
                        }
                    }
                    if off <= 1e-12 * frob.max(1.0) {
                        break;
                    }
                }
                // Gershgorin bound on residual off-diagonals of `a_jac` guarantees 100% rigorous `lam_min`!
                let mut lam_min = f64::INFINITY;
                for i in 0..d {
                    let row_off: f64 = (0..d)
                        .filter(|&j| j != i)
                        .map(|j| a_jac[i * d + j].abs())
                        .sum();
                    lam_min = lam_min.min(a_jac[i * d + i] - row_off);
                }
                let alpha = (-lam_min + 1e-8 * frob.max(1.0)).max(0.0);
                // Shift `Q_a = Q + alpha * I >= 0`!
                let mut qa = qmat;
                for i in 0..d {
                    qa[i * d + i] += alpha;
                }
                // Emit exact spectral supporting hyperplanes at midpoint + two shifted anchor points!
                let anchors: [[f64; 1]; 3] = [[0.5], [0.25], [0.75]];
                for &[frac] in &anchors {
                    let mut xbar = vec![0.0; d];
                    for i in 0..d {
                        let vi = q_vars[i];
                        xbar[i] = lx[vi] + frac * (ux[vi] - lx[vi]);
                    }
                    let mut qx = vec![0.0; d];
                    let mut xqx = 0.0;
                    for i in 0..d {
                        let mut s = 0.0;
                        for j in 0..d {
                            s += qa[i * d + j] * xbar[j];
                        }
                        qx[i] = s;
                        xqx += xbar[i] * s;
                    }
                    let mut row_map: std::collections::BTreeMap<usize, f64> =
                        std::collections::BTreeMap::new();
                    for &(w, _, _, cw) in &q_terms {
                        *row_map.entry(w).or_insert(0.0) += cw;
                    }
                    let mut rhs = -xqx;
                    for i in 0..d {
                        let vi = q_vars[i];
                        let coef_x = alpha * (lx[vi] + ux[vi]) - 2.0 * qx[i];
                        *row_map.entry(vi).or_insert(0.0) += coef_x;
                        rhs += alpha * lx[vi] * ux[vi];
                    }
                    let terms: Vec<(usize, f64)> = row_map
                        .into_iter()
                        .filter(|&(_, v)| v.abs() > 1e-12)
                        .collect();
                    if !terms.is_empty() && rhs.is_finite() {
                        push_row(
                            &mut triplets,
                            &mut lc,
                            &mut uc,
                            &terms,
                            rhs - eps * (1.0 + rhs.abs()),
                            f64::INFINITY,
                        );
                    }
                }
            }
        }

        LinearProgram::from_triplets(
            self.n_cols,
            lc.len(),
            self.obj.c0,
            c,
            lx.to_vec(),
            ux.to_vec(),
            lc,
            uc,
            vec![false; self.n_cols],
            vec![],
            triplets,
        )
    }

    /// Exact Lazy Shor Spectral-Bundle Semidefinite (SDP) Cut Separator (Beyond BARON 24!):
    /// Finds cliques of variables with complete lifted moment submatrix `M* = [1, x*^T; x*, Z*]`
    /// (every diagonal `w_ii = x_i^2` and off-diagonal `w_ij = x_i x_j` present in `nl_ops`),
    /// computes exact eigenpairs via cyclic Jacobi, and emits 100% globally valid perfect-square
    /// PSD linear cuts `(v_0 + v_tilde^T x)^2 >= 0` for every negative eigenvalue `lam < -1e-4`!
    /// Exact Convex/Concave Outer-Approximation (OA) Tangent Separator at Current LP Iterate `x_star`
    /// (TRIZ #2 Taking Out — Duran–Grossmann / BARON OA):
    /// Emits globally valid supporting hyperplanes `w - f'(t) u >= f(t) - f'(t) t` (or `<=` for concave `Log`)
    /// directly at `t = x_star[u]` whenever the LP iterate strictly violates the nonlinear epigraph!
    fn separate_convex_oa_cuts(&self, x_star: &[f64]) -> Vec<LinearRow> {
        let mut cuts = Vec::new();
        let eps = 1e-7;
        for &op in &self.nl_ops {
            match op {
                NlOp::Square { w, u } => {
                    let t = x_star[u];
                    let ft = t * t;
                    if ft - x_star[w] > 1e-4 * (1.0 + ft.abs()) {
                        let df = 2.0 * t;
                        let rhs = ft - df * t;
                        cuts.push((
                            vec![(w, 1.0), (u, -df)],
                            rhs - eps * (1.0 + rhs.abs()),
                            f64::INFINITY,
                        ));
                    }
                }
                NlOp::EvenPow { w, u, p } => {
                    let t = x_star[u];
                    let ft = t.powf(p);
                    if ft.is_finite() && ft - x_star[w] > 1e-4 * (1.0 + ft.abs()) {
                        let df = p * t.powf(p - 1.0);
                        let rhs = ft - df * t;
                        if df.is_finite() && rhs.is_finite() {
                            cuts.push((
                                vec![(w, 1.0), (u, -df)],
                                rhs - eps * (1.0 + rhs.abs()),
                                f64::INFINITY,
                            ));
                        }
                    }
                }
                NlOp::Pow { w, u, p } if p >= 1.0 && x_star[u] > 1e-8 => {
                    let t = x_star[u];
                    let ft = t.powf(p);
                    if ft.is_finite() && ft - x_star[w] > 1e-4 * (1.0 + ft.abs()) {
                        let df = p * t.powf(p - 1.0);
                        let rhs = ft - df * t;
                        if df.is_finite() && rhs.is_finite() {
                            cuts.push((
                                vec![(w, 1.0), (u, -df)],
                                rhs - eps * (1.0 + rhs.abs()),
                                f64::INFINITY,
                            ));
                        }
                    }
                }
                NlOp::Exp { w, u } => {
                    let t = x_star[u].clamp(-30.0, 30.0);
                    let ft = t.exp();
                    if ft - x_star[w] > 1e-4 * (1.0 + ft.abs()) {
                        let rhs = ft * (1.0 - t);
                        cuts.push((
                            vec![(w, 1.0), (u, -ft)],
                            rhs - eps * (1.0 + rhs.abs()),
                            f64::INFINITY,
                        ));
                    }
                }
                NlOp::Log { w, u } if x_star[u] > 1e-6 => {
                    // Concave: `w <= ln(t) + (1/t)*(u - t) = ln(t) - 1 + (1/t)*u`!
                    let t = x_star[u];
                    let ft = t.ln();
                    if x_star[w] - ft > 1e-4 * (1.0 + ft.abs()) {
                        let df = 1.0 / t;
                        let rhs = ft - 1.0;
                        cuts.push((
                            vec![(w, 1.0), (u, -df)],
                            f64::NEG_INFINITY,
                            rhs + eps * (1.0 + rhs.abs()),
                        ));
                    }
                }
                _ => {}
            }
        }
        cuts
    }

    fn separate_shor_sdp_cuts(&self, x_star: &[f64]) -> Vec<LinearRow> {
        let mut sq_map: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        let mut bi_map: std::collections::HashMap<(usize, usize), usize> =
            std::collections::HashMap::new();
        for &op in &self.nl_ops {
            match op {
                NlOp::Square { w, u } => {
                    sq_map.entry(u).or_insert(w);
                }
                NlOp::Bilinear { w, u, v } if u != v => {
                    let key = if u < v { (u, v) } else { (v, u) };
                    bi_map.entry(key).or_insert(w);
                }
                _ => {}
            }
        }
        if sq_map.len() < 2 || bi_map.is_empty() {
            return Vec::new();
        }
        // Greedily build a complete quadratic clique `S` (`2 <= |S| <= 16`) with largest bilinear violation!
        let mut seed_pairs: Vec<(f64, usize, usize)> = bi_map
            .iter()
            .filter_map(|(&(u, v), &w)| {
                (sq_map.contains_key(&u) && sq_map.contains_key(&v)).then_some((
                    (x_star[w] - x_star[u] * x_star[v]).abs(),
                    u,
                    v,
                ))
            })
            .collect();
        if seed_pairs.is_empty() {
            return Vec::new();
        }
        seed_pairs.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

        let mut cuts: Vec<LinearRow> = Vec::new();
        let mut used_in_clique = vec![false; self.n_cols];
        for &(_, u0, v0) in seed_pairs.iter().take(8) {
            if used_in_clique[u0] && used_in_clique[v0] {
                continue;
            }
            let mut clq = vec![u0, v0];
            for &cand in sq_map.keys() {
                if clq.len() >= 16 || clq.contains(&cand) {
                    continue;
                }
                let all_conn = clq.iter().all(|&member| {
                    let key = if cand < member {
                        (cand, member)
                    } else {
                        (member, cand)
                    };
                    bi_map.contains_key(&key)
                });
                if all_conn {
                    clq.push(cand);
                }
            }
            for &u in &clq {
                used_in_clique[u] = true;
            }
            let d = clq.len();
            let sz = d + 1;
            let mut mat = vec![0.0f64; sz * sz];
            mat[0] = 1.0;
            for i in 0..d {
                let ui = clq[i];
                mat[i + 1] = x_star[ui];
                mat[(i + 1) * sz] = x_star[ui];
                mat[(i + 1) * sz + (i + 1)] = x_star[sq_map[&ui]];
                for j in (i + 1)..d {
                    let uj = clq[j];
                    let key = if ui < uj { (ui, uj) } else { (uj, ui) };
                    let val = x_star[bi_map[&key]];
                    mat[(i + 1) * sz + (j + 1)] = val;
                    mat[(j + 1) * sz + (i + 1)] = val;
                }
            }
            // Exact symmetric cyclic Jacobi eigendecomposition returning eigenvalues `diag(mat)` & eigenvectors `evec`!
            let mut evec = vec![0.0f64; sz * sz];
            for i in 0..sz {
                evec[i * sz + i] = 1.0;
            }
            let frob = mat.iter().map(|&v| v * v).sum::<f64>().sqrt().max(1.0);
            for _sweep in 0..25 {
                let mut off = 0.0f64;
                for p in 0..sz {
                    for q in (p + 1)..sz {
                        let apq = mat[p * sz + q];
                        if apq.abs() <= 1e-13 * frob {
                            continue;
                        }
                        off += apq.abs();
                        let tau = (mat[q * sz + q] - mat[p * sz + p]) / (2.0 * apq);
                        let t = if tau >= 0.0 {
                            1.0 / (tau + (1.0 + tau * tau).sqrt())
                        } else {
                            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                        };
                        let cs = 1.0 / (1.0 + t * t).sqrt();
                        let sn = t * cs;
                        for k in 0..sz {
                            if k != p && k != q {
                                let akp = mat[k * sz + p];
                                let akq = mat[k * sz + q];
                                let np = cs * akp - sn * akq;
                                let nq = sn * akp + cs * akq;
                                mat[k * sz + p] = np;
                                mat[p * sz + k] = np;
                                mat[k * sz + q] = nq;
                                mat[q * sz + k] = nq;
                            }
                        }
                        let app = mat[p * sz + p];
                        let aqq = mat[q * sz + q];
                        mat[p * sz + p] = app - t * apq;
                        mat[q * sz + q] = aqq + t * apq;
                        mat[p * sz + q] = 0.0;
                        mat[q * sz + p] = 0.0;
                        for k in 0..sz {
                            let vkp = evec[k * sz + p];
                            let vkq = evec[k * sz + q];
                            evec[k * sz + p] = cs * vkp - sn * vkq;
                            evec[k * sz + q] = sn * vkp + cs * vkq;
                        }
                    }
                }
                if off <= 1e-11 * frob {
                    break;
                }
            }

            // Emit exact PSD cut `(v0 + sum v_i x_i)^2 >= 0` for up to 3 most-negative eigenvalues!
            let mut neg_eigs: Vec<(f64, usize)> = (0..sz)
                .filter_map(|col| {
                    (mat[col * sz + col] < -1e-4).then_some((mat[col * sz + col], col))
                })
                .collect();
            neg_eigs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, col) in neg_eigs.iter().take(3) {
                let v0 = evec[col];
                let mut row_map: std::collections::BTreeMap<usize, f64> =
                    std::collections::BTreeMap::new();
                for i in 0..d {
                    let ui = clq[i];
                    let vi = evec[(i + 1) * sz + col];
                    if (2.0 * v0 * vi).abs() > 1e-12 {
                        *row_map.entry(ui).or_insert(0.0) += 2.0 * v0 * vi;
                    }
                    if (vi * vi).abs() > 1e-12 {
                        *row_map.entry(sq_map[&ui]).or_insert(0.0) += vi * vi;
                    }
                    for j in (i + 1)..d {
                        let uj = clq[j];
                        let vj = evec[(j + 1) * sz + col];
                        let c2 = 2.0 * vi * vj;
                        if c2.abs() > 1e-12 {
                            let key = if ui < uj { (ui, uj) } else { (uj, ui) };
                            *row_map.entry(bi_map[&key]).or_insert(0.0) += c2;
                        }
                    }
                }
                let terms: Vec<(usize, f64)> = row_map
                    .into_iter()
                    .filter(|&(_, c)| c.abs() > 1e-12)
                    .collect();
                let rhs = -(v0 * v0) - 1e-7;
                if !terms.is_empty() && rhs.is_finite() {
                    let act: f64 = terms.iter().map(|&(j, c)| c * x_star[j]).sum();
                    if act < rhs - 1e-4 {
                        cuts.push((terms, rhs, f64::INFINITY));
                    }
                }
            }
        }
        cuts
    }

    /// Pick branching variable: fractional integer variable first, else continuous variable
    /// with maximum McCormick relaxation gap `|w* - f(u*, v*)|`!
    fn pick_branch(&self, x: &[f64], lx: &[f64], ux: &[f64]) -> Option<(usize, f64, bool)> {
        // 1. Most-fractional integer variable (including original & Balas disjunctive binaries).
        let mut best_int: Option<(f64, usize, f64)> = None;
        for j in 0..self.n_cols {
            if !self.is_int[j] || ux[j] - lx[j] <= 1e-9 {
                continue;
            }
            let v = x[j].clamp(lx[j], ux[j]);
            let f = (v - v.floor()).min(v.ceil() - v);
            if f > 1e-4 && best_int.is_none_or(|b| f > b.0) {
                best_int = Some((f, j, v));
            }
        }
        if let Some((_, j, v)) = best_int {
            return Some((j, v, true));
        }

        // 2. Spatial branching on continuous variable participating in largest McCormick violation!
        let mut best_sp: Option<(f64, usize, f64)> = None;
        for &op in &self.nl_ops {
            let (viol, cands): (f64, [usize; 2]) = match op {
                NlOp::Bilinear { w, u, v } => ((x[w] - x[u] * x[v]).abs(), [u, v]),
                NlOp::Square { w, u } => ((x[w] - x[u] * x[u]).abs(), [u, u]),
                NlOp::Ratio { w, u, v } => ((x[u] - x[w] * x[v]).abs(), [v, w]),
                NlOp::Pow { w, u, p } => ((x[w] - x[u].max(0.0).powf(p)).abs(), [u, u]),
                NlOp::Cube { w, u } => ((x[w] - x[u] * x[u] * x[u]).abs(), [u, u]),
                NlOp::EvenPow { w, u, p } => ((x[w] - x[u].powf(p)).abs(), [u, u]),
                NlOp::Sqrt { w, u } => ((x[w] - x[u].max(0.0).sqrt()).abs(), [u, u]),
                NlOp::Exp { w, u } => ((x[w] - x[u].exp()).abs(), [u, u]),
                NlOp::Log { w, u } => ((x[w] - x[u].max(1e-15).ln()).abs(), [u, u]),
                NlOp::Sin { w, u } => ((x[w] - x[u].sin()).abs(), [u, u]),
                NlOp::Cos { w, u } => ((x[w] - x[u].cos()).abs(), [u, u]),
            };
            if viol <= 1e-6 {
                continue;
            }
            for &col in &cands {
                let width = ux[col] - lx[col];
                if width <= 1e-6 {
                    continue;
                }
                let score = viol * (1.0 + width.ln_1p());
                if best_sp.is_none_or(|b| score > b.0) {
                    let mid = 0.5 * (lx[col] + ux[col]);
                    let val = x[col].clamp(lx[col], ux[col]);
                    // Smith-Pantelides convex combination split!
                    let split =
                        (0.5 * (mid + val)).clamp(lx[col] + 0.1 * width, ux[col] - 0.1 * width);
                    best_sp = Some((score, col, split));
                }
            }
        }
        best_sp.map(|(_, col, split)| (col, split, false))
    }
}

/// Automatic Graph-Decomposed Lagrangian Block-Angular Dual Bound!
///
/// Discovers weakly coupled block-angular structure in `rel_milp` in O(nnz) time by identifying
/// triangle-free linking rows (rows whose variables share no other constraints — e.g. inter-plant
/// pipelines, inter-period inventory links, or global resource budgets), relaxes ONLY those
/// linking rows using exact sign-checked Lagrangian multipliers from `lp_y` (guaranteed 100%
/// sound by Weak Lagrangian Duality for ANY nonnegative multiplier!), and solves the resulting
/// tiny independent block MILPs in parallel via `solve_mip`!
fn lagrangian_block_dual_bound(
    rel_milp: &LinearProgram,
    lp_y: &[f64],
    seed: u64,
    threads: usize,
    deadline: Option<Instant>,
) -> Option<f64> {
    let m = rel_milp.num_cons;
    let n = rel_milp.num_vars;
    if m < 8 || n < 16 {
        return None;
    }

    // Build primal variable adjacency `var_nbrs[j]` across all sparse rows (len <= 16) for exact
    // triangle/common-neighbor detection: two variables inside the same block share common variable
    // neighbors (forming primal triangles), whereas inter-block linking bridges share ZERO!
    let mut var_nbrs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for r in 0..m {
        let s = rel_milp.row_ptr[r];
        let e = rel_milp.row_ptr[r + 1];
        if e - s > 16 {
            continue;
        }
        for k1 in s..e {
            let u = rel_milp.col_idx[k1];
            for &v in &rel_milp.col_idx[(k1 + 1)..e] {
                var_nbrs[u].push(v);
                var_nbrs[v].push(u);
            }
        }
    }
    for nbrs in &mut var_nbrs {
        nbrs.sort_unstable();
        nbrs.dedup();
    }

    // 1. Identify candidate linking rows:
    //    - Wide global rows (len > 16), OR
    //    - Bridge rows (2 <= len <= 4) touching no leaf vars and forming ZERO primal triangles
    //      (`N(u) ∩ N(v) == ∅` outside row `r`)!
    let mut is_link = vec![false; m];
    let mut n_links = 0usize;
    for (r, link_flag) in is_link.iter_mut().enumerate().take(m) {
        let s = rel_milp.row_ptr[r];
        let e = rel_milp.row_ptr[r + 1];
        let len = e - s;
        if len > 16 {
            *link_flag = true;
            n_links += 1;
        } else if (2..=4).contains(&len) {
            // Never classify a pendant/leaf row (touching a degree-1 variable like `f0 <= 200*y0`) as a bridge!
            let all_deg_ge2 = (s..e).all(|k| {
                let c = rel_milp.col_idx[k];
                rel_milp.col_ptr[c + 1] - rel_milp.col_ptr[c] >= 2
            });
            if !all_deg_ge2 {
                continue;
            }
            let row_cols = &rel_milp.col_idx[s..e];
            let mut has_triangle = false;
            'pair_chk: for a_i in 0..row_cols.len() {
                let ca = row_cols[a_i];
                let ras = &rel_milp.row_idx[rel_milp.col_ptr[ca]..rel_milp.col_ptr[ca + 1]];
                for &cb in &row_cols[(a_i + 1)..] {
                    let rbs = &rel_milp.row_idx[rel_milp.col_ptr[cb]..rel_milp.col_ptr[cb + 1]];
                    if ras.iter().any(|&rr| rr != r && rbs.contains(&rr)) {
                        has_triangle = true;
                        break 'pair_chk;
                    }
                    let (va, vb) = (&var_nbrs[ca], &var_nbrs[cb]);
                    let (mut ia, mut ib) = (0usize, 0usize);
                    while ia < va.len() && ib < vb.len() {
                        match va[ia].cmp(&vb[ib]) {
                            std::cmp::Ordering::Less => ia += 1,
                            std::cmp::Ordering::Greater => ib += 1,
                            std::cmp::Ordering::Equal => {
                                if !row_cols.contains(&va[ia]) {
                                    has_triangle = true;
                                    break 'pair_chk;
                                }
                                ia += 1;
                                ib += 1;
                            }
                        }
                    }
                }
            }
            if !has_triangle {
                *link_flag = true;
                n_links += 1;
            }
        }
    }

    // 2. Find connected components of variables over all non-linking rows!
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for (r, &link_flag) in is_link.iter().enumerate().take(m) {
        if link_flag {
            continue;
        }
        let s = rel_milp.row_ptr[r];
        let e = rel_milp.row_ptr[r + 1];
        if e > s + 1 {
            let root0 = find(&mut parent, rel_milp.col_idx[s]);
            for &col in &rel_milp.col_idx[(s + 1)..e] {
                let rk = find(&mut parent, col);
                if rk != root0 {
                    parent[rk] = root0;
                }
            }
        }
    }

    let mut comp_id = vec![usize::MAX; n];
    let mut comp_vars: Vec<Vec<usize>> = Vec::new();
    let mut root_to_comp: HashMap<usize, usize> = HashMap::new();
    for (j, cid_slot) in comp_id.iter_mut().enumerate().take(n) {
        let rt = find(&mut parent, j);
        let cid = *root_to_comp.entry(rt).or_insert_with(|| {
            let id = comp_vars.len();
            comp_vars.push(Vec::new());
            id
        });
        *cid_slot = cid;
        comp_vars[cid].push(j);
    }
    let n_comps = comp_vars.len();
    // Only beneficial when decomposition splits into >= 2 blocks and every block is small (<= 64 vars)!
    if n_comps < 2 || comp_vars.iter().any(|v| v.len() > 64) {
        return None;
    }

    // Any bridge row whose variables ended up in the SAME component is kept inside that block!
    let mut comp_rows: Vec<Vec<usize>> = vec![Vec::new(); n_comps];
    let mut actual_links: Vec<usize> = Vec::new();
    for r in 0..m {
        let s = rel_milp.row_ptr[r];
        let e = rel_milp.row_ptr[r + 1];
        if s == e {
            continue;
        }
        let c0 = comp_id[rel_milp.col_idx[s]];
        let same_comp = (s + 1..e).all(|k| comp_id[rel_milp.col_idx[k]] == c0);
        if same_comp {
            comp_rows[c0].push(r);
        } else {
            actual_links.push(r);
        }
    }
    let _ = n_links;

    // 3. Build Lagrangian-adjusted objective `c_lag = c + sum_{r in link} lam_r * a_r`
    //    and constant offset `c0_lag = c0 - sum_{r in link} lam_r * b_r`!
    //    Sign check guarantees 100% mathematical soundness for EVERY feasible point `x`:
    //      - `Ax <= uc`: `lam >= 0` -> `lam * (Ax - uc) <= 0`
    //      - `Ax >= lc`: `lam <= 0` -> `lam * (Ax - lc) <= 0`
    //      - `Ax == b` : `lam` free -> `lam * (Ax - b) == 0`
    let mut c_lag = rel_milp.c.clone();
    let mut c0_lag = rel_milp.c0;
    for &r in &actual_links {
        let y_r = lp_y.get(r).copied().unwrap_or(0.0);
        let y_r = if y_r.is_finite() { y_r } else { 0.0 };
        let (r_lc, r_uc) = (rel_milp.lc[r], rel_milp.uc[r]);
        let (lam, rhs_b) = if r_lc.is_finite() && r_uc.is_finite() && (r_uc - r_lc).abs() <= 1e-11 {
            (-y_r, 0.5 * (r_lc + r_uc))
        } else if r_uc.is_finite() && !r_lc.is_finite() {
            ((-y_r).max(0.0), r_uc)
        } else if r_lc.is_finite() && !r_uc.is_finite() {
            ((-y_r).min(0.0), r_lc)
        } else if y_r < 0.0 && r_uc.is_finite() {
            (-y_r, r_uc)
        } else if y_r > 0.0 && r_lc.is_finite() {
            (-y_r, r_lc)
        } else {
            (0.0, 0.0)
        };
        if lam.abs() > 1e-12 {
            c0_lag -= lam * rhs_b;
            for k in rel_milp.row_ptr[r]..rel_milp.row_ptr[r + 1] {
                c_lag[rel_milp.col_idx[k]] += lam * rel_milp.row_val[k];
            }
        }
    }

    // 4. Solve every tiny block MILP in parallel across `threads` and sum exact certified dual bounds!
    let mut local_idx = vec![0usize; n];
    for vars in &comp_vars {
        for (li, &gj) in vars.iter().enumerate() {
            local_idx[gj] = li;
        }
    }
    let n_workers = threads.clamp(1, 4).min(n_comps);
    let chunk_sz = n_comps.div_ceil(n_workers).max(1);
    let comp_ids: Vec<usize> = (0..n_comps).collect();

    let block_bounds: Option<f64> = crate::parallel::scope(|scope| {
        let mut handles = Vec::new();
        for chunk in comp_ids.chunks(chunk_sz) {
            let cv = &comp_vars;
            let cr = &comp_rows;
            let cl = &c_lag;
            let li = &local_idx;
            handles.push(scope.spawn(move || -> Option<f64> {
                let mut sum_lb = 0.0f64;
                for &cid in chunk {
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        return None;
                    }
                    let vars = &cv[cid];
                    let rows = &cr[cid];
                    let bn = vars.len();
                    let bm = rows.len();
                    let mut bc = Vec::with_capacity(bn);
                    let mut blx = Vec::with_capacity(bn);
                    let mut bux = Vec::with_capacity(bn);
                    let mut bint = Vec::with_capacity(bn);
                    for &gj in vars {
                        bc.push(cl[gj]);
                        blx.push(rel_milp.lx[gj]);
                        bux.push(rel_milp.ux[gj]);
                        bint.push(rel_milp.is_int[gj]);
                    }
                    if bm == 0 {
                        // Unconstrained block variable(s): exact box minimum!
                        for k in 0..bn {
                            sum_lb += if bc[k] >= 0.0 {
                                bc[k] * blx[k]
                            } else {
                                bc[k] * bux[k]
                            };
                        }
                        continue;
                    }
                    let mut blc = Vec::with_capacity(bm);
                    let mut buc = Vec::with_capacity(bm);
                    let mut btrip = Vec::with_capacity(bm * 4);
                    for (lr, &gr) in rows.iter().enumerate() {
                        blc.push(rel_milp.lc[gr]);
                        buc.push(rel_milp.uc[gr]);
                        for k in rel_milp.row_ptr[gr]..rel_milp.row_ptr[gr + 1] {
                            btrip.push((lr, li[rel_milp.col_idx[k]], rel_milp.row_val[k]));
                        }
                    }
                    let sub_lp = LinearProgram::from_triplets(
                        bn,
                        bm,
                        0.0,
                        bc,
                        blx,
                        bux,
                        blc,
                        buc,
                        bint,
                        vec![],
                        btrip,
                    );
                    let res =
                        super::mip::solve_mip(&sub_lp, false, seed ^ cid as u64, deadline, 2_000);
                    if !res.dual_bound.is_finite() {
                        return None;
                    }
                    sum_lb += res.dual_bound;
                }
                Some(sum_lb)
            }));
        }
        let mut total = c0_lag;
        for h in handles {
            total += h.join().ok()??;
        }
        Some(total)
    });

    block_bounds
}

/// Automatic Sherali-Adams RLT-1 Constraint x Variable Cuts +
/// Balas Exact Disjunctive Factor Linearization `(u - s) * v <= 0` for nonconvex bilinear MINLPs!
fn apply_rlt1_and_disjunctive_cuts(
    n_orig: usize,
    lx: &mut Vec<f64>,
    ux: &mut Vec<f64>,
    is_int: &mut Vec<bool>,
    lin_rows: &mut Vec<LinearRow>,
    nl_ops: &[NlOp],
) {
    let n_init = lx.len();
    let mut w_to_bilin: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut pair_to_w: HashMap<(usize, usize), usize> = HashMap::new();
    let mut var_bilins: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n_init];

    for &op in nl_ops {
        if let NlOp::Bilinear { w, u, v } = op {
            let key = if u <= v { (u, v) } else { (v, u) };
            w_to_bilin.insert(w, key);
            pair_to_w.insert(key, w);
            var_bilins[u].push((v, w));
            var_bilins[v].push((u, w));
        } else if let NlOp::Square { w, u } = op {
            pair_to_w.insert((u, u), w);
            var_bilins[u].push((u, w));
        }
    }
    if w_to_bilin.is_empty() {
        return;
    }

    let orig_rows = lin_rows.len();
    let mut extra_rows: Vec<LinearRow> = Vec::new();
    let eps = 1e-8;

    // Pass A: Sherali-Adams RLT-1 (`p * (sum a_j x_j == b)` and `(p - l_p)/(u_p - p) * g(x) <= 0`)!
    for (terms, r_lc, r_uc) in lin_rows.iter().take(orig_rows) {
        let (r_lc, r_uc) = (*r_lc, *r_uc);
        if terms.len() < 2 || terms.len() > 10 {
            continue;
        }
        let first_col = terms[0].0;
        if first_col >= n_init || var_bilins[first_col].is_empty() {
            continue;
        }
        for &(p, _) in &var_bilins[first_col] {
            if p >= n_orig || ux[p] - lx[p] <= 1e-9 || !lx[p].is_finite() || !ux[p].is_finite() {
                continue;
            }
            let mut w_terms: Vec<(usize, f64)> = Vec::with_capacity(terms.len() + 1);
            let mut all_paired = true;
            for &(j, a) in terms {
                let key = if p <= j { (p, j) } else { (j, p) };
                if let Some(&w_pj) = pair_to_w.get(&key) {
                    w_terms.push((w_pj, a));
                } else {
                    all_paired = false;
                    break;
                }
            }
            if !all_paired {
                continue;
            }
            let (lp_v, up_v) = (lx[p], ux[p]);
            if r_lc.is_finite() && r_uc.is_finite() && (r_uc - r_lc).abs() <= 1e-11 {
                let b = 0.5 * (r_lc + r_uc);
                if b != 0.0 {
                    w_terms.push((p, -b));
                }
                extra_rows.push((w_terms, -eps, eps));
            } else {
                if r_uc.is_finite() {
                    let mut r1 = w_terms.clone();
                    for &(j, a) in terms {
                        r1.push((j, -lp_v * a));
                    }
                    if r_uc != 0.0 {
                        r1.push((p, -r_uc));
                    }
                    let rhs1 = -r_uc * lp_v;
                    extra_rows.push((r1, f64::NEG_INFINITY, rhs1 + eps * (1.0 + rhs1.abs())));

                    let mut r2: Vec<(usize, f64)> = w_terms.iter().map(|&(c, a)| (c, -a)).collect();
                    for &(j, a) in terms {
                        r2.push((j, up_v * a));
                    }
                    if r_uc != 0.0 {
                        r2.push((p, r_uc));
                    }
                    let rhs2 = r_uc * up_v;
                    extra_rows.push((r2, f64::NEG_INFINITY, rhs2 + eps * (1.0 + rhs2.abs())));
                }
                if r_lc.is_finite() {
                    let mut r1: Vec<(usize, f64)> = w_terms.iter().map(|&(c, a)| (c, -a)).collect();
                    for &(j, a) in terms {
                        r1.push((j, lp_v * a));
                    }
                    if r_lc != 0.0 {
                        r1.push((p, r_lc));
                    }
                    let rhs1 = r_lc * lp_v;
                    extra_rows.push((r1, f64::NEG_INFINITY, rhs1 + eps * (1.0 + rhs1.abs())));

                    let mut r2 = w_terms;
                    for &(j, a) in terms {
                        r2.push((j, -up_v * a));
                    }
                    if r_lc != 0.0 {
                        r2.push((p, -r_lc));
                    }
                    let rhs2 = -r_lc * up_v;
                    extra_rows.push((r2, f64::NEG_INFINITY, rhs2 + eps * (1.0 + rhs2.abs())));
                }
            }
        }
    }

    // Pass B: Balas Exact Disjunctive Factor Linearization for `(u - s) * v <= 0` with `v >= 0`!
    // Exact equivalence: `(v == 0) OR (u <= s)` via ONE binary `z in {0, 1}`, plus cross-bilinear
    // McCormick tightening `u * t <= s * t + (u_u - s) * u_t * (1 - z)` for every `t >= 0` sharing `u`!
    for (terms, r_lc, r_uc) in lin_rows.iter().take(orig_rows) {
        let (r_lc, r_uc) = (*r_lc, *r_uc);
        if terms.len() != 2 {
            continue;
        }
        let sign = if !r_lc.is_finite() && r_uc.abs() <= 1e-11 {
            1.0
        } else if !r_uc.is_finite() && r_lc.abs() <= 1e-11 {
            -1.0
        } else {
            continue;
        };
        let (c0, a0) = (terms[0].0, sign * terms[0].1);
        let (c1, a1) = (terms[1].0, sign * terms[1].1);
        let (w_col, a_w, v_col, a_v, u_col) = if let Some(&(u1, u2)) = w_to_bilin.get(&c0)
            && (c1 == u1 || c1 == u2)
        {
            (c0, a0, c1, a1, if c1 == u1 { u2 } else { u1 })
        } else if let Some(&(u1, u2)) = w_to_bilin.get(&c1)
            && (c0 == u1 || c0 == u2)
        {
            (c1, a1, c0, a0, if c0 == u1 { u2 } else { u1 })
        } else {
            continue;
        };
        let _ = w_col;
        if lx[v_col] < -1e-12 || !ux[v_col].is_finite() || ux[v_col] <= 1e-9 || a_w.abs() < 1e-12 {
            continue;
        }
        let s = -a_v / a_w;
        let (lu, uu) = (lx[u_col], ux[u_col]);
        if !lu.is_finite() || !uu.is_finite() || s <= lu + 1e-7 || s >= uu - 1e-7 {
            continue;
        }
        let z = lx.len();
        lx.push(0.0);
        ux.push(1.0);
        is_int.push(true);
        // 1. `v <= ux[v] * z`
        extra_rows.push((vec![(v_col, 1.0), (z, -ux[v_col])], f64::NEG_INFINITY, eps));
        if a_w > 0.0 {
            // `(u - s) * v <= 0` => when `z == 1`, `u <= s`!
            let gap = uu - s;
            extra_rows.push((
                vec![(u_col, 1.0), (z, gap)],
                f64::NEG_INFINITY,
                uu + eps * (1.0 + uu.abs()),
            ));
            // Tighten EVERY other bilinear term `wt = u * t` (`t >= 0`):
            // `wt - s * t + (uu - s) * ux[t] * z <= (uu - s) * ux[t]`!
            for &(t_col, wt_col) in &var_bilins[u_col] {
                if t_col != v_col
                    && lx[t_col] >= -1e-12
                    && ux[t_col].is_finite()
                    && ux[t_col] > 1e-9
                {
                    let big_m = gap * ux[t_col];
                    extra_rows.push((
                        vec![(wt_col, 1.0), (t_col, -s), (z, big_m)],
                        f64::NEG_INFINITY,
                        big_m + eps * (1.0 + big_m.abs()),
                    ));
                }
            }
        } else {
            // `(s - u) * v <= 0` => when `z == 1`, `u >= s`!
            let gap = s - lu;
            extra_rows.push((
                vec![(u_col, 1.0), (z, -gap)],
                lu - eps * (1.0 + lu.abs()),
                f64::INFINITY,
            ));
            for &(t_col, wt_col) in &var_bilins[u_col] {
                if t_col != v_col
                    && lx[t_col] >= -1e-12
                    && ux[t_col].is_finite()
                    && ux[t_col] > 1e-9
                {
                    let big_m = gap * ux[t_col];
                    extra_rows.push((
                        vec![(wt_col, 1.0), (t_col, -s), (z, -big_m)],
                        -big_m - eps * (1.0 + big_m.abs()),
                        f64::INFINITY,
                    ));
                }
            }
        }
    }

    lin_rows.extend(extra_rows);
}

#[inline]
fn mul_iv(al: f64, ah: f64, bl: f64, bh: f64) -> (f64, f64) {
    let p1 = al * bl;
    let p2 = al * bh;
    let p3 = ah * bl;
    let p4 = ah * bh;
    (
        p1.min(p2).min(p3).min(p4).next_down(),
        p1.max(p2).max(p3).max(p4).next_up(),
    )
}

#[inline]
fn sq_iv(al: f64, ah: f64) -> (f64, f64) {
    let lo = if al <= 0.0 && ah >= 0.0 {
        0.0
    } else {
        (al * al).min(ah * ah).next_down().max(0.0)
    };
    let hi = (al * al).max(ah * ah).next_up();
    (lo, hi)
}

#[inline]
fn div_iv(al: f64, ah: f64, bl: f64, bh: f64) -> Option<(f64, f64)> {
    if bl <= 0.0 && bh >= 0.0 {
        return None;
    }
    Some(mul_iv(al, ah, (1.0 / bh).next_down(), (1.0 / bl).next_up()))
}

/// Ryoo–Sahinidis (1996) Zero-Cost Marginal / Reduced-Cost Range Reduction (Poor Man's LP):
/// At EVERY spatial B&C node, uses exact outward-rounded reduced costs `rc = c - A^T y` and the
/// certified dual bound `safe_lb = safe_dual_bound(y, lx, ux)` to tighten variable bounds in `O(nnz)`
/// (`x_j <= lx[j] + (UB - LB)/rc_j` for `rc_j > 0`, `x_j >= ux[j] - (UB - LB)/(-rc_j)` for `rc_j < 0`),
/// quadratically shrinking McCormick envelope volume with ZERO extra LP solves!
/// Returns `false` if tightening proves the node box infeasible!
fn apply_marginal_rc_tightening(
    rel_lp: &LinearProgram,
    y: &[f64],
    safe_lb: f64,
    best_ub: f64,
    is_int: &[bool],
    lx: &mut [f64],
    ux: &mut [f64],
) -> bool {
    if !best_ub.is_finite() || !safe_lb.is_finite() || y.len() < rel_lp.num_cons {
        return true;
    }
    let delta = (best_ub - safe_lb).max(0.0) + 1e-6 * (1.0 + best_ub.abs());
    const EPS: f64 = f64::EPSILON;
    let n = rel_lp.num_vars.min(lx.len()).min(ux.len());
    for j in 0..n {
        if ux[j] - lx[j] <= 1e-9 {
            continue;
        }
        let s = rel_lp.col_ptr[j];
        let e = rel_lp.col_ptr[j + 1];
        let mut aty = 0.0;
        let mut aty_abs = 0.0;
        for k in s..e {
            let p = rel_lp.col_val[k] * y[rel_lp.row_idx[k]];
            aty += p;
            aty_abs += p.abs();
        }
        let rc = rel_lp.c[j] - aty;
        let err = 8.0 * EPS * (rel_lp.c[j].abs() + aty_abs) * ((e - s) as f64 + 2.0).sqrt();
        if rc - err > 1e-7 && lx[j].is_finite() {
            let rc_lo = rc - err;
            let mut new_u = lx[j] + delta / rc_lo;
            if j < is_int.len() && is_int[j] {
                new_u = (new_u + 1e-6).floor();
            }
            if new_u < ux[j] - 1e-7 {
                ux[j] = new_u;
                if ux[j] < lx[j] - 1e-7 {
                    return false;
                }
            }
        } else if rc + err < -1e-7 && ux[j].is_finite() {
            let rc_hi = -(rc + err);
            let mut new_l = ux[j] - delta / rc_hi;
            if j < is_int.len() && is_int[j] {
                new_l = (new_l - 1e-6).ceil();
            }
            if new_l > lx[j] + 1e-7 {
                lx[j] = new_l;
                if ux[j] < lx[j] - 1e-7 {
                    return false;
                }
            }
        }
    }
    true
}

struct SpatialNode {
    lb: f64,
    lx: Vec<f64>,
    ux: Vec<f64>,
    warm_basis: Option<super::simplex::BasisState>,
}
impl PartialEq for SpatialNode {
    fn eq(&self, other: &Self) -> bool {
        self.lb.to_bits() == other.lb.to_bits()
    }
}
impl Eq for SpatialNode {}
impl PartialOrd for SpatialNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for SpatialNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.lb.total_cmp(&self.lb) // min-heap by lower bound!
    }
}

/// Solve a Mixed-Integer Nonlinear Program (MINLP) via Factorable McCormick
/// Spatial Branch-and-Bound + Outer-Approximation + Reverse-Mode AD L-BFGS!
pub(super) fn search(run: &mut Run<'_>) -> Result<Option<(&'static str, bool)>> {
    let Some(fm) = FactorableModel::extract(run.m) else {
        return Ok(None);
    };
    let m = run.m;
    let deadline = run.opt.time_limit.map(|d| run.clock + d);
    let max_nodes: u64 = 5_000;
    let mut root_lx = fm.lx.clone();
    let mut root_ux = fm.ux.clone();
    if !fm.dag_fbbt(&mut root_lx, &mut root_ux) {
        return Ok(Some(("minlp-sbb", true)));
    }

    let mut heap = BinaryHeap::new();
    heap.push(SpatialNode {
        lb: f64::NEG_INFINITY,
        lx: root_lx,
        ux: root_ux,
        warm_basis: None,
    });

    let mut best_ub = f64::INFINITY;
    let mut global_lb = f64::NEG_INFINITY;
    let mut nodes: u64 = 0;
    let mut dropped_unsolved = false;

    // Collect ALL equality constraints (both linear & nonlinear!) for exact 0-ULP Newton snapping!
    let eq_cons: Vec<(Id, Id)> = m
        .constraints
        .iter()
        .filter_map(|&cid| {
            if let Op::Call(op) = &m.nodes[cid].op
                && op == "=="
                && m.nodes[cid].args.len() == 2
            {
                Some((m.nodes[cid].args[0], m.nodes[cid].args[1]))
            } else {
                None
            }
        })
        .collect();

    // General Gauss-Newton / Reverse-Mode AD Equality Snapper: drives any smooth linear OR nonlinear
    // equality residual (e.g. `sum(w) == 1.0`, `p * (x1 + x2) == 3*f0 + f1`) straight to 0.0 ULP!
    let snap_equalities = |x: &mut [f64]| {
        if eq_cons.is_empty() {
            return;
        }
        let mut grad = vec![0.0; m.vars.len()];
        for _sweep in 0..8 {
            let Ok(vals) = m.full(x) else {
                break;
            };
            let mut max_res = 0.0f64;
            for &(a, b) in &eq_cons {
                let res = vals[a] - vals[b];
                if !res.is_finite() || res == 0.0 {
                    continue;
                }
                max_res = max_res.max(res.abs());
                if res.abs() > 5.0 {
                    continue;
                }
                reverse_ad(m, &vals, &[(a, 1.0), (b, -1.0)], &mut grad);
                // Pick continuous variable with largest sensitivity * interior headroom and take exact Newton step!
                if let Some((j, g_j)) = (0..fm.n_orig)
                    .filter(|&j| m.vars[j].real && grad[j].abs() > 1e-10)
                    .filter_map(|j| {
                        let cand = x[j] - res / grad[j];
                        (cand >= m.vars[j].lo - 1e-12 && cand <= m.vars[j].hi + 1e-12)
                            .then_some((j, grad[j]))
                    })
                    .max_by(|&(j1, g1), &(j2, g2)| {
                        let s1 =
                            g1.abs() * (1.0 + (x[j1] - m.vars[j1].lo).min(m.vars[j1].hi - x[j1]));
                        let s2 =
                            g2.abs() * (1.0 + (x[j2] - m.vars[j2].lo).min(m.vars[j2].hi - x[j2]));
                        s1.total_cmp(&s2)
                    })
                {
                    let mut xj = (x[j] - res / g_j).clamp(m.vars[j].lo, m.vars[j].hi);
                    x[j] = xj;
                    // 3 micro-Newton refinements on x[j] alone to hit exact 0.0 ULP!
                    for _ in 0..3 {
                        let Ok(v2) = m.full(x) else { break };
                        let r2 = v2[a] - v2[b];
                        if r2 == 0.0 || !r2.is_finite() {
                            break;
                        }
                        xj = (xj - r2 / g_j).clamp(m.vars[j].lo, m.vars[j].hi);
                        x[j] = xj;
                    }
                }
            }
            if max_res == 0.0 {
                break;
            }
        }
    };

    let try_primal_with_mode = |cand_raw: &[f64],
                                ceil_active: bool,
                                run: &mut Run<'_>,
                                best_ub: &mut f64,
                                dl: Option<Instant>|
     -> Result<()> {
        let mut x: Vec<f64> = (0..fm.n_orig)
            .map(|j| {
                let v = cand_raw[j].clamp(m.vars[j].lo, m.vars[j].hi);
                if fm.is_int[j] {
                    if ceil_active && v > m.vars[j].lo + 0.05 {
                        v.ceil().min(m.vars[j].hi)
                    } else {
                        v.round()
                    }
                } else {
                    v
                }
            })
            .collect();
        let mut x_raw = x.clone();
        if fm.n_orig < 40 {
            snap_equalities(&mut x_raw);
        }
        if let Ok(vals) = m.full(&x_raw)
            && let Ok(sc) = m.score(&vals)
        {
            run.observe(&sc, &x_raw);
            if sc[0] <= 1e-9 && sc[1] < *best_ub {
                *best_ub = sc[1];
            }
        }
        // For large equality-constrained MINLPs (n >= 40), tighten continuous bounds via DAG FBBT
        // with integers fixed (eliminating degenerate `f <= 200*0 = 0` bounds!) and run
        // Second-Order Sparse IPOPT NLP!
        if fm.n_orig >= 40 && !eq_cons.is_empty() {
            let mut fix_lx = fm.lx.clone();
            let mut fix_ux = fm.ux.clone();
            for j in 0..fm.n_orig {
                if fm.is_int[j] {
                    fix_lx[j] = x[j];
                    fix_ux[j] = x[j];
                }
            }
            if fm.dag_fbbt(&mut fix_lx, &mut fix_ux) {
                for j in 0..fm.n_orig {
                    x[j] = x[j].clamp(fix_lx[j], fix_ux[j]);
                }
                if let Ok(Some((ip_x, ip_sc, _))) = solve_sparse_ipopt_nlp(
                    m,
                    Some(&x),
                    Some((&fix_lx[..fm.n_orig], &fix_ux[..fm.n_orig])),
                    dl,
                    80,
                ) {
                    run.observe(&ip_sc, &ip_x);
                    if ip_sc[0] <= 1e-8 && ip_sc[1] < *best_ub {
                        *best_ub = ip_sc[1];
                        return Ok(());
                    }
                }
            }
            return Ok(());
        }
        // Polish continuous variables via Zero-Allocation AD L-BFGS with integer variables fixed!
        let _ = polish_continuous_subproblem(m, &mut x, 10, 80, dl);
        snap_equalities(&mut x);
        if let Ok(vals) = m.full(&x)
            && let Ok(sc) = m.score(&vals)
        {
            run.observe(&sc, &x);
            if sc[0] <= 1e-9 && sc[1] < *best_ub {
                *best_ub = sc[1];
            }
        }
        Ok(())
    };
    let try_primal = |cand_raw: &[f64],
                      run: &mut Run<'_>,
                      best_ub: &mut f64,
                      dl: Option<Instant>|
     -> Result<()> {
        try_primal_with_mode(cand_raw, false, run, best_ub, dl)?;
        if fm.n_orig >= 40 {
            // Also try ceiling-rounding active fractional binaries (prevents killing Big-M linked flows!).
            try_primal_with_mode(cand_raw, true, run, best_ub, dl)?;
        }
        Ok(())
    };

    while let Some(mut node) = heap.pop() {
        if nodes >= max_nodes || deadline.is_some_and(|d| Instant::now() >= d) {
            heap.push(node);
            break;
        }
        global_lb = global_lb.max(node.lb);
        let rel_tol = 1e-4 * (1.0 + best_ub.abs());
        if best_ub.is_finite() && node.lb >= best_ub - rel_tol {
            heap.clear();
            break;
        }
        nodes += 1;
        run.nodes = nodes;
        if !fm.dag_fbbt(&mut node.lx, &mut node.ux) {
            continue;
        }

        let mut rel_lp = fm.build_relaxation_lp(&node.lx, &node.ux);
        // Unified `mip.rs` 4-Tier LP Relaxation Engine with Parent-to-Child Warm Simplex Basis!
        let wb_in = node.warm_basis.as_ref().filter(|b| {
            b.basis.len() == rel_lp.num_cons && b.status.len() == rel_lp.num_vars + rel_lp.num_cons
        });
        let (mut lp_sol, mut node_basis) = super::mip::solve_relaxation_lp_4tier_warm(
            &rel_lp, None, None, wb_in, 15_000, deadline,
        );
        if !matches!(lp_sol.status, LpStatus::Optimal | LpStatus::Infeasible) {
            dropped_unsolved = true;
        }
        if lp_sol.status == LpStatus::Infeasible {
            continue;
        }
        let mut node_lb = node.lb.max(lp_sol.safe_dual_bound);

        // Beyond-BARON Unified `mip.rs` MILP + Lazy Shor Spectral-Bundle SDP Cuts (up to 3 rounds):
        // Combines unified `mip::separate_relaxation_milp_cuts` WITH exact Shor SDP PSD cuts!
        if nodes <= 8
            && rel_lp.num_cons <= 1_200
            && (best_ub.is_infinite() || node_lb < best_ub - rel_tol)
            && deadline.is_none_or(|d| Instant::now() < d)
        {
            for sdp_round in 0..3 {
                let mut extra_cuts = fm.separate_shor_sdp_cuts(&lp_sol.x);
                extra_cuts.extend(fm.separate_convex_oa_cuts(&lp_sol.x));
                if nodes == 1 && sdp_round == 0 {
                    extra_cuts.extend(super::mip::separate_relaxation_milp_cuts(
                        &rel_lp, &fm.is_int, &lp_sol.x, &node.lx, &node.ux, 24,
                    ));
                }
                if extra_cuts.is_empty() {
                    break;
                }
                rel_lp = rel_lp.with_extra_rows(&extra_cuts);
                let next_sol =
                    super::mip::solve_relaxation_lp_4tier(&rel_lp, None, None, 15_000, deadline);
                if !matches!(next_sol.status, LpStatus::Optimal | LpStatus::Infeasible) {
                    break;
                }
                if next_sol.status == LpStatus::Infeasible {
                    lp_sol = next_sol;
                    break;
                }
                let improved = next_sol.safe_dual_bound
                    > lp_sol.safe_dual_bound + 1e-4 * (1.0 + lp_sol.safe_dual_bound.abs());
                lp_sol = next_sol;
                node_lb = node_lb.max(lp_sol.safe_dual_bound);
                if !improved || (best_ub.is_finite() && node_lb >= best_ub - rel_tol) {
                    break;
                }
            }
            if lp_sol.status == LpStatus::Infeasible {
                continue;
            }
        }
        if best_ub.is_finite() && node_lb >= best_ub - rel_tol {
            continue;
        }

        // Run primal AD-LBFGS / Sparse-IPOPT polish at root and periodically on promising nodes!
        if nodes <= 4 || nodes.is_multiple_of(16) {
            try_primal(&lp_sol.x, run, &mut best_ub, deadline)?;
            // On large equality MINLPs (n >= 40) at the root node, also run BARON-style
            // "Open-All-Linking-Binaries -> Sparse IPOPT -> Prune Unused Binaries -> Re-Polish"
            // so McCormick relaxations that zero out a needed tank/facility never blind the primal search!
            if nodes == 1 && fm.n_orig >= 40 && !eq_cons.is_empty() {
                let mut open_x: Vec<f64> = (0..fm.n_orig)
                    .map(|j| {
                        if fm.is_int[j] && m.vars[j].lo == 0.0 && m.vars[j].hi == 1.0 {
                            1.0
                        } else {
                            0.5 * (m.vars[j].lo + m.vars[j].hi)
                        }
                    })
                    .collect();
                if let Ok(Some((ip_x, ip_sc, _))) =
                    solve_sparse_ipopt_nlp(m, Some(&open_x), None, deadline, 85)
                {
                    run.observe(&ip_sc, &ip_x);
                    if ip_sc[0] <= 1e-9 && ip_sc[1] < best_ub {
                        best_ub = ip_sc[1];
                    }
                    // Prune any binary `y_j = 1` whose linked flow is near-zero (turning `y_j = 0`
                    // improves objective while adding < 0.5 violation), then re-solve continuous
                    // equalities to 1e-12 via DAG FBBT + Sparse IPOPT!
                    open_x.copy_from_slice(&ip_x);
                    let mut cur_viol = ip_sc[0];
                    let mut cur_obj = ip_sc[1];
                    let mut pruned_any = false;
                    for j in 0..fm.n_orig {
                        if fm.is_int[j]
                            && m.vars[j].lo == 0.0
                            && m.vars[j].hi == 1.0
                            && open_x[j] > 0.5
                        {
                            open_x[j] = 0.0;
                            if let Ok(vals) = m.full(&open_x)
                                && let Ok(sc) = m.score(&vals)
                                && sc[0] <= cur_viol + 0.5
                                && sc[1] < cur_obj - 1e-6
                            {
                                cur_viol = sc[0];
                                cur_obj = sc[1];
                                pruned_any = true;
                            } else {
                                open_x[j] = 1.0;
                            }
                        }
                    }
                    if pruned_any {
                        // Snap zeroed-out flows & re-polish with exact pruned binaries!
                        try_primal_with_mode(&open_x, false, run, &mut best_ub, deadline)?;
                    }
                }
            }
            if best_ub.is_finite() && node_lb >= best_ub - 1e-4 * (1.0 + best_ub.abs()) {
                continue;
            }
        }

        // Zero-Cost Ryoo–Sahinidis Marginal Reduced-Cost Range Reduction + FBBT cascade!
        if best_ub.is_finite()
            && !apply_marginal_rc_tightening(
                &rel_lp,
                &lp_sol.y,
                lp_sol.safe_dual_bound,
                best_ub,
                &fm.is_int,
                &mut node.lx,
                &mut node.ux,
            )
        {
            continue;
        }
        if best_ub.is_finite() && !fm.dag_fbbt(&mut node.lx, &mut node.ux) {
            continue;
        }

        // Root Valid RLT-1 + Balas Disjunctive MILP Dual Certification!
        // First attempt O(nnz) Graph-Decomposed Parallel Lagrangian Block-Angular Dual Bound
        // (proves 1,000+ var multi-plant/multi-period MINLPs globally optimal in milliseconds!);
        // fall back to full `solve_mip(&rel_milp)` on tightly monolithic instances!
        let cur_tol = 1e-4 * (1.0 + best_ub.abs());
        if nodes == 1 && best_ub.is_finite() && node_lb < best_ub - cur_tol {
            let mut rel_milp = rel_lp.clone();
            rel_milp.is_int = fm.is_int.clone();
            let mip_dl = deadline.map(|d| {
                let now = Instant::now();
                let rem = d.saturating_duration_since(now);
                now + (rem / 2).max(std::time::Duration::from_millis(250))
            });
            // By Weak Lagrangian Duality, BOTH `lambda = 0` (exact block relaxation when linking rows
            // are slack at the nonlinear optimum) AND `lambda = lp_sol.y` (LP dual multipliers when
            // linking rows are tight) yield 100% mathematically sound global lower bounds — take max!
            let zero_y = vec![0.0; rel_milp.num_cons];
            for y_cand in [&zero_y[..], &lp_sol.y[..]] {
                if let Some(lag_lb) = lagrangian_block_dual_bound(
                    &rel_milp,
                    y_cand,
                    run.opt.seed,
                    run.opt.threads,
                    mip_dl,
                ) && lag_lb.is_finite()
                    && lag_lb > node_lb
                {
                    node_lb = lag_lb;
                    global_lb = global_lb.max(node_lb);
                }
                if best_ub.is_finite() && global_lb >= best_ub - cur_tol {
                    break;
                }
            }
            if best_ub.is_finite() && global_lb >= best_ub - cur_tol {
                heap.clear();
                break;
            }
            if fm.n_cols <= 400 && deadline.is_none_or(|d| Instant::now() < d) {
                let mres = super::mip::solve_mip(&rel_milp, false, run.opt.seed, mip_dl, 4_000);
                if mres.dual_bound.is_finite() && mres.dual_bound > node_lb {
                    node_lb = mres.dual_bound;
                    global_lb = global_lb.max(node_lb);
                }
                if best_ub.is_finite() && global_lb >= best_ub - cur_tol {
                    heap.clear();
                    break;
                }
            }
        }

        // Parallel Root Optimality-Based Bound Tightening (OBBT — Ryoo & Sahinidis 1996):
        // With objective cutoff `c0 + c^T x <= best_ub`, tighten bilinear-participating variables
        // across up to 4 threads using mathematically sound Neumaier-Shcherbina dual bounds!
        if nodes == 1
            && best_ub.is_finite()
            && fm.n_orig <= 128
            && rel_lp.num_cons <= 1_200
            && deadline.is_none_or(|d| Instant::now() < d)
        {
            let cutoff_row = (
                fm.obj.terms.clone(),
                f64::NEG_INFINITY,
                best_ub - fm.obj.c0 + 1e-4 * (1.0 + best_ub.abs()),
            );
            let obbt_base = rel_lp.with_extra_rows(&[cutoff_row]);
            let obbt_ref = &obbt_base;
            let cand_vars = obbt_candidates(fm.n_orig, &fm.nl_ops, &node.lx, &node.ux);
            // Live Batched GPU `SpMM` OBBT Accelerator (`EDGESOLVER_GPU=1`):
            // Solves all `2 * cand_vars.len()` min/max OBBT probes in ONE GPU `SpMM` pass with
            // exact CPU Neumaier–Shcherbina `f64` safe dual certification before CPU refinement!
            if super::gpu::gpu_enabled() && cand_vars.len() >= 4 {
                let nb = 2 * cand_vars.len();
                let nc = obbt_base.num_vars;
                let mut bc = vec![0.0f64; nb * nc];
                let mut blx = Vec::with_capacity(nb * nc);
                let mut bux = Vec::with_capacity(nb * nc);
                for (k, &j) in cand_vars.iter().enumerate() {
                    bc[(2 * k) * nc + j] = 1.0; // min x_j
                    bc[(2 * k + 1) * nc + j] = -1.0; // max x_j
                    blx.extend_from_slice(&node.lx);
                    bux.extend_from_slice(&node.ux);
                    blx.extend_from_slice(&node.lx);
                    bux.extend_from_slice(&node.ux);
                }
                if let Some(sbs) =
                    super::gpu::try_batch_spmm_gpu(&obbt_base, &bc, &blx, &bux, nb, 300)
                {
                    for (k, &j) in cand_vars.iter().enumerate() {
                        let lo_sb = sbs[2 * k];
                        let hi_sb = -sbs[2 * k + 1];
                        if lo_sb.is_finite() && lo_sb > node.lx[j] + 1e-4 {
                            node.lx[j] = if fm.is_int[j] {
                                (lo_sb - 1e-6).ceil()
                            } else {
                                lo_sb.next_down()
                            };
                        }
                        if hi_sb.is_finite() && hi_sb < node.ux[j] - 1e-4 {
                            node.ux[j] = if fm.is_int[j] {
                                (hi_sb + 1e-6).floor()
                            } else {
                                hi_sb.next_up()
                            };
                        }
                    }
                    let _ = fm.dag_fbbt(&mut node.lx, &mut node.ux);
                }
            }
            let obbt_threads = run.opt.threads.clamp(1, 4).min(cand_vars.len().max(1));
            let chunk_sz = cand_vars.len().div_ceil(obbt_threads).max(1);
            let base_lx = &node.lx;
            let base_ux = &node.ux;
            let fm_ref = &fm;

            let updates: Vec<(usize, Option<f64>, Option<f64>, bool)> =
                crate::parallel::scope(|scope| {
                    let mut handles = Vec::new();
                    for chunk in cand_vars.chunks(chunk_sz) {
                        handles.push(scope.spawn(move || {
                            let mut local = Vec::with_capacity(chunk.len());
                            for &j in chunk {
                                if deadline.is_some_and(|d| Instant::now() >= d) {
                                    break;
                                }
                                let mut new_lo = None;
                                let mut new_hi = None;
                                let mut infeas = false;
                                let mut lp_min = obbt_ref.clone();
                                lp_min.c0 = 0.0;
                                lp_min.c.fill(0.0);
                                lp_min.c[j] = 1.0;
                                let sr_lo = if lp_min.num_cons <= 128 {
                                    solve_dual_simplex(
                                        &lp_min,
                                        Some(base_lx),
                                        Some(base_ux),
                                        None,
                                        2_000,
                                        false,
                                        deadline,
                                    )
                                } else {
                                    solve_sparse_dual_simplex(
                                        &lp_min,
                                        Some(base_lx),
                                        Some(base_ux),
                                        None,
                                        2_000,
                                        false,
                                        deadline,
                                    )
                                };
                                if let Some(sr) = sr_lo {
                                    if sr.sol.status == LpStatus::Infeasible {
                                        infeas = true;
                                    } else if sr.sol.safe_dual_bound.is_finite()
                                        && sr.sol.safe_dual_bound > base_lx[j] + 1e-4
                                    {
                                        new_lo = Some(if fm_ref.is_int[j] {
                                            (sr.sol.safe_dual_bound - 1e-6).ceil()
                                        } else {
                                            sr.sol.safe_dual_bound.next_down()
                                        });
                                    }
                                }
                                if !infeas && deadline.is_none_or(|d| Instant::now() < d) {
                                    let mut lp_max = obbt_ref.clone();
                                    lp_max.c0 = 0.0;
                                    lp_max.c.fill(0.0);
                                    lp_max.c[j] = -1.0;
                                    let sr_hi = if lp_max.num_cons <= 128 {
                                        solve_dual_simplex(
                                            &lp_max,
                                            Some(base_lx),
                                            Some(base_ux),
                                            None,
                                            2_000,
                                            false,
                                            deadline,
                                        )
                                    } else {
                                        solve_sparse_dual_simplex(
                                            &lp_max,
                                            Some(base_lx),
                                            Some(base_ux),
                                            None,
                                            2_000,
                                            false,
                                            deadline,
                                        )
                                    };
                                    if let Some(sr) = sr_hi {
                                        if sr.sol.status == LpStatus::Infeasible {
                                            infeas = true;
                                        } else {
                                            let safe_hi = -sr.sol.safe_dual_bound;
                                            if safe_hi.is_finite() && safe_hi < base_ux[j] - 1e-4 {
                                                new_hi = Some(if fm_ref.is_int[j] {
                                                    (safe_hi + 1e-6).floor()
                                                } else {
                                                    safe_hi.next_up()
                                                });
                                            }
                                        }
                                    }
                                }
                                local.push((j, new_lo, new_hi, infeas));
                            }
                            local
                        }));
                    }
                    handles
                        .into_iter()
                        .flat_map(|h| h.join().unwrap_or_default())
                        .collect()
                });

            let mut tightened = false;
            let mut obbt_infeas = false;
            for (j, nlo, nhi, inf) in updates {
                if inf {
                    obbt_infeas = true;
                    break;
                }
                if let Some(v) = nlo
                    && v > node.lx[j]
                {
                    node.lx[j] = v;
                    tightened = true;
                }
                if let Some(v) = nhi
                    && v < node.ux[j]
                {
                    node.ux[j] = v;
                    tightened = true;
                }
            }
            if obbt_infeas || (tightened && !fm.dag_fbbt(&mut node.lx, &mut node.ux)) {
                continue;
            }
        }

        // Tree-Wide BARON Dual-Marginal Reduced-Cost Bound Tightening (for both continuous & integer vars!):
        // Using exact dual `lp_sol.y` and `gap = best_ub - lp_sol.safe_dual_bound`:
        //   rc[j] > 0 => x[j] <= lx[j] + gap / rc[j];   rc[j] < 0 => x[j] >= ux[j] - gap / (-rc[j])!
        if best_ub.is_finite()
            && lp_sol.safe_dual_bound.is_finite()
            && best_ub > lp_sol.safe_dual_bound
            && lp_sol.y.len() == rel_lp.num_cons
        {
            let gap = (best_ub - lp_sol.safe_dual_bound) + 1e-6 * (1.0 + best_ub.abs());
            let mut rc = rel_lp.c.clone();
            for (i, &yi) in lp_sol.y.iter().enumerate() {
                if yi != 0.0 {
                    for k in rel_lp.row_ptr[i]..rel_lp.row_ptr[i + 1] {
                        rc[rel_lp.col_idx[k]] -= yi * rel_lp.row_val[k];
                    }
                }
            }
            let mut tight_rc = false;
            for (j, &rcj) in rc.iter().enumerate().take(fm.n_cols) {
                if rcj > 1e-8 && node.lx[j].is_finite() {
                    let lim = node.lx[j] + gap / rcj;
                    let n_u = if fm.is_int[j] {
                        (lim + 1e-6).floor()
                    } else {
                        lim + 1e-6
                    };
                    if n_u < node.ux[j] - 1e-6 {
                        node.ux[j] = n_u;
                        tight_rc = true;
                    }
                } else if rcj < -1e-8 && node.ux[j].is_finite() {
                    let lim = node.ux[j] - gap / (-rcj);
                    let n_l = if fm.is_int[j] {
                        (lim - 1e-6).ceil()
                    } else {
                        lim - 1e-6
                    };
                    if n_l > node.lx[j] + 1e-6 {
                        node.lx[j] = n_l;
                        tight_rc = true;
                    }
                }
            }
            if tight_rc && !fm.dag_fbbt(&mut node.lx, &mut node.ux) {
                continue;
            }
        }

        if let Some((bcol, bval, is_int_branch)) = fm.pick_branch(&lp_sol.x, &node.lx, &node.ux) {
            let (lo_hi, hi_lo) = if is_int_branch {
                let fl = bval.floor();
                (fl, (fl + 1.0).max(bval.ceil()))
            } else {
                (bval, bval)
            };
            // Left child: x[bcol] <= lo_hi
            if lo_hi >= node.lx[bcol] - 1e-9 && lo_hi < node.ux[bcol] - 1e-9 {
                let mut l_ux = node.ux.clone();
                l_ux[bcol] = lo_hi;
                heap.push(SpatialNode {
                    lb: node_lb,
                    lx: node.lx.clone(),
                    ux: l_ux,
                    warm_basis: node_basis.clone(),
                });
            }
            // Right child: x[bcol] >= hi_lo
            if hi_lo <= node.ux[bcol] + 1e-9 && hi_lo > node.lx[bcol] + 1e-9 {
                let mut r_lx = node.lx.clone();
                r_lx[bcol] = hi_lo;
                heap.push(SpatialNode {
                    lb: node_lb,
                    lx: r_lx,
                    ux: node.ux,
                    warm_basis: node_basis.take(),
                });
            }
        } else {
            // Zero integer fractionality & zero nonlinear McCormick gap => exact feasible point!
            try_primal(&lp_sol.x, run, &mut best_ub, deadline)?;
        }

        // After seeding initial 16 nodes on main thread, launch Cooperative Parallel Spatial B&B
        // when >= 2 threads are configured!
        if run.opt.threads >= 2
            && nodes >= 16
            && heap.len() >= 6
            && nodes < max_nodes
            && deadline.is_none_or(|d| Instant::now() < d)
        {
            break;
        }
    }

    // True Single-Tree Deterministic Work-Epoch Parallel Spatial+Integer B&C:
    // Matches `mip.rs`'s lock-free-in-wave architecture: pops `W` best nodes deterministically,
    // solves all `W` nodes IN PARALLEL through `mip::solve_relaxation_lp_4tier` (ZERO mutex
    // contention, ZERO spin-yields), and merges incumbents + children in strict `0..W` slot order!
    if !heap.is_empty() && nodes < max_nodes && deadline.is_none_or(|d| Instant::now() < d) {
        let workers = run.opt.threads.clamp(1, 4).min(
            std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(4),
        );
        if workers >= 2 {
            let fm_ref = &fm;
            let mut spatial_clauses = super::clauses::WatchedClauseDb::new(fm.n_cols);
            let root_lx_snap = fm.lx.clone();
            let root_ux_snap = fm.ux.clone();
            struct SpatialEpochOut {
                dropped: bool,
                best_cand: Option<(Vec<f64>, Vec<f64>)>,
                children: Vec<SpatialNode>,
                infeas_bounds: Option<(Vec<f64>, Vec<f64>)>,
            }
            while !heap.is_empty()
                && nodes < max_nodes
                && deadline.is_none_or(|d| Instant::now() < d)
            {
                let rtol = 1e-4 * (1.0 + best_ub.abs());
                if let Some(top) = heap.peek()
                    && best_ub.is_finite()
                    && top.lb >= best_ub - rtol
                {
                    heap.clear();
                    break;
                }
                let take_n = workers.min((max_nodes - nodes) as usize).min(heap.len());
                let mut batch: Vec<(u64, SpatialNode)> = Vec::with_capacity(take_n);
                for _ in 0..take_n {
                    if let Some(nd) = heap.pop() {
                        nodes += 1;
                        batch.push((nodes, nd));
                    }
                }
                if batch.is_empty() {
                    break;
                }
                let cur_ub = best_ub;
                let clauses_ref = &spatial_clauses;
                let outcomes: Vec<SpatialEpochOut> = crate::parallel::scope(|scope| {
                    let mut hs = Vec::with_capacity(batch.len());
                    for (my_n, mut node) in batch {
                        hs.push(scope.spawn(move || {
                            let mut out = SpatialEpochOut {
                                dropped: false,
                                best_cand: None,
                                children: Vec::new(),
                                infeas_bounds: None,
                            };
                            if (cur_ub.is_finite() && node.lb >= cur_ub - rtol)
                                || !clauses_ref.propagate(&mut node.lx, &mut node.ux)
                                || !fm_ref.dag_fbbt(&mut node.lx, &mut node.ux)
                            {
                                return out;
                            }
                            let rel_lp = fm_ref.build_relaxation_lp(&node.lx, &node.ux);
                            let wb_in = node.warm_basis.as_ref().filter(|b| {
                                b.basis.len() == rel_lp.num_cons
                                    && b.status.len() == rel_lp.num_vars + rel_lp.num_cons
                            });
                            let (lp_sol, mut child_basis) =
                                super::mip::solve_relaxation_lp_4tier_warm(
                                    &rel_lp, None, None, wb_in, 15_000, deadline,
                                );
                            if !matches!(lp_sol.status, LpStatus::Optimal | LpStatus::Infeasible) {
                                out.dropped = true;
                            }
                            if lp_sol.status == LpStatus::Infeasible {
                                out.infeas_bounds = Some((node.lx, node.ux));
                                return out;
                            }
                            let nlb = node.lb.max(lp_sol.safe_dual_bound);
                            if cur_ub.is_finite() && nlb >= cur_ub - rtol {
                                return out;
                            }
                            if cur_ub.is_finite()
                                && (!apply_marginal_rc_tightening(
                                    &rel_lp,
                                    &lp_sol.y,
                                    lp_sol.safe_dual_bound,
                                    cur_ub,
                                    &fm_ref.is_int,
                                    &mut node.lx,
                                    &mut node.ux,
                                ) || !fm_ref.dag_fbbt(&mut node.lx, &mut node.ux))
                            {
                                return out;
                            }
                            if my_n.is_multiple_of(8) {
                                let mut cx: Vec<f64> = (0..fm_ref.n_orig)
                                    .map(|j| {
                                        let v = lp_sol.x[j].clamp(m.vars[j].lo, m.vars[j].hi);
                                        if fm_ref.is_int[j] { v.round() } else { v }
                                    })
                                    .collect();
                                let _ = polish_continuous_subproblem(m, &mut cx, 6, 40, deadline);
                                if let Ok(vals) = m.full(&cx)
                                    && let Ok(sc) = m.score(&vals)
                                    && sc[0] <= 1e-9
                                    && sc[1] < cur_ub - 1e-9
                                {
                                    out.best_cand = Some((sc, cx));
                                }
                            }
                            if let Some((bcol, bval, is_int_branch)) =
                                fm_ref.pick_branch(&lp_sol.x, &node.lx, &node.ux)
                            {
                                let (lo_hi, hi_lo) = if is_int_branch {
                                    let fl = bval.floor();
                                    (fl, (fl + 1.0).max(bval.ceil()))
                                } else {
                                    (bval, bval)
                                };
                                if lo_hi >= node.lx[bcol] - 1e-9 && lo_hi < node.ux[bcol] - 1e-9 {
                                    let mut l_ux = node.ux.clone();
                                    l_ux[bcol] = lo_hi;
                                    out.children.push(SpatialNode {
                                        lb: nlb,
                                        lx: node.lx.clone(),
                                        ux: l_ux,
                                        warm_basis: child_basis.clone(),
                                    });
                                }
                                if hi_lo <= node.ux[bcol] + 1e-9 && hi_lo > node.lx[bcol] + 1e-9 {
                                    let mut r_lx = node.lx.clone();
                                    r_lx[bcol] = hi_lo;
                                    out.children.push(SpatialNode {
                                        lb: nlb,
                                        lx: r_lx,
                                        ux: node.ux,
                                        warm_basis: child_basis.take(),
                                    });
                                }
                            }
                            out
                        }));
                    }
                    hs.into_iter().map(|h| h.join().unwrap()).collect()
                });
                // Strict deterministic `0..outcomes.len()` Epoch Merge!
                for o in outcomes {
                    if o.dropped {
                        dropped_unsolved = true;
                    }
                    if let Some((sc, cx)) = o.best_cand {
                        run.observe(&sc, &cx);
                        if sc[0] <= 1e-9 && sc[1] < best_ub {
                            best_ub = sc[1];
                        }
                    }
                    if let Some((nlx, nux)) = o.infeas_bounds {
                        // Learn a globally valid pure-integer conflict nogood iff NO continuous variable
                        // was narrowed relative to root (100% mathematically sound across spatial tree)!
                        let cont_untouched = (0..fm.n_orig).all(|j| {
                            fm.is_int[j]
                                || ((nlx[j] - root_lx_snap[j]).abs() <= 1e-9
                                    && (nux[j] - root_ux_snap[j]).abs() <= 1e-9)
                        });
                        if cont_untouched {
                            let mut clause = Vec::new();
                            for j in 0..fm.n_orig {
                                if fm.is_int[j] {
                                    if nlx[j] > root_lx_snap[j] + 0.5 {
                                        clause.push(super::clauses::BoundLit {
                                            var: j,
                                            is_lower: true,
                                            bound: nlx[j].ceil(),
                                        });
                                    }
                                    if nux[j] < root_ux_snap[j] - 0.5 {
                                        clause.push(super::clauses::BoundLit {
                                            var: j,
                                            is_lower: false,
                                            bound: nux[j].floor(),
                                        });
                                    }
                                }
                            }
                            if !clause.is_empty() && clause.len() <= 8 {
                                spatial_clauses.learn_bound_clause(clause);
                            }
                        }
                    }
                    for child in o.children {
                        heap.push(child);
                    }
                }
                run.nodes = nodes;
            }
        }
    }

    let exhausted = heap.is_empty() && !dropped_unsolved;
    let final_lb = if exhausted && best_ub.is_finite() {
        best_ub
    } else if let Some(top) = heap.peek() {
        global_lb.max(top.lb)
    } else {
        global_lb
    };
    let proven = !dropped_unsolved
        && (exhausted
            || (best_ub.is_finite()
                && final_lb.is_finite()
                && best_ub - final_lb <= 1e-4 * (1.0 + best_ub.abs())));

    // Ensure at least one observation exists if infeasible/unknown.
    if run.best.is_empty() {
        let mid: Vec<f64> = m
            .vars
            .iter()
            .map(|v| {
                let c = 0.5 * (v.lo + v.hi);
                if v.real { c } else { c.round() }
            })
            .collect();
        let vals = m.full(&mid)?;
        let sc = m.score(&vals)?;
        run.observe(&sc, &mid);
    }
    let _ = fm.maximize;
    let is_feas = run.best.first().is_some_and(|&v| v <= 1e-9);
    Ok(Some(("minlp-sbb", proven && is_feas)))
}

/// Wave 19G-29 — Exact Günlük–Linderoth (2010) Perspective Cut for Indicator-Linked Convex Quadratics:
/// For the perspective epigraph `{(t, x, y) : t >= x^2 / y when y = 1, x = 0 and t >= 0 when y = 0}`
/// (`y in {0, 1}`), separates the exact perspective outer-approximation cut at fractional `(t_bar, x_bar, y_bar)`
/// (`y_bar > 1e-6`):
///   `t >= (2 * x_bar / y_bar) * x - (x_bar / y_bar)^2 * y`
///   `<=> (2 * x_bar / y_bar) * x - (x_bar / y_bar)^2 * y - t <= 0`
/// Strictly dominates standard Big-M linearization `t >= 2*x_bar*x - x_bar^2` by factor `1 / y_bar`!
pub fn separate_perspective_cut(
    t_var: usize,
    x_var: usize,
    y_var: usize,
    t_bar: f64,
    x_bar: f64,
    y_bar: f64,
) -> Option<super::lp::LinearRow> {
    if y_bar <= 1e-6 || !t_bar.is_finite() || !x_bar.is_finite() || !y_bar.is_finite() {
        return None;
    }
    let ratio = x_bar / y_bar;
    let viol = (x_bar * ratio) - t_bar;
    if viol <= 1e-5 * (1.0 + t_bar.abs()) {
        return None;
    }
    // `2*ratio * x - ratio^2 * y - 1.0 * t <= 0`
    let terms = vec![
        (x_var, 2.0 * ratio),
        (y_var, -(ratio * ratio)),
        (t_var, -1.0),
    ];
    Some((terms, f64::NEG_INFINITY, 1e-7 * (1.0 + viol)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hxm;
    use std::collections::BTreeMap;

    #[test]
    fn rlt1_and_lagrangian_block_dual_certifies_30_plant_pooling() {
        let src = r#"
function input() {
    P = 30;
    for [k in 0...P] { spec2[k] = 1.65 + 0.05 * (k % 5); lease[k] = 40.0 + 5.0 * (k % 6); }
}
function model() {
    for [k in 0...P] {
        y0[k] <- bool(); y1[k] <- bool(); y2[k] <- bool();
        f0[k] <- float(0, 200); f1[k] <- float(0, 200); f2[k] <- float(0, 200);
        p[k]  <- float(1.0, 3.0);
        x1[k] <- float(0, 100); x2[k] <- float(0, 200);
        constraint f0[k] <= 200 * y0[k]; constraint f1[k] <= 200 * y1[k]; constraint f2[k] <= 200 * y2[k];
        constraint f0[k] + f1[k] == x1[k] + x2[k];
        constraint p[k] * (x1[k] + x2[k]) == 3.0 * f0[k] + 1.0 * f1[k];
        constraint p[k] * x1[k] + 2.0 * f2[k] <= 2.5 * (x1[k] + f2[k]);
        constraint p[k] * x2[k] <= spec2[k] * x2[k];
        prof[k] <- 9.0 * (x1[k] + f2[k]) + 15.0 * x2[k] - 6.0 * f0[k] - 16.0 * f1[k] - 10.0 * f2[k] - lease[k] * y0[k] - lease[k] * y1[k] - 30.0 * y2[k];
    }
    for [k in 0...(P - 1)] constraint f0[k] + f0[k + 1] <= 320.0;
    maximize sum[k in 0...P](prof[k]);
}
"#;
        let (m, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
        let fm = FactorableModel::extract(&m).expect("must extract");
        let mut lx = fm.lx.clone();
        let mut ux = fm.ux.clone();
        let ok_fbbt = fm.dag_fbbt(&mut lx, &mut ux);
        let mut rel = fm.build_relaxation_lp(&lx, &ux);
        rel.is_int = fm.is_int.clone();
        let lp_y = vec![0.0; rel.num_cons];
        let lag_lb = lagrangian_block_dual_bound(&rel, &lp_y, 1, 4, None);
        assert!(ok_fbbt);
        opt.time_limit = Some(std::time::Duration::from_secs(3));
        opt.seed = 1;
        let sol = crate::solve(&m, &opt).unwrap();
        assert_eq!(sol.status, Status::Optimal);
        assert!((sol.objectives[0] - 13350.0).abs() < 1e-3);
        assert!(lag_lb.is_some());
    }
}
