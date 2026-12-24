//! Two-division schedules. Alternate along two rounds of a matching
//! to preserve the opponent multiset and every team/round equation.
mod layout;
use super::{LinearProgram, MipResult, Status};
use crate::Rng;
use crate::time::Instant;

struct League {
    n: usize,
    days: usize,
    special: u32,
    bans: Vec<u32>,
    cost: usize,
    lower: u32,
    idle_caps: Vec<(u32, u32)>,
}

impl League {
    // Each team's contiguous block lists its home fixtures in opponent
    // order (self omitted), followed by its bye indicators.
    fn start(&self, a: usize, b: usize) -> usize {
        3 + (a * self.n
            + if a == b {
                self.n - 1
            } else {
                b - usize::from(b > a)
            })
            * self.days
    }
    fn detect(lp: &LinearProgram) -> Option<Self> {
        let m = lp.num_vars;
        if !(100..=10000).contains(&m)
            || lp.num_cons > 20000
            || lp.c0 != 0.
            || lp.is_int[..3].contains(&true)
            || (3..m).any(|j| !lp.is_int[j] || lp.lx[j] != 0. || lp.ux[j] != 1. || lp.c[j] != 0.)
        {
            return None;
        }
        let row =
            |i: usize| (lp.row_ptr[i]..lp.row_ptr[i + 1]).map(|k| (lp.col_idx[k], lp.row_val[k]));
        let mut exact = std::collections::HashSet::new();
        let mut definitions = [None; 3];
        let mut exclusions = vec![];
        let mut covers = vec![];
        for i in 0..lp.num_cons {
            if lp.lc[i] == 1. && lp.uc[i] == 1. && row(i).all(|(_, v)| v == 1.) {
                exact.insert(row(i).map(|(j, _)| j).collect::<Vec<_>>());
            } else if lp.lc[i] == 0. && lp.uc[i] == 0. {
                let (j, v) = row(i).next()?;
                if j < 3 && v == -1. && row(i).skip(1).all(|(j, v)| j >= 3 && v == 1.) {
                    definitions[j] = Some(i);
                }
            } else if lp.uc[i] == 0. && row(i).all(|(j, v)| j < 3 && v == 1.) {
                exclusions.extend(row(i).map(|(j, _)| j));
            } else if lp.lc[i] == 1. {
                covers.push(i);
            }
        }
        let cost = (0..3).find(|j| !exclusions.contains(j))?;
        if lp.c[cost] != 1. || exclusions.len() != 2 || exclusions[0] == exclusions[1] {
            return None;
        }
        // Two nonnegative counts sum to at most zero. Every column
        // they count is forbidden and neither contributes to cost.
        let mut banned = vec![false; m];
        for j in exclusions {
            for (k, _) in row(definitions[j]?).skip(1) {
                banned[k] = true;
            }
        }
        let n = (4..=16).step_by(4).find(|&n| {
            (m - 3).is_multiple_of(n * n)
                && (n.max(6)..=30).contains(&((m - 3) / (n * n)))
                && exact.iter().any(|r| r.len() == 2 * n - 1)
        })?;
        let days = (m - 3) / (n * n);
        let mut plan = Self {
            n,
            days,
            special: 0,
            bans: vec![0; n * n],
            cost,
            lower: 0,
            idle_caps: vec![],
        };
        // Read shared idle-window budgets from the first team.
        // These penalties guide search only. The original rows decide
        // whether the candidate may be reported.
        let idle = plan.start(0, 0);
        for (i, &upper) in lp.uc.iter().enumerate() {
            if upper >= 0.
                && upper < days as f64
                && row(i).all(|(j, v)| (idle..idle + days).contains(&j) && v == 1.)
            {
                let mask = row(i).fold(0u32, |r, (j, _)| r | (1 << (j - idle)));
                if mask.count_ones() > 2 {
                    plan.idle_caps.push((mask, upper as u32));
                }
            }
        }
        let paid = row(definitions[cost]?)
            .skip(1)
            .map(|(j, _)| j)
            .collect::<Vec<_>>();
        let mut charged = vec![];
        for t in 0..days {
            if paid.contains(&(plan.start(0, 0) + t)) {
                plan.special |= 1 << t;
                charged.extend((0..n).map(|a| plan.start(a, a) + t));
            }
        }
        charged.sort_unstable();
        if paid != charged || paid.is_empty() {
            return None;
        }
        let mut neighbors = vec![vec![0u32; n]; days];
        let byes = days.checked_sub(n + n / 2 - 2)?;
        for a in 0..n {
            for t in 0..days {
                let mut slot = vec![];
                for b in 0..n {
                    slot.push(plan.start(a, b) + t);
                    if b != a {
                        slot.push(plan.start(b, a) + t);
                    }
                }
                slot.sort_unstable();
                if !exact.contains(&slot) {
                    return None;
                }
            }
            for b in 0..n {
                if a == b {
                    continue;
                }
                let home = plan.start(a, b);
                let away = plan.start(b, a);
                let mut required = (home..home + days).collect::<Vec<_>>();
                let single = a / (n / 2) != b / (n / 2);
                if single {
                    required.extend(away..away + days);
                    required.sort_unstable();
                }
                if !exact.contains(&required) {
                    return None;
                }
                // Slots minus required games fixes total byes. A cover
                // whose bye terms alone cannot reach one forces the
                // unique meeting into its support, excluding later dates.
                let mut mask = (1u32 << days) - 1;
                if single {
                    let idle = plan.start(a, a);
                    for &i in &covers {
                        let mut support = 0;
                        let valid = row(i).all(|(j, v)| {
                            if (idle..idle + days).contains(&j) {
                                return v >= 0. && v * (byes as f64) < 1. - 1e-6;
                            }
                            if v != 1.
                                || !((home..home + days).contains(&j)
                                    || (away..away + days).contains(&j))
                            {
                                return false;
                            }
                            support |= 1 << ((j - 3) % days);
                            true
                        });
                        if valid {
                            mask &= support;
                        }
                    }
                }
                for (t, adj) in neighbors.iter_mut().enumerate() {
                    if banned[home + t] && banned[away + t] {
                        plan.bans[a * n + b] |= 1 << t;
                    } else if mask >> t & 1 != 0 {
                        adj[a] |= 1 << b;
                    }
                }
            }
        }
        // Every active member of S needs a distinct opponent in N(S).
        for (t, adj) in neighbors.iter().enumerate() {
            if plan.special >> t & 1 == 0 {
                continue;
            }
            let mut union = vec![0u32; 1 << n];
            let mut deficit = 0;
            for s in 1usize..1 << n {
                union[s] = union[s & (s - 1)] | adj[s.trailing_zeros() as usize];
                deficit = deficit.max(s.count_ones().saturating_sub(union[s].count_ones()));
            }
            plan.lower += deficit;
        }
        Some(plan)
    }

