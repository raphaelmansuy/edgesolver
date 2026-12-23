//! Permutation-Invariant Structural Hypergraph IR (`src/search/mip/hypergraph.rs`, TRIZ #6 Universality):
//! Extracts universal mathematical atoms strictly from incidence, signs, coefficients, and bounds
//! (NEVER from row/column declaration order!), so downstream consumers (SOS1 categorical heuristics,
//! VUB/gate bounds, cut aggregation, and invariant verification) behave identically under ANY
//! row/column permutation or positive row rescaling!
use super::LinearProgram;

/// Universal permutation-invariant structural decomposition of any MILP.
#[derive(Debug, Clone)]
pub struct HypergraphIr {
    /// Exact-one binary hyperedges (`sum_{j in G} x_j == 1`, `|G| >= 2`), sorted canonically.
    pub sos1_eq: Vec<Vec<usize>>,
    /// At-most-one binary hyperedges (`sum_{j in G} x_j <= 1`, `|G| >= 2`).
    pub sos1_le: Vec<Vec<usize>>,
    /// Variable-bound gate links `(x_col, y_bin, upper_mult)` encoding `0 <= x_col <= upper_mult * y_bin`.
    pub gates: Vec<(usize, usize, f64)>,
    /// Number of pure `(+1 / -1)` continuous flow/inventory conservation rows detected.
    pub conservation_rows: usize,
}

impl HypergraphIr {
    /// Build the canonical structural hypergraph in a single `O(nnz)` pass.
    pub fn analyze(lp: &LinearProgram, lx: &[f64], ux: &[f64]) -> Self {
        let n = lp.num_vars;
        let m = lp.num_cons;
        let is_bin = |j: usize| -> bool {
            j < n && lp.is_int[j] && lx[j] >= -1e-9 && ux[j] <= 1.0 + 1e-9 && ux[j] - lx[j] > 0.5
        };

        let mut sos1_eq = Vec::new();
        let mut sos1_le = Vec::new();
        let mut gates = Vec::new();
        let mut conservation_rows = 0usize;

        for i in 0..m {
            let s = lp.row_ptr[i];
            let e = lp.row_ptr[i + 1];
            let len = e - s;
            if len < 2 {
                continue;
            }
            let lc = lp.lc[i];
            let uc = lp.uc[i];

            // 1. Variable-Bound Gate Link (`a_x * x - a_y * y <= 0` or `>= 0` on 2-term rows).
            if len == 2 {
                let (j0, a0) = (lp.col_idx[s], lp.row_val[s]);
                let (j1, a1) = (lp.col_idx[s + 1], lp.row_val[s + 1]);
                let mut check_gate = |sgn: f64| {
                    for (xj, ax, yj, ay) in
                        [(j0, sgn * a0, j1, sgn * a1), (j1, sgn * a1, j0, sgn * a0)]
                    {
                        if ax > 1e-9 && ay < -1e-9 && is_bin(yj) && lx[xj].abs() <= 1e-9 {
                            let mult = (-ay) / ax;
                            if mult.is_finite() && mult > 1e-9 {
                                gates.push((xj, yj, mult));
                            }
                        }
                    }
                };
                if uc.is_finite() && uc.abs() <= 1e-9 {
                    check_gate(1.0);
                }
                if lc.is_finite() && lc.abs() <= 1e-9 {
                    check_gate(-1.0);
                }
            }

            // 2. Scale-Invariant Binary SOS1 (`sum a * x == a` or `<= a`, all coeffs equal in magnitude & sign!).
            if len <= 256 {
                let a0 = lp.row_val[s];
                if a0.abs() > 1e-11
                    && (s..e).all(|k| {
                        let j = lp.col_idx[k];
                        is_bin(j) && (lp.row_val[k] - a0).abs() <= 1e-9 * a0.abs()
                    })
                {
                    let (norm_lc, norm_uc) = if a0 > 0.0 {
                        (lc / a0, uc / a0)
                    } else {
                        (uc / a0, lc / a0)
                    };
                    if (norm_lc - 1.0).abs() <= 1e-7 && (norm_uc - 1.0).abs() <= 1e-7 {
                        let mut grp: Vec<usize> = lp.col_idx[s..e].to_vec();
                        grp.sort_unstable();
                        sos1_eq.push(grp);
                    } else if !norm_lc.is_finite() && (norm_uc - 1.0).abs() <= 1e-7 {
                        let mut grp: Vec<usize> = lp.col_idx[s..e].to_vec();
                        grp.sort_unstable();
                        sos1_le.push(grp);
                    }
                }
            }

            // 3. Pure Continuous Conservation / Network Flow Row (`+a / -a` equal-magnitude balance!).
            if lc.is_finite() && uc.is_finite() && (uc - lc).abs() <= 1e-7 && len <= 64 {
                let mag = lp.row_val[s].abs();
                if mag > 1e-11 {
                    let mut n_pos = 0usize;
                    let mut n_neg = 0usize;
                    let mut all_cont_unit = true;
                    for k in s..e {
                        let j = lp.col_idx[k];
                        let v = lp.row_val[k];
                        if lp.is_int[j] || (v.abs() - mag).abs() > 1e-9 * mag {
                            all_cont_unit = false;
                            break;
                        }
                        if v > 0.0 {
                            n_pos += 1;
                        } else {
                            n_neg += 1;
                        }
                    }
                    if all_cont_unit && n_pos >= 1 && n_neg >= 1 {
                        conservation_rows += 1;
                    }
                }
            }
        }

        Self {
            sos1_eq,
            sos1_le,
            gates,
            conservation_rows,
        }
    }

    /// Order-invariant canonical structural multiset fingerprint (strictly identical under ANY
    /// row permutation, column permutation, or positive row rescaling!).
    pub fn invariant_signature(&self) -> (Vec<usize>, Vec<usize>, usize, usize) {
        let mut eq_lens: Vec<usize> = self.sos1_eq.iter().map(Vec::len).collect();
        eq_lens.sort_unstable();
        let mut le_lens: Vec<usize> = self.sos1_le.iter().map(Vec::len).collect();
        le_lens.sort_unstable();
        (eq_lens, le_lens, self.gates.len(), self.conservation_rows)
    }
}
