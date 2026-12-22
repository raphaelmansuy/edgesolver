//! Eliminate local binary auxiliaries by enumerating small factor tables.
//! Primary variables can be in arbitrary feedback loops.
use super::{Instant, LinearProgram, Proposal, incident, row, unique_columns, valid};
use crate::search::cdcl::projected_cnf;

struct Table {
    cols: Vec<usize>,
    aux: Vec<usize>,
    values: Vec<Option<u32>>,
}
impl Table {
    // The maximal forbidden subcubes are the prime clauses of this
    // local relation. Subsumption before CDCL improves unit propagation.
    fn encode(&self, idx: &[usize], clauses: &mut Vec<Vec<i32>>) {
        let n = self.cols.len();
        let mut allowed = 0u64;
        let mut ones = [0u64; 6];
        for (m, v) in self.values.iter().enumerate() {
            if v.is_some() {
                allowed |= 1 << m;
            }
            for (i, bits) in ones.iter_mut().enumerate().take(n) {
                if m >> i & 1 != 0 {
                    *bits |= 1 << m
                }
            }
        }
        for mut code in 0..3usize.pow(n as u32) {
            let mut cover = allowed;
            let mut relaxed = 0;
            let mut clause = vec![];
            for (i, &col) in self.cols.iter().enumerate() {
                let digit = code % 3;
                code /= 3;
                if digit == 0 {
                    continue;
                }
                let domain = if digit == 1 { !ones[i] } else { ones[i] };
                relaxed = (relaxed & domain) | (cover & !domain);
                cover &= domain;
                let v = idx[col] as i32 + 1;
                clause.push(if digit == 1 { v } else { -v });
            }
            if cover != 0 {
                continue;
            }
            // A clause is minimal iff every literal has an allowed
            // witness violating just that literal.
            if clause.iter().all(|&lit| {
                let i = self
                    .cols
                    .iter()
                    .position(|&j| idx[j] + 1 == lit.unsigned_abs() as usize)
                    .unwrap();
                relaxed & if lit > 0 { ones[i] } else { !ones[i] } != 0
            }) {
                clauses.push(clause)
            }
        }
    }
}

