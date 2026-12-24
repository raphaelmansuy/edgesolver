//! Wave 19G-28 — Automatic Block-Angular Benders & Dantzig–Wolfe Structure Detector
//! + Exact Benders Feasibility & Optimality Cut Engine (Benders 1962; Magnanti & Wong 1981):
//!
//! Automatically detects two-stage / multi-block block-angular MILP structure in O(nnz):
//!   - Master variables `Y` (all integer variables)
//!   - `K >= 1` independent continuous recourse blocks `X_0, ..., X_{K-1}` (connected components
//!     after removing integer coupling columns!)
//!
//! Separates exact Farkas feasibility cuts and exact Lagrangian optimality cuts for each block
//! using `solve_sparse_dual_simplex`, with 100% sound outward-safe dual verification!

use crate::time::Instant;
use std::collections::VecDeque;

use super::{
    lp::{LinearProgram, LinearRow, LpStatus},
    sparse_simplex::solve_sparse_dual_simplex,
};

/// One independent continuous recourse subproblem block `b` coupled to master integer vars `Y`.
#[derive(Clone, Debug)]
pub struct BendersBlock {
    /// Original continuous variable indices in this block.
    pub cont_vars: Vec<usize>,
    /// Original constraint row indices belonging to this block.
    pub rows: Vec<usize>,
    /// Master integer variable indices that couple into `rows`.
    pub master_vars: Vec<usize>,
}

/// Detected block-angular Benders decomposition of a MILP.
#[derive(Clone, Debug)]
pub struct BendersDecomp {
    pub master_vars: Vec<usize>,
    pub master_rows: Vec<usize>,
    pub blocks: Vec<BendersBlock>,
}

/// Outcome of separating one Benders subproblem block at a candidate master assignment `y_val`.
#[derive(Clone, Debug)]
pub enum BendersBlockCut {
    /// Subproblem is infeasible at `y_val` -> exact Farkas feasibility cut `a^T y <= rhs` on master vars!
    Feasibility(LinearRow),
    /// Subproblem is optimal with objective `sub_obj` -> exact optimality cut `eta_b >= const + sum g_j y_j`!
    Optimality {
        sub_obj: f64,
        /// Exact linear lower-bounding coefficients `(orig_master_var, grad_j)` + constant `rhs_const`:
        /// `sub_cost(y) >= rhs_const + sum (j, g_j) * y_j` for ALL feasible master vectors `y`!
        master_coeffs: Vec<(usize, f64)>,
        rhs_const: f64,
    },
    /// Subproblem failed numerically or hit deadline.
    Unresolved,
}

/// Detect block-angular Benders structure `(master integer vars + K independent continuous blocks)` in O(nnz).
pub fn detect_block_angular(lp: &LinearProgram) -> Option<BendersDecomp> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n < 2 || m < 2 || n > 120_000 || m > 120_000 {
        return None;
    }
    let master_vars: Vec<usize> = (0..n).filter(|&j| lp.is_int[j]).collect();
    if master_vars.is_empty() || master_vars.len() == n {
        return None; // pure LP or pure IP — no continuous recourse blocks
    }

    let mut master_rows = Vec::new();
    let mut is_sub_row = vec![false; m];
    for (i, is_sub) in is_sub_row.iter_mut().enumerate().take(m) {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        let has_cont = (s..e).any(|k| !lp.is_int[lp.col_idx[k]]);
        if has_cont {
            *is_sub = true;
        } else {
            master_rows.push(i);
        }
    }

    // BFS connected components over bipartite graph `(sub_rows, continuous_vars)`.
    let mut row_comp = vec![usize::MAX; m];
    let mut var_comp = vec![usize::MAX; n];
    let mut blocks: Vec<BendersBlock> = Vec::new();
    let mut q_row: VecDeque<usize> = VecDeque::new();
    let mut q_var: VecDeque<usize> = VecDeque::new();

    for start_v in 0..n {
        if lp.is_int[start_v] || var_comp[start_v] != usize::MAX {
            continue;
        }
        let cid = blocks.len();
        var_comp[start_v] = cid;
        q_var.push_back(start_v);
        let mut b_vars = vec![start_v];
        let mut b_rows = Vec::new();
        let mut b_master = Vec::new();

        while !q_var.is_empty() || !q_row.is_empty() {
            while let Some(v) = q_var.pop_front() {
                for k in lp.col_ptr[v]..lp.col_ptr[v + 1] {
                    let r = lp.row_idx[k];
                    if is_sub_row[r] && row_comp[r] == usize::MAX {
                        row_comp[r] = cid;
                        b_rows.push(r);
                        q_row.push_back(r);
                    }
                }
            }
            while let Some(r) = q_row.pop_front() {
                for k in lp.row_ptr[r]..lp.row_ptr[r + 1] {
                    let v = lp.col_idx[k];
                    if lp.is_int[v] {
                        b_master.push(v);
                    } else if var_comp[v] == usize::MAX {
                        var_comp[v] = cid;
                        b_vars.push(v);
                        q_var.push_back(v);
                    }
                }
            }
        }
        b_vars.sort_unstable();
        b_rows.sort_unstable();
        b_master.sort_unstable();
        b_master.dedup();
        if !b_rows.is_empty() {
            blocks.push(BendersBlock {
                cont_vars: b_vars,
                rows: b_rows,
                master_vars: b_master,
            });
        }
    }

    if blocks.is_empty() {
        None
    } else {
        Some(BendersDecomp {
            master_vars,
            master_rows,
            blocks,
        })
    }
}

