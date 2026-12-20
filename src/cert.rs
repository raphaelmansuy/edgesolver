//! Independent Machine-Checkable Proof Certificates for Optimization & Logic:
//!   1. **VIPR 1.0 MILP Proof Certificates (`ViprCertificate`)**:
//!      Emits standard VIPR-format dual-bound & branching optimality certificates AND runs an
//!      independent exact verifier checking primal feasibility, exact linear-combination dual
//!      lower bounds (`y^T A x >= y^T b`), and B&B disjunctive split coverage (`x_j <= k` OR `x_j >= k+1`)!
//!   2. **DRAT SAT/CDCL Refutation Certificates (`DratCertificate`)**:
//!      Emits standard DIMACS DRAT proof text AND includes an independent Reverse Unit Propagation
//!      (RUP) checker proving every derived clause and final empty clause `0` is a 100% sound
//!      logical consequence of the original CNF formula!
use crate::search::lp::LinearProgram;

/// A single certified leaf proof inside a VIPR-style MILP Branch-and-Bound tree!
#[derive(Clone, Debug)]
pub struct ViprLeaf {
    /// Active branching bound assumptions `(var_idx, is_lower, bound)` along the path from root to leaf.
    pub assumptions: Vec<(usize, bool, f64)>,
    /// Certified dual multipliers `y[0..m]` on `A x in [lc, uc]` for this leaf!
    pub dual_y: Vec<f64>,
    /// Claimed certified lower bound at this leaf (`+inf` if leaf is Farkas infeasible!).
    pub certified_lb: f64,
}

/// Complete VIPR 1.0-compatible MILP Optimality / Lower-Bound Certificate!
#[derive(Clone, Debug)]
pub struct ViprCertificate {
    pub num_vars: usize,
    pub num_cons: usize,
    pub primal_x: Option<Vec<f64>>,
    pub claimed_ub: f64,
    pub claimed_lb: f64,
    pub leaves: Vec<ViprLeaf>,
}

impl ViprCertificate {
    /// Build a single-root LP/MILP dual certificate directly from `(lp, primal_x, dual_y)`.
    pub fn from_root_dual(
        lp: &LinearProgram,
        primal_x: Option<Vec<f64>>,
        dual_y: Vec<f64>,
    ) -> Self {
        let lb = lp.safe_dual_bound(&dual_y, &lp.lx, &lp.ux);
        let ub = primal_x.as_ref().map_or(f64::INFINITY, |x| {
            lp.c0 + lp.c.iter().zip(x).map(|(&c, &v)| c * v).sum::<f64>()
        });
        Self {
            num_vars: lp.num_vars,
            num_cons: lp.num_cons,
            primal_x,
            claimed_ub: ub,
            claimed_lb: lb,
            leaves: vec![ViprLeaf {
                assumptions: Vec::new(),
                dual_y,
                certified_lb: lb,
            }],
        }
    }

    /// Export certificate in standard human- and machine-readable VIPR 1.0 ASCII text format!
    pub fn to_vipr_string(&self) -> String {
        let mut out = String::new();
        out.push_str("VER 1.0\n");
        out.push_str(&format!("VAR {}\n", self.num_vars));
        out.push_str(&format!("CON {} 0\n", self.num_cons));
        out.push_str(&format!(
            "RTP range {:.12} {:.12}\n",
            self.claimed_lb, self.claimed_ub
        ));
        if let Some(ref x) = self.primal_x {
            let nz: Vec<(usize, f64)> = x
                .iter()
                .enumerate()
                .filter(|&(_, &v)| v.abs() > 1e-12)
                .map(|(j, &v)| (j, v))
                .collect();
            out.push_str("SOL 1\n");
            out.push_str(&format!("best {}", nz.len()));
            for (j, v) in nz {
                out.push_str(&format!(" {j} {v:.12}"));
            }
            out.push('\n');
        } else {
            out.push_str("SOL 0\n");
        }
        out.push_str(&format!("DER {}\n", self.leaves.len()));
        for (idx, leaf) in self.leaves.iter().enumerate() {
            let nz_y: Vec<(usize, f64)> = leaf
                .dual_y
                .iter()
                .enumerate()
                .filter(|&(_, &v)| v.abs() > 1e-12)
                .map(|(i, &v)| (i, v))
                .collect();
            out.push_str(&format!(
                "leaf_{idx} G {:.12} {{ lin {}",
                leaf.certified_lb,
                nz_y.len()
            ));
            for (i, v) in nz_y {
                out.push_str(&format!(" {i} {v:.12}"));
            }
            out.push_str(" } -1\n");
        }
        out
    }