fn read(lp: &LinearProgram, end: Instant) -> Option<(Vec<usize>, Vec<Table>)> {
    valid(
        lp.c0 == 0.
            && lp.num_vars <= 20000
            && lp.c.iter().filter(|&&v| v != 0.).count() == 1
            && lp.c.contains(&1.)
            && (0..lp.num_vars).all(|j| lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.)
            && lp.row_val.iter().all(|a| a.abs() <= 10000.)
            && unique_columns(lp),
    )?;
    let mut local = vec![false; lp.num_vars];
    let mut blocks = vec![];
    for i in 0..lp.num_cons {
        let width = lp.row_ptr[i + 1] - lp.row_ptr[i];
        if width <= 4 {
            continue;
        }
        valid(width <= 17)?;
        if lp.uc[i] != 0. {
            continue;
        }
        let j = row(lp, i).find(|&(_, a)| a == 1.)?.0;
        let mut aux = vec![];
        for (v, a) in row(lp, i).filter(|&(v, _)| v != j) {
            valid(a == -1. && lp.c[v] == 0. && !std::mem::replace(&mut local[v], true))?;
            aux.push(v);
        }
        blocks.push(aux);
    }
    let main: Vec<_> = (0..lp.num_vars).filter(|&j| !local[j]).collect();
    valid(!main.is_empty() && !blocks.is_empty() && main.len() <= 2048)?;
    let mut x = vec![0.; lp.num_vars];
    let mut tables = vec![];
    for aux in blocks {
        valid(Instant::now() < end)?;
        let mut cols = vec![];
        let mut checks = vec![vec![]; aux.len()];
        let mut joint = vec![];
        for (k, &j) in aux.iter().enumerate() {
            for i in incident(lp, j) {
                let mut count = 0;
                for (v, _) in row(lp, i) {
                    if local[v] {
                        valid(aux.contains(&v))?;
                        count += 1;
                    } else if !cols.contains(&v) {
                        cols.push(v);
                        valid(cols.len() <= 6)?
                    }
                }
                if count == 1 {
                    checks[k].push(i)
                } else {
                    joint.push(i)
                }
            }
        }
        joint.sort_unstable();
        joint.dedup();
        let accepts = |i: usize, x: &[f64]| {
            let a = row(lp, i).map(|(j, w)| w * x[j]).sum::<f64>();
            // At most 17 terms of magnitude <= 10000. Relax outwards
            // by more than the maximum summation error.
            a >= lp.lc[i] - 1e-7 && a <= lp.uc[i] + 1e-7
        };
        let mut values = vec![];
        for mask in 0..1usize << cols.len() {
            for (k, &v) in cols.iter().enumerate() {
                x[v] = ((mask >> k) & 1) as f64;
            }
            let mut bits = 0;
            let mut ok = true;
            for (k, &j) in aux.iter().enumerate() {
                x[j] = 0.;
                let zero = checks[k].iter().all(|&i| accepts(i, &x));
                x[j] = 1.;
                let one = checks[k].iter().all(|&i| accepts(i, &x));
                valid(!zero || !one)?;
                if !zero && !one {
                    ok = false;
                    break;
                }
                x[j] = f64::from(one);
                if one {
                    bits |= 1 << k
                }
            }
            values.push((ok && joint.iter().all(|&i| accepts(i, &x))).then_some(bits));
        }
        tables.push(Table { cols, aux, values });
    }
    // Any unprojected primary-only constraints are relaxed. The returned
    // point is always evaluated on the complete original matrix.
    Some((main, tables))
}
pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    let (main, tables) = read(lp, end)?;
    let mut idx = vec![0; lp.num_vars];
    for (i, &j) in main.iter().enumerate() {
        idx[j] = i;
    }
    let obj = idx[lp.c.iter().position(|&v| v == 1.)?] as i32 + 1;
    let mut clauses = vec![];
    for table in &tables {
        table.encode(&idx, &mut clauses)
    }
    for price in 0..=1 {
        clauses.push(vec![if price == 0 { -obj } else { obj }]);
        if let Some(model) = projected_cnf(main.len(), &clauses, end)? {
            let mut x = vec![0.; lp.num_vars];
            for (&j, &v) in main.iter().zip(&model) {
                x[j] = f64::from(v)
            }
            for t in &tables {
                let m = t
                    .cols
                    .iter()
                    .enumerate()
                    .fold(0, |m, (i, &v)| m | ((model[idx[v]] as usize) << i));
                let bits = t.values[m]?;
                for (k, &v) in t.aux.iter().enumerate() {
                    x[v] = ((bits >> k) & 1) as f64
                }
            }
            valid(super::super::eval_primal(lp, &x) == (0., price as f64))?;
            return Some(Proposal {
                point: Some(x),
                bound: price as f64,
                iters: 0,
            });
        }
        clauses.pop();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_three_bit_relation_is_preserved_by_prime_clauses() {
        let end = Instant::now() + Duration::from_secs(10);
        for mask in 0..256 {
            let t = Table {
                cols: vec![2, 0, 1],
                aux: vec![],
                values: (0..8).map(|i| (mask >> i & 1 == 1).then_some(0)).collect(),
            };
            let mut cnf = vec![];
            t.encode(&[1, 2, 0], &mut cnf);
            for k in 0..8 {
                let sat = cnf.iter().all(|c| {
                    c.iter()
                        .any(|v| (k >> (v.unsigned_abs() - 1) & 1 == 1) == (*v > 0))
                });
                assert_eq!(sat, mask >> k & 1 == 1);
            }
            let witness = projected_cnf(3, &cnf, end).unwrap();
            assert_eq!(witness.is_some(), mask != 0);
            if let Some(x) = witness {
                let k = x
                    .iter()
                    .enumerate()
                    .fold(0, |a, (i, &v)| a | ((v as usize) << i));
                assert_ne!(mask & (1 << k), 0);
            }
        }
    }
}