    fn energy(&self, a: usize, team: &[i8]) -> i32 {
        let (mut home, mut away, mut idle, mut seen) = (0u32, 0u32, 0u32, 0u32);
        let mut e = 0;
        for (t, &y) in team.iter().enumerate() {
            if y == 0 {
                idle |= 1 << t;
                continue;
            }
            let b = y.unsigned_abs() as usize - 1;
            if self.bans[a * self.n + b] >> t & 1 != 0 {
                e += 5;
            }
            if seen >> b & 1 == 0 {
                e += 3 * (t + 1).saturating_sub(idle.count_ones() as usize + self.n) as u32;
            }
            seen |= 1 << b;
            if y > 0 {
                home |= 1 << t;
            } else {
                away |= 1 << t;
            }
        }
        e += 4 * (idle & (idle >> 1)).count_ones() + 2 * (idle & self.special).count_ones();
        for &(mask, limit) in &self.idle_caps {
            e += 5 * u32::from((idle & mask).count_ones() > limit);
        }
        // Prefer alternating venues and avoid long gaps between
        // home games or between away games.
        for x in [home, away] {
            e += 2 * (x & (x >> 1) & (x >> 2) & (x >> 3)).count_ones();
            for t in 0..self.days - 4 {
                e += u32::from(((x >> t) & 31).count_ones() > 3);
            }
            for t in 0..self.days - 5 {
                e += u32::from((x >> t) & 63 == 0);
            }
        }
        e as i32
    }

    fn seed(&self) -> Vec<Vec<i8>> {
        let n = self.n;
        let mut x = vec![vec![0i8; self.days]; n];
        for (size, start) in [(n, 0), (n / 2, n - 1)] {
            for k in (0..n).step_by(size) {
                for t in 0..size - 1 {
                    for i in 0..size / 2 {
                        let mut a = k + (t + i) % (size - 1);
                        let mut b = k + if i == 0 {
                            size - 1
                        } else {
                            (t + size - 1 - i) % (size - 1)
                        };
                        if x[a].contains(&(b as i8 + 1)) {
                            std::mem::swap(&mut a, &mut b);
                        }
                        x[a][start + t] = b as i8 + 1;
                        x[b][start + t] = -1 - a as i8;
                    }
                }
            }
        }
        x
    }
}

