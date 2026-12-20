//! Rational reconstruction for VIPR 1.0. The proof is for the shortest
//! decimal representation of each coefficient in the parsed model.
//! Floating multipliers only propose combinations. All acceptance tests
//! and all numbers sent to the checker use arbitrary-precision rationals.
use super::{LinearProgram, ViprCertificate, ViprLeaf};
use num_bigint::BigInt;
use num_rational::BigRational as Q;
use std::fmt::Write;

fn decimal(v: f64) -> Q {
    let text = v.to_string();
    let scale = text.split_once('.').map_or(0, |(_, s)| s.len());
    Q::new(
        text.replace('.', "").parse().unwrap(),
        BigInt::from(10).pow(scale as u32),
    )
}

fn reconstruct(v: f64) -> Q {
    for d in 1..=1000 {
        let n = (v * d as f64).round();
        if n.abs() < (1_u64 << 53) as f64 && (n / d as f64 - v).abs() < 1e-8 {
            return Q::new((n as i64).into(), d.into());
        }
    }
    decimal(v)
}

fn sparse<'a>(pairs: impl Iterator<Item = (usize, &'a Q)>) -> String {
    let mut text = String::new();
    let mut count = 0;
    for (j, v) in pairs {
        if v != &Q::default() {
            write!(text, " {j} {v}").unwrap();
            count += 1;
        }
    }
    format!("{count}{text}")
}

// Index 0 is the lower side, 1 the upper. A missing side cannot
// participate in any combination, even with a tiny nonzero multiplier.
type Sides = [Option<(usize, Q)>; 2];
struct Proof<'a> {
    lp: &'a LinearProgram,
    coeff: Vec<Q>,
    cost: Vec<Q>,
    target: Q,
    vars: Vec<Sides>,
    rows: Vec<Sides>,
    original: usize,
    derived: Vec<String>,
    max: bool,
}
impl Proof<'_> {
    fn derive(&mut self, expr: String) -> usize {
        let id = self.original + self.derived.len();
        self.derived.push(format!("D{id} {expr} -1\n"));
        id
    }
    fn bound(&mut self, reason: String) -> usize {
        let (dir, z) = if self.max {
            ("L", -&self.target)
        } else {
            ("G", self.target.clone())
        };
        self.derive(format!("{dir} {z} OBJ {{ {reason} }}"))
    }
    fn combination(&self, leaf: &ViprLeaf, factor: f64) -> Option<String> {
        let mut residual = self.cost.clone();
        let mut rhs = Q::default();
        let mut terms = Vec::new();
        let mut add = |sides: &Sides, y: Q| -> Option<()> {
            if y != Q::default() {
                let (id, side) = sides[usize::from(y < Q::default())].as_ref()?;
                rhs += side * &y;
                terms.push((*id, if self.max { -y } else { y }));
            }
            Some(())
        };
        for (i, &v) in leaf.dual_y.iter().enumerate() {
            if !(v * factor).is_finite() {
                return None;
            }
            let y = if factor == 1. {
                reconstruct(v)
            } else {
                decimal(v * factor)
            };
            if y == Q::default() {
                continue;
            }
            for k in self.lp.row_ptr[i]..self.lp.row_ptr[i + 1] {
                residual[self.lp.col_idx[k]] -= &y * &self.coeff[k];
            }
            add(&self.rows[i], y)?;
        }
        for (j, r) in residual.into_iter().enumerate() {
            add(&self.vars[j], r)?;
        }
        (rhs >= self.target && !terms.is_empty())
            .then(|| sparse(terms.iter().map(|(i, v)| (*i, v))))
    }
    // Each subtree must cover both complementary branches. No assumption
    // outside the current path is accessible to its linear combinations.
    fn tree(&mut self, leaves: &[ViprLeaf], depth: usize) -> Result<usize, String> {
        if leaves.is_empty() || depth > 128 {
            return Err("missing or too deep VIPR branch".into());
        }
        if leaves.len() == 1 && leaves[0].assumptions.len() == depth {
            for factor in [1., 1. - 1e-10, 1. + 1e-10, 0.] {
                if let Some(terms) = self.combination(&leaves[0], factor) {
                    return Ok(self.bound(format!("lin {terms}")));
                }
            }
            return Err(format!(
                "cannot close exact VIPR bound at {:?}",
                leaves[0].assumptions
            ));
        }
        let &(j, _, k) = leaves[0]
            .assumptions
            .get(depth)
            .ok_or("overlapping VIPR paths")?;
        let mut children = Vec::new();
        let mid = leaves.partition_point(|leaf| leaf.assumptions.get(depth).is_some_and(|a| !a.1));
        for (part, lower, value, dir) in [
            (&leaves[..mid], false, k, "L"),
            (&leaves[mid..], true, k + 1., "G"),
        ] {
            if part.is_empty()
                || !part
                    .iter()
                    .all(|l| l.assumptions.get(depth) == Some(&(j, lower, value)))
            {
                return Err("incomplete or unordered VIPR split".into());
            }
            let b = decimal(value);
            let asm = self.derive(format!("{dir} {b} 1 {j} 1 {{ asm }}"));
            let side = usize::from(!lower);
            let saved = self.vars[j][side].clone();
            if saved
                .as_ref()
                .is_none_or(|(_, v)| if lower { b > *v } else { b < *v })
            {
                self.vars[j][side] = Some((asm, b));
            }
            children.push((self.tree(part, depth + 1)?, asm));
            self.vars[j][side] = saved;
        }
        let (l, a) = children[0];
        let (r, b) = children[1];
        Ok(self.bound(format!("uns {l} {a} {r} {b}")))
    }
}