/// Separate an exact Benders Feasibility or Optimality cut for one continuous recourse block `block`
/// evaluated at master point `y_full` (length `lp.num_vars`, reading only master entries `lp.is_int[j]`)!
///
/// Exact Lagrangian duality derivation:
/// For fixed master `y`, row `r` of block `b` constrains `A_b x_b in [lc_r - B_r y, uc_r - B_r y]`.
/// Let `pi` be ANY dual multiplier with `pi_r >= 0` if `uc_r = +inf`, `pi_r <= 0` if `lc_r = -inf`.
///   - If subproblem is OPTIMAL with dual `pi` (and certified safe box residual `box_min(c_b - A_b^T pi)`):
///     `c_b^T x_b >= sum_r pi_r * rhs_r(pi_r) - sum_{j in Y} (sum_r pi_r * B_{r,j}) * y_j + box_min`
///     holds for EVERY feasible `(x_b, y)`!
///   - If subproblem is INFEASIBLE with Farkas dual ray `fy`:
///     `0 >= sum_r fy_r * rhs_r(fy_r) - sum_{j in Y} (sum_r fy_r * B_{r,j}) * y_j + box_min_0(fy)`
///     where `box_min_0(fy) = sum_{v in X_b} min((-A_b^T fy)_v * x_v)`!
pub fn separate_benders_block(
    lp: &LinearProgram,
    block: &BendersBlock,
    y_full: &[f64],
    deadline: Option<Instant>,
) -> BendersBlockCut {
    let nb = block.cont_vars.len();
    let mb = block.rows.len();
    if nb == 0 || mb == 0 || y_full.len() < lp.num_vars {
        return BendersBlockCut::Unresolved;
    }
    let mut orig_to_loc = vec![usize::MAX; lp.num_vars];
    for (loc, &orig) in block.cont_vars.iter().enumerate() {
        orig_to_loc[orig] = loc;
    }

    let c_sub: Vec<f64> = block.cont_vars.iter().map(|&j| lp.c[j]).collect();
    let lx_sub: Vec<f64> = block.cont_vars.iter().map(|&j| lp.lx[j]).collect();
    let ux_sub: Vec<f64> = block.cont_vars.iter().map(|&j| lp.ux[j]).collect();
    let mut lc_sub = Vec::with_capacity(mb);
    let mut uc_sub = Vec::with_capacity(mb);
    let mut triplets = Vec::new();
    // Keep coupling terms `(local_row, orig_master_var, coeff)` to build the exact Benders cut!
    let mut coupling: Vec<(usize, usize, f64)> = Vec::new();

    for (lr, &orig_r) in block.rows.iter().enumerate() {
        let mut by = 0.0;
        for k in lp.row_ptr[orig_r]..lp.row_ptr[orig_r + 1] {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            if lp.is_int[j] {
                by += a * y_full[j];
                if a.abs() > 1e-14 {
                    coupling.push((lr, j, a));
                }
            } else {
                let loc = orig_to_loc[j];
                if loc != usize::MAX && a.abs() > 1e-14 {
                    triplets.push((lr, loc, a));
                }
            }
        }
        lc_sub.push(if lp.lc[orig_r].is_finite() {
            lp.lc[orig_r] - by
        } else {
            f64::NEG_INFINITY
        });
        uc_sub.push(if lp.uc[orig_r].is_finite() {
            lp.uc[orig_r] - by
        } else {
            f64::INFINITY
        });
    }

    let sub_lp = LinearProgram::from_triplets(
        nb,
        mb,
        0.0,
        c_sub,
        lx_sub.clone(),
        ux_sub.clone(),
        lc_sub,
        uc_sub,
        vec![false; nb],
        vec![],
        triplets,
    );
    let Some(sr) = solve_sparse_dual_simplex(&sub_lp, None, None, None, 10_000, false, deadline)
    else {
        return BendersBlockCut::Unresolved;
    };

    match sr.sol.status {
        LpStatus::Optimal => {
            let pi = &sr.sol.y;
            // Compute exact box minimum over `c_sub - A_sub^T pi` using `sub_lp.safe_dual_bound` shift!
            let safe_at_y = sub_lp.safe_dual_bound(pi, &lx_sub, &ux_sub);
            if !safe_at_y.is_finite() {
                return BendersBlockCut::Unresolved;
            }
            // Note: `safe_at_y` ALREADY equals `sum_r pi_r * (rhs_r - B_r y_full) + box_min`!
            // Therefore for ANY `y`, the exact affine Benders lower bound is:
            //   `sub_cost(y) >= safe_at_y + sum_{j in Y} (-pi^T B_j) * (y_j - y_full[j])`
            //                 = `(safe_at_y + sum (pi^T B_j) * y_full[j]) + sum (-pi^T B_j) * y_j`!
            let mut grad_map: std::collections::HashMap<usize, f64> =
                std::collections::HashMap::new();
            for &(lr, mj, a) in &coupling {
                let p = pi[lr];
                if p != 0.0 {
                    *grad_map.entry(mj).or_insert(0.0) -= p * a;
                }
            }
            let mut rhs_const = safe_at_y;
            let mut master_coeffs: Vec<(usize, f64)> = Vec::with_capacity(grad_map.len());
            for (mj, gj) in grad_map {
                if gj.abs() > 1e-12 {
                    rhs_const -= gj * y_full[mj];
                    master_coeffs.push((mj, gj));
                }
            }
            master_coeffs.sort_unstable_by_key(|&(j, _)| j);
            BendersBlockCut::Optimality {
                sub_obj: sr.sol.primal_obj,
                master_coeffs,
                rhs_const: rhs_const - 1e-6 * (1.0 + rhs_const.abs()),
            }
        }
        LpStatus::Infeasible => {
            let Some(fy) = sr.farkas_y else {
                return BendersBlockCut::Unresolved;
            };
            // Self-certifying sign-agnostic Farkas feasibility cut: try both `+fy` and `-fy`
            // and select the exact orientation certifying `sum_r sy_r * (rhs_r - B_r y_full) + box_min_0 > 0`!
            for &sign in &[1.0f64, -1.0f64] {
                let mut rhs_part = 0.0;
                let mut rhs_ok = true;
                for (lr, &orig_r) in block.rows.iter().enumerate() {
                    let v = sign * fy[lr];
                    if v > 1e-13 {
                        if !lp.lc[orig_r].is_finite() {
                            rhs_ok = false;
                            break;
                        }
                        rhs_part += v * lp.lc[orig_r];
                    } else if v < -1e-13 {
                        if !lp.uc[orig_r].is_finite() {
                            rhs_ok = false;
                            break;
                        }
                        rhs_part += v * lp.uc[orig_r];
                    }
                }
                if !rhs_ok || !rhs_part.is_finite() {
                    continue;
                }
                let mut box_min_0 = 0.0;
                let mut box_ok = true;
                for loc in 0..nb {
                    let mut atf = 0.0;
                    for k in sub_lp.col_ptr[loc]..sub_lp.col_ptr[loc + 1] {
                        atf += sub_lp.col_val[k] * (sign * fy[sub_lp.row_idx[k]]);
                    }
                    let rc0 = -atf;
                    if rc0 > 1e-13 {
                        if !lx_sub[loc].is_finite() {
                            box_ok = false;
                            break;
                        }
                        box_min_0 += rc0 * lx_sub[loc];
                    } else if rc0 < -1e-13 {
                        if !ux_sub[loc].is_finite() {
                            box_ok = false;
                            break;
                        }
                        box_min_0 += rc0 * ux_sub[loc];
                    }
                }
                if !box_ok || !box_min_0.is_finite() {
                    continue;
                }
                let mut cut_map: std::collections::HashMap<usize, f64> =
                    std::collections::HashMap::new();
                for &(lr, mj, a) in &coupling {
                    let v = sign * fy[lr];
                    if v.abs() > 1e-13 {
                        *cut_map.entry(mj).or_insert(0.0) -= v * a;
                    }
                }
                let mut terms: Vec<(usize, f64)> = cut_map
                    .into_iter()
                    .filter(|&(_, a)| a.abs() > 1e-12)
                    .collect();
                terms.sort_unstable_by_key(|&(j, _)| j);
                let rhs = -(rhs_part + box_min_0);
                if terms.is_empty() || !rhs.is_finite() {
                    continue;
                }
                let act_at_y: f64 = terms.iter().map(|&(j, a)| a * y_full[j]).sum();
                if act_at_y > rhs + 1e-6 {
                    let pad = 1e-6 * (1.0 + rhs.abs());
                    return BendersBlockCut::Feasibility((terms, f64::NEG_INFINITY, rhs + pad));
                }
            }
            BendersBlockCut::Unresolved
        }
        _ => BendersBlockCut::Unresolved,
    }
}