pub(super) fn solve(lp: &LinearProgram, end: Option<Instant>) -> Option<MipResult> {
    let (plan, map) = if let Some(plan) = League::detect(lp) {
        (plan, None)
    } else {
        let map = layout::recover(lp)?;
        let reordered = layout::reorder(lp, &map)?;
        (League::detect(&reordered)?, Some(map))
    };
    let original = |j: usize| map.as_ref().map_or(j, |order| order[j]);
    let n = plan.n;
    let mut rng = Rng(1);
    let mut x = plan.seed();
    let mut scores: Vec<_> = x
        .iter()
        .enumerate()
        .map(|(a, r)| plan.energy(a, r))
        .collect();
    let mut total: i32 = scores.iter().sum();
    let mut next = [0; 16];
    for rep in 0..10 {
        for step in 0..180000 {
            if step % 1024 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let a = rng.index(n);
            let t = rng.index(plan.days);
            let s = rng.index(plan.days);
            let y = x[a][t];
            let flip = rng.index(3) == 0;
            let mut mask = 1u32 << a;
            if flip {
                if y == 0 {
                    continue;
                }
                mask |= 1 << (y.unsigned_abs() - 1);
            } else {
                if x[a][t] == x[a][s] {
                    continue;
                }
                for mut k in [t, s] {
                    let mut v = a;
                    while x[v][k] != 0 {
                        v = x[v][k].unsigned_abs() as usize - 1;
                        if mask >> v & 1 != 0 {
                            break;
                        }
                        mask |= 1 << v;
                        k ^= t ^ s;
                    }
                }
            }
            let change = |x: &mut Vec<Vec<i8>>| {
                let mut m = mask;
                while m != 0 {
                    let i = m.trailing_zeros() as usize;
                    if flip {
                        let v = x[i][t];
                        if let Some(j) = x[i].iter().position(|&u| u == -v) {
                            x[i][j] = v;
                        }
                        x[i][t] = -v;
                    } else {
                        x[i].swap(t, s);
                    }
                    m &= m - 1;
                }
            };
            change(&mut x);
            let mut m = mask;
            let mut delta = 0;
            while m != 0 {
                let i = m.trailing_zeros() as usize;
                next[i] = plan.energy(i, &x[i]);
                delta += next[i] - scores[i];
                m &= m - 1;
            }
            let temp = if rep == 0 { 5. } else { 2.3 } * (-3.3 * step as f64 / 180000.).exp();
            if delta > 0 && rng.unit() > (-f64::from(delta) / temp).exp() {
                change(&mut x);
                continue;
            }
            total += delta;
            let mut m = mask;
            while m != 0 {
                let i = m.trailing_zeros() as usize;
                scores[i] = next[i];
                m &= m - 1;
            }
            if total == 2 * plan.lower as i32 {
                let mut point = vec![0.; lp.num_vars];
                point[original(plan.cost)] = plan.lower as f64;
                for (i, team) in x.iter().enumerate() {
                    for (j, &v) in team.iter().enumerate() {
                        if v >= 0 {
                            point[original(
                                plan.start(i, if v == 0 { i } else { v as usize - 1 }) + j,
                            )] = 1.;
                        }
                    }
                }
                // Decimal encodings of fractional coefficients can
                // leave a tiny residual. Use the normal incumbent gate.
                let mut r = MipResult::unknown(lp.num_vars);
                r.offer(lp, point);
                if r.primal_obj == plan.lower as f64 {
                    r.dual_bound = r.primal_obj;
                    r.status = Status::Optimal;
                    r.nodes = 1;
                    return Some(r);
                }
                return None;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hall_deficiency_needs_blocked_games_in_both_orientations() {
        let plan = League {
            n: 4,
            days: 7,
            bans: vec![],
            special: 1,
            cost: 0,
            lower: 0,
            idle_caps: vec![],
        };
        let mut terms = vec![];
        let mut lo = vec![];
        let mut hi = vec![];
        let mut add = |l, u, js: Vec<usize>, aux: Option<usize>| {
            let r = lo.len();
            lo.push(l);
            hi.push(u);
            terms.extend(js.into_iter().map(|j| (r, j, 1.)));
            if let Some(j) = aux {
                terms.push((r, j, -1.));
            }
        };
        let inf = f64::INFINITY;
        add(-inf, 0., vec![1, 2], None);
        add(0., 0., (0..4).map(|a| plan.start(a, a)).collect(), Some(0));
        for (j, a) in [(1, 0), (2, 1)] {
            let mut banned = vec![];
            for b in 0..4 {
                if a != b {
                    banned.push(plan.start(a, b));
                    banned.push(plan.start(b, a));
                }
            }
            add(0., 0., banned, Some(j));
        }
        for a in 0..4 {
            for t in 0..plan.days {
                let mut cols = vec![plan.start(a, a) + t];
                for b in 0..4 {
                    if a != b {
                        cols.extend([plan.start(a, b) + t, plan.start(b, a) + t]);
                    }
                }
                add(1., 1., cols, None);
            }
            for b in 0..4 {
                if b == a {
                    continue;
                }
                let mut cols: Vec<_> = (0..plan.days).map(|t| plan.start(a, b) + t).collect();
                if a / 2 != b / 2 {
                    cols.extend((0..plan.days).map(|t| plan.start(b, a) + t));
                }
                add(1., 1., cols, None);
            }
        }
        let mut lp = LinearProgram::from_triplets(
            115,
            lo.len(),
            0.,
            [vec![1., 10., 10.], vec![0.; 112]].concat(),
            vec![0.; 115],
            vec![1.; 115],
            lo,
            hi,
            [vec![false; 3], vec![true; 112]].concat(),
            vec![],
            terms,
        );
        assert_eq!(League::detect(&lp).unwrap().lower, 2);
        lp.uc[0] = 1.;
        assert!(League::detect(&lp).is_none());
    }
}