pub(super) fn export(
    cert: &ViprCertificate,
    lp: &LinearProgram,
    max: bool,
) -> Result<String, String> {
    if lp.c0 != 0. || !lp.c.iter().chain(&lp.row_val).all(|v| v.is_finite()) {
        return Err("VIPR requires finite coefficients and zero objective offset".into());
    }
    let x: Vec<_> = cert
        .primal_x
        .as_ref()
        .ok_or("missing VIPR solution")?
        .iter()
        .copied()
        .map(reconstruct)
        .collect();
    let cost: Vec<_> = lp.c.iter().copied().map(decimal).collect();
    let coeff: Vec<_> = lp.row_val.iter().copied().map(decimal).collect();
    let target: Q = cost.iter().zip(&x).map(|(c, v)| c * v).sum();
    // An exact certificate for a materially different objective must
    // never accompany the numerical result.
    let delta = &target - decimal(cert.claimed_ub);
    let tolerance = decimal(1e-6);
    if delta > tolerance || delta < -tolerance {
        return Err("reconstructed VIPR objective differs from reported value".into());
    }
    let mut text = format!("VER 1.0\nVAR {}\n", x.len());
    for j in 0..x.len() {
        writeln!(text, "x{j}").unwrap();
    }
    writeln!(text, "INT {}", lp.is_int.iter().filter(|&&i| i).count()).unwrap();
    for (j, &int) in lp.is_int.iter().enumerate() {
        if int {
            if !x[j].is_integer() {
                return Err("nonintegral VIPR solution".into());
            }
            writeln!(text, "{j}").unwrap();
        }
    }
    let mut obj = cost.clone();
    let mut z = target.clone();
    if max {
        z = -z;
        for c in &mut obj {
            *c = -c.clone();
        }
    }
    writeln!(
        text,
        "OBJ {}\n{}",
        if max { "max" } else { "min" },
        sparse(obj.iter().enumerate())
    )
    .unwrap();
    let mut constraints = Vec::new();
    let mut insert = |lo: f64, hi: f64, expr: String, value: &Q| -> Result<Sides, String> {
        let mut sides = [None, None];
        for (side, b, dir) in [(0, lo, "G"), (1, hi, "L")] {
            if (side == 0 && b == f64::NEG_INFINITY) || (side == 1 && b == f64::INFINITY) {
                continue;
            }
            if !b.is_finite() {
                return Err("invalid VIPR side".into());
            }
            let q = decimal(b);
            if (side == 0 && *value < q) || (side == 1 && *value > q) {
                return Err(format!("exact VIPR solution violates {expr} {dir} {q}"));
            }
            let id = constraints.len();
            constraints.push(format!("C{id} {dir} {q} {expr}\n"));
            sides[side] = Some((id, q));
        }
        Ok(sides)
    };
    let mut vars = Vec::new();
    for (j, v) in x.iter().enumerate() {
        vars.push(insert(lp.lx[j], lp.ux[j], format!("1 {j} 1"), v)?);
    }
    let bounds = vars.iter().flatten().flatten().count();
    let mut rows = Vec::new();
    for i in 0..lp.num_cons {
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        let act: Q = range.clone().map(|k| &coeff[k] * &x[lp.col_idx[k]]).sum();
        let expr = sparse(range.map(|k| (lp.col_idx[k], &coeff[k])));
        rows.push(insert(lp.lc[i], lp.uc[i], expr, &act)?);
    }
    let original = constraints.len();
    writeln!(text, "CON {original} {bounds}").unwrap();
    for c in constraints {
        text.push_str(&c);
    }
    writeln!(
        text,
        "RTP range {z} {z}\nSOL 1\nbest {}",
        sparse(x.iter().enumerate())
    )
    .unwrap();
    let mut proof = Proof {
        lp,
        coeff,
        cost,
        target,
        vars,
        rows,
        original,
        derived: Vec::new(),
        max,
    };
    proof.tree(&cert.leaves, 0)?;
    writeln!(text, "DER {}", proof.derived.len()).unwrap();
    for d in proof.derived {
        text.push_str(&d);
    }
    Ok(text)
}
