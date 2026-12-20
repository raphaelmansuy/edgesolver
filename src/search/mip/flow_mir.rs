//! Flow balance MIR cuts for both integer and continuous flows.
//! Recognition is deliberately exact. Every selected arc has a proof
//! 0 <= x <= U y for a nonnegative integer y, with integral U.
use super::{LinearProgram, LinearRow};

struct Balance {
    demand: i64,
    arcs: Vec<(usize, i64)>,
}
pub(super) struct Network {
    rows: Vec<Balance>,
    gates: Vec<Option<(usize, i64)>>,
}

impl Network {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        // The independent cut pool uses the finite-box dense simplex.
        if lp.num_vars > 3000
            || lp.num_cons > 500
            || lp.lx.iter().chain(&lp.ux).any(|v| !v.is_finite())
        {
            return None;
        }
        let mut gates = vec![None; lp.num_vars];
        for i in 0..lp.num_cons {
            let k = lp.row_ptr[i];
            if lp.row_ptr[i + 1] != k + 2 {
                continue;
            }
            let sign = if lp.uc[i] == 0. {
                1.
            } else if lp.lc[i] == 0. {
                -1.
            } else {
                continue;
            };
            let (a, b) = if lp.row_val[k] * sign == 1. {
                (k, k + 1)
            } else {
                (k + 1, k)
            };
            let (x, y) = (lp.col_idx[a], lp.col_idx[b]);
            let cap = -sign * lp.row_val[b];
            if lp.row_val[a] * sign == 1.
                && lp.is_int[y]
                && lp.lx[x] >= 0.
                && lp.lx[y] >= 0.
                && (2.0..=1e9).contains(&cap)
                && cap.fract() == 0.
            {
                gates[x] = Some((y, cap as i64));
            }
        }
        if gates.iter().all(Option::is_none) {
            return None;
        }
        let mut rows = Vec::new();
        for i in 0..lp.num_cons {
            let rhs = lp.lc[i];
            let cols = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if rhs != lp.uc[i]
                || rhs.abs() > 1e9
                || rhs.fract() != 0.
                || !(2..=96).contains(&cols.len())
                || !cols
                    .clone()
                    .all(|k| lp.row_val[k].abs() == 1. && gates[lp.col_idx[k]].is_some())
            {
                continue;
            }
            rows.push(Balance {
                demand: rhs as i64,
                arcs: cols
                    .map(|k| (lp.col_idx[k], lp.row_val[k] as i64))
                    .collect(),
            });
        }
        (!rows.is_empty()).then_some(Self { rows, gates })
    }

    pub(super) fn separate(&self, x: &[f64], cuts: &mut Vec<LinearRow>) {
        for (i, row) in self.rows.iter().enumerate().take(512) {
            self.emit(&row.arcs, row.demand, x, cuts);
            if self.rows.len() > 40 {
                continue;
            }
            for other in &self.rows[..i] {
                let mut merged = row.arcs.clone();
                merged.extend_from_slice(&other.arcs);
                merged.sort_unstable_by_key(|p| p.0);
                // Cancel opposite internal flows. Equal signs would
                // introduce a non-unit coefficient, so skip that pair.
                let mut arcs = Vec::with_capacity(merged.len());
                let mut valid = true;
                for group in merged.chunk_by(|a, b| a.0 == b.0) {
                    if group.len() == 1 {
                        arcs.push(group[0]);
                    } else if group[0].1 == group[1].1 {
                        valid = false;
                        break;
                    }
                }
                if valid && arcs.len() < merged.len() {
                    self.emit(&arcs, row.demand + other.demand, x, cuts);
                }
            }
        }
    }

    // For d = qU+r, choose any subset of signed arcs to substitute
    // x = Uy - s. Let z be their signed integer sum of y. Dropping
    // negative residuals gives Uz + w >= d with w >= 0. If z <= q
    // then w >= d-Uz, otherwise z >= q+1. Thus rz + w >= (q+1)r.
    fn emit(&self, arcs: &[(usize, i64)], d: i64, x: &[f64], cuts: &mut Vec<LinearRow>) {
        if d == 0 {
            return;
        }
        let Some(u) = arcs.iter().map(|&(j, _)| self.gates[j].unwrap().1).max() else {
            return;
        };
        let incoming: Vec<_> = arcs
            .iter()
            .filter(|(_, sign)| *sign == d.signum())
            .map(|&(j, _)| (self.gates[j].unwrap().0, 1.))
            .collect();
        let min_units = ((d.abs() + u - 1) / u) as f64;
        if !incoming.is_empty()
            && incoming.iter().map(|&(j, _)| x[j]).sum::<f64>() < min_units - 1e-6
        {
            cuts.push((incoming, min_units, f64::INFINITY));
        }
        let r = d.abs() % u;
        if r == 0 {
            return;
        }
        let rhs = ((d.abs() / u + 1) * r) as f64;
        let mut terms = Vec::new();
        let mut activity = 0.;
        for &(j, sign) in arcs {
            let (gate, _) = self.gates[j].unwrap();
            if sign == d.signum() {
                let a = r as f64 * x[gate];
                if a <= x[j] {
                    terms.push((gate, r as f64));
                    activity += a;
                } else {
                    terms.push((j, 1.));
                    activity += x[j];
                }
            } else {
                let a = (u - r) as f64 * x[gate] - x[j];
                if a < 0. {
                    terms.push((gate, (u - r) as f64));
                    terms.push((j, -1.));
                    activity += a;
                }
            }
        }
        if activity < rhs - 1e-6 && !terms.is_empty() {
            cuts.push((terms, rhs, f64::INFINITY));
        }
    }
}

// Price a separate, bounded cut pool. Its rows never compete with the
// primary search for the active basis or change its branching order.
pub(super) fn bound(
    lp: &LinearProgram,
    network: &Network,
    result: &mut super::MipResult,
    deadline: Option<std::time::Instant>,
) {
    if !matches!(
        result.status,
        super::Status::Feasible | super::Status::Unknown
    ) {
        return;
    }
    let mut active = lp.clone();
    let mut warm = None;
    for _ in 0..20 {
        if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
            break;
        }
        let Some(sr) =
            super::solve_dual_simplex(&active, None, None, warm.as_ref(), 3000, false, deadline)
        else {
            break;
        };
        result.lp_iters += sr.sol.iterations as u64;
        if sr.sol.status != super::LpStatus::Optimal {
            break;
        }
        let lb = sr.sol.safe_dual_bound;
        if std::env::var("EDGESOLVER_TRACE_MIP").is_ok_and(|v| v == "1") {
            eprintln!(
                "flow m={} lb={} pivots={}",
                active.num_cons, lb, sr.sol.iterations
            );
        }
        result.retain_bound(lb);
        if active.num_cons + 14 > 650 {
            break;
        }
        let mut cuts = vec![];
        network.separate(&sr.sol.x, &mut cuts);
        let cuts = super::filter_cuts(cuts, &sr.sol.x, 14);
        if cuts.is_empty() {
            break;
        }
        warm = sr.basis.map(|b| {
            b.with_basic_slacks(lp.num_vars, active.num_cons..active.num_cons + cuts.len())
        });
        active = active.with_extra_rows(&cuts);
    }
}