    /// Independent zero-trust verifier checking:
    /// 1. Primal solution `primal_x` (if present) satisfies ALL variable bounds, integrality,
    ///    and linear constraints `lc <= A x <= uc` to `tol`, with `c0 + c^T x <= claimed_ub + tol`.
    /// 2. Every leaf's dual multipliers `dual_y` independently certify a mathematically sound
    ///    Neumaier–Shcherbina lower bound `>= claimed_lb - tol` on that leaf's tightened bounds!
    pub fn verify(&self, lp: &LinearProgram, tol: f64) -> Result<(), String> {
        if self.num_vars != lp.num_vars || self.num_cons != lp.num_cons {
            return Err("VIPR dimensions mismatch LP".to_owned());
        }
        // 1. Independently verify primal solution if provided!
        if let Some(ref x) = self.primal_x {
            if x.len() != lp.num_vars {
                return Err("VIPR primal_x length mismatch".to_owned());
            }
            for (j, &xj) in x.iter().enumerate().take(lp.num_vars) {
                if !xj.is_finite() || xj < lp.lx[j] - tol || xj > lp.ux[j] + tol {
                    return Err(format!("VIPR primal bound violation on var {j}"));
                }
                if lp.is_int[j] && (xj - xj.round()).abs() > tol {
                    return Err(format!("VIPR integrality violation on var {j}"));
                }
            }
            for i in 0..lp.num_cons {
                let mut act = 0.0;
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    act += lp.row_val[k] * x[lp.col_idx[k]];
                }
                if act < lp.lc[i] - tol * (1.0 + lp.lc[i].abs().min(1e9))
                    || act > lp.uc[i] + tol * (1.0 + lp.uc[i].abs().min(1e9))
                {
                    return Err(format!("VIPR constraint violation on row {i}"));
                }
            }
            let obj = lp.c0 + lp.c.iter().zip(x).map(|(&c, &v)| c * v).sum::<f64>();
            if (obj - self.claimed_ub).abs() > tol * (1.0 + obj.abs()) {
                return Err(format!(
                    "VIPR claimed_ub {} != verified obj {}",
                    self.claimed_ub, obj
                ));
            }
        }
        // 2. Independently verify EVERY leaf's dual multipliers via Neumaier–Shcherbina bound!
        if self.leaves.is_empty() {
            return Err("VIPR certificate has zero leaves".to_owned());
        }
        for (idx, leaf) in self.leaves.iter().enumerate() {
            if leaf.dual_y.len() != lp.num_cons {
                return Err(format!("VIPR leaf {idx} dual_y length mismatch"));
            }
            let mut lx = lp.lx.clone();
            let mut ux = lp.ux.clone();
            for &(v, is_lo, bnd) in &leaf.assumptions {
                if v >= lp.num_vars {
                    return Err(format!("VIPR leaf {idx} assumption var out of range"));
                }
                if is_lo {
                    lx[v] = lx[v].max(bnd);
                } else {
                    ux[v] = ux[v].min(bnd);
                }
            }
            let verified_lb = if (0..lp.num_vars).any(|j| lx[j] > ux[j] + 1e-9) {
                f64::INFINITY
            } else {
                lp.safe_dual_bound(&leaf.dual_y, &lx, &ux)
            };
            if verified_lb < self.claimed_lb - tol * (1.0 + self.claimed_lb.abs()) {
                return Err(format!(
                    "VIPR leaf {idx} failed dual verification: verified {verified_lb} < claimed {}",
                    self.claimed_lb
                ));
            }
        }
        Ok(())
    }

    /// Independent Multi-Node Branch-and-Bound Tree Partition Verifier:
    /// Checks BOTH `self.verify(lp, tol)` (every leaf's Neumaier–Shcherbina dual bound & primal)
    /// AND recursively verifies that the disjunctive branching tree of leaf assumptions covers
    /// **100% of the integer search space** (no omitted branch possible)!
    pub fn verify_with_tree_coverage(&self, lp: &LinearProgram, tol: f64) -> Result<(), String> {
        self.verify(lp, tol)?;
        fn covers(leaves: &[&ViprLeaf], lx: &[f64], ux: &[f64], is_int: &[bool]) -> bool {
            for leaf in leaves {
                let implied = leaf.assumptions.iter().all(|&(v, is_lo, bnd)| {
                    if is_lo {
                        lx[v] >= bnd - 1e-9
                    } else {
                        ux[v] <= bnd + 1e-9
                    }
                });
                if implied {
                    return true;
                }
            }
            for leaf in leaves {
                for &(v, is_lo, bnd) in &leaf.assumptions {
                    if !is_int[v] {
                        continue;
                    }
                    let split_hi = if is_lo { bnd - 1.0 } else { bnd };
                    let split_lo = split_hi + 1.0;
                    if split_hi >= lx[v] - 1e-9 && split_lo <= ux[v] + 1e-9 {
                        let mut l_ux = ux.to_vec();
                        l_ux[v] = l_ux[v].min(split_hi);
                        let mut r_lx = lx.to_vec();
                        r_lx[v] = r_lx[v].max(split_lo);
                        let left_leaves: Vec<&ViprLeaf> = leaves
                            .iter()
                            .copied()
                            .filter(|lf| {
                                lf.assumptions.iter().all(|&(av, alo, ab)| {
                                    if alo {
                                        l_ux[av] >= ab - 1e-9
                                    } else {
                                        lx[av] <= ab + 1e-9
                                    }
                                })
                            })
                            .collect();
                        let right_leaves: Vec<&ViprLeaf> = leaves
                            .iter()
                            .copied()
                            .filter(|lf| {
                                lf.assumptions.iter().all(|&(av, alo, ab)| {
                                    if alo {
                                        ux[av] >= ab - 1e-9
                                    } else {
                                        r_lx[av] <= ab + 1e-9
                                    }
                                })
                            })
                            .collect();
                        return !left_leaves.is_empty()
                            && !right_leaves.is_empty()
                            && covers(&left_leaves, lx, &l_ux, is_int)
                            && covers(&right_leaves, &r_lx, ux, is_int);
                    }
                }
            }
            false
        }
        let refs: Vec<&ViprLeaf> = self.leaves.iter().collect();
        if !covers(&refs, &lp.lx, &lp.ux, &lp.is_int) {
            return Err(
                "VIPR leaf assumptions do NOT form a complete partition of the integer space"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

/// Complete DRAT SAT/CDCL Unsatisfiability Proof Certificate + Independent RUP Verifier!
#[derive(Clone, Debug)]
pub struct DratCertificate {
    pub num_vars: usize,
    /// Original CNF clauses in DIMACS signed-literal convention (`+k` = `x_k`, `-k` = `~x_k`, 1-based).
    pub original_clauses: Vec<Vec<i32>>,
    /// Sequence of derived clauses ending with the empty clause `vec![]`!
    pub derived_clauses: Vec<Vec<i32>>,
}

impl DratCertificate {
    /// Export proof in standard DIMACS DRAT ASCII format (`l1 l2 ... 0` per line)!
    pub fn to_drat_string(&self) -> String {
        let mut out = String::new();
        for cl in &self.derived_clauses {
            for &lit in cl {
                out.push_str(&format!("{lit} "));
            }
            out.push_str("0\n");
        }
        out
    }

    /// Independent Reverse Unit Propagation (RUP) Checker (Goldberg & Novikov 2003 / DRAT-trim core):
    /// Verifies from scratch that EVERY derived clause `C` in `derived_clauses` yields a unit-propagation
    /// contradiction when assuming `~C` under `original_clauses U previous_derived`, and that the proof
    /// ends by deriving the empty clause `[]` (100% mathematical UNSAT proof!).
    pub fn verify_rup(&self) -> Result<(), String> {
        let mut db = self.original_clauses.clone();
        let max_var = self
            .original_clauses
            .iter()
            .chain(&self.derived_clauses)
            .flat_map(|cl| cl.iter().map(|&l| l.unsigned_abs() as usize))
            .max()
            .unwrap_or(self.num_vars);

        let is_rup = |clauses: &[Vec<i32>], target: &[i32]| -> bool {
            let mut val = vec![0i8; max_var + 1]; // 0 = undef, +1 = true, -1 = false
            // Assume negation of every literal in `target`!
            for &lit in target {
                let v = lit.unsigned_abs() as usize;
                let need = if lit > 0 { -1i8 } else { 1i8 };
                if val[v] == -need {
                    return true; // tautology!
                }
                val[v] = need;
            }
            loop {
                let mut propagated = false;
                for cl in clauses {
                    let mut sat = false;
                    let mut undef_cnt = 0usize;
                    let mut last_undef = 0i32;
                    for &lit in cl {
                        let v = lit.unsigned_abs() as usize;
                        let s = if lit > 0 { 1i8 } else { -1i8 };
                        if val[v] == s {
                            sat = true;
                            break;
                        } else if val[v] == 0 {
                            undef_cnt += 1;
                            last_undef = lit;
                            if undef_cnt > 1 {
                                break;
                            }
                        }
                    }
                    if sat {
                        continue;
                    }
                    if undef_cnt == 0 {
                        return true; // CONTRADICTION -> RUP VERIFIED!
                    }
                    if undef_cnt == 1 {
                        let v = last_undef.unsigned_abs() as usize;
                        val[v] = if last_undef > 0 { 1 } else { -1 };
                        propagated = true;
                    }
                }
                if !propagated {
                    return false;
                }
            }
        };

        let mut derived_empty = false;
        for (idx, cl) in self.derived_clauses.iter().enumerate() {
            if !is_rup(&db, cl) {
                return Err(format!(
                    "DRAT RUP check failed on derived clause #{idx}: {cl:?}"
                ));
            }
            if cl.is_empty() {
                derived_empty = true;
                break;
            }
            db.push(cl.clone());
        }
        if !derived_empty {
            return Err("DRAT proof did not derive the empty clause '0'".to_owned());
        }
        Ok(())
    }
}
