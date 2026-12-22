//! Project binary selections with private absence and isolation charges
//! into small sets of periods. Derive periods from packing incidence.
use super::super::eval_primal;
use super::{Instant, LinearProgram, Proposal, Rng, incident, row, unique_columns, valid};
use std::collections::{BTreeMap, BTreeSet};

struct Group {
    slots: Vec<(usize, usize)>,
    options: Vec<usize>,
    fee: Vec<i32>,
    slack: usize,
    allowed: Vec<Vec<usize>>,
}
struct Isolation {
    vacancy: usize,
    penalty: usize,
    current: Vec<usize>,
    neighbors: Vec<usize>,
}
struct Factor {
    ids: Vec<usize>,
    fee: Vec<i32>,
}
struct Model {
    groups: Vec<Group>,
    factors: Vec<Factor>,
    isolation: Vec<Isolation>,
    size: usize,
}

impl Model {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        valid(
            n <= 12000
                && lp.num_cons <= 12000
                && lp.row_val.len() <= 100000
                && lp.c0 == 0.
                && lp.lx.iter().all(|&v| v == 0.)
                && lp.ux.iter().all(|&v| v == 1.)
                && lp.c.iter().all(|v| v.fract() == 0. && v.abs() <= 100.)
                && lp.row_val.iter().all(|&w| w == 1.)
                && unique_columns(lp),
        )?;
        let mut owner = vec![usize::MAX; n];
        let mut choices = vec![];
        let mut used = vec![false; n];
        let mut packs = vec![];
        let mut isolation = vec![];
        let mut covered = vec![false; lp.num_cons];
        for i in 0..lp.num_cons {
            let (l, u) = (lp.lc[i], lp.uc[i]);
            if l <= 0. && u == f64::INFINITY {
                continue;
            }
            let (xs, ys): (Vec<_>, Vec<_>) =
                row(lp, i).map(|(j, _)| j).partition(|&j| lp.is_int[j]);
            valid(xs.len() <= 16 && choices.len() <= 128 && packs.len() <= 4096)?;
            match ys.as_slice() {
                [] if u == 1. && l <= 0. => packs.push(xs),
                &[y] if l == 1. && lp.c[y] >= 0. && incident(lp, y).count() == 1 => {
                    valid(!xs.is_empty() && (u == f64::INFINITY || (u == 1. && xs.len() == 1)))?;
                    for &j in &xs {
                        valid(owner[j] == usize::MAX)?;
                        owner[j] = choices.len();
                    }
                    used[y] = true;
                    choices.push((xs, y));
                }
                &[y] if l == 1. && u == 1. && lp.c[y] == 0. && incident(lp, y).count() == 2 => {
                    let k = incident(lp, y).find(|&k| k != i)?;
                    valid(lp.lc[k] == 1. && lp.uc[k] == f64::INFINITY && !covered[k])?;
                    covered[k] = true;
                    let mut aux = None;
                    let mut neighbors = vec![];
                    for (j, _) in row(lp, k) {
                        if lp.is_int[j] {
                            neighbors.push(j)
                        } else if j != y {
                            valid(aux.replace(j).is_none())?;
                        }
                    }
                    let p = aux?;
                    valid(lp.c[p] > 0. && incident(lp, p).count() == 1)?;
                    used[p] = true;
                    used[y] = true;
                    packs.push(xs.clone());
                    isolation.push(Isolation {
                        vacancy: y,
                        penalty: p,
                        current: xs,
                        neighbors,
                    });
                }
                [_, _] => continue,
                _ => return None,
            }
        }
        valid(
            !choices.is_empty()
                && choices.len() <= 128
                && !isolation.is_empty()
                && isolation.len() <= 2048,
        )?;
        valid((0..n).all(|j| {
            if lp.is_int[j] {
                owner[j] != usize::MAX
            } else {
                used[j]
            }
        }))?;
        // Columns sharing a packing row denote the same period. Require
        // every implied pairwise exclusion to occur in an original row.
        let mut color: Vec<_> = (0..n).collect();
        let mut pairs = BTreeSet::new();
        for set in &packs {
            for &j in set {
                for &k in set {
                    pairs.insert((j, k));
                }
                let (a, b) = (color[j], color[set[0]]);
                if a != b {
                    for c in &mut color {
                        if *c == a {
                            *c = b
                        }
                    }
                }
            }
        }
        let colors: BTreeSet<_> = (0..n).filter(|&j| lp.is_int[j]).map(|j| color[j]).collect();
        valid((2..=6).contains(&colors.len()))?;
        let size = 1 << colors.len();
        let mut bit = vec![0; n];
        let mut groups = vec![];
        for (xs, slack) in choices {
            let mut mask = 0;
            let mut slots = vec![];
            for j in xs {
                let b = 1 << colors.iter().position(|&c| c == color[j])?;
                valid(b & mask == 0)?;
                bit[j] = b;
                mask |= b;
                slots.push((j, b));
            }
            let options: Vec<_> = (0..size).filter(|&s| s & mask == s).collect();
            let mut fee = vec![0; size];
            fee[0] = lp.c[slack] as i32;
            for &s in &options[1..] {
                fee[s] = slots
                    .iter()
                    .filter(|&&(_, b)| b & s != 0)
                    .map(|&(j, _)| lp.c[j] as i32)
                    .sum();
            }
            groups.push(Group {
                slots,
                allowed: (0..size)
                    .map(|p| options.iter().copied().filter(|s| s & p == 0).collect())
                    .collect(),
                options,
                fee,
                slack,
            });
        }
        let mut tables = BTreeMap::new();
        let ids = |xs: &[usize]| {
            xs.iter()
                .map(|&j| owner[j])
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
        };
        // Merge compatible tables if the additional courses have
        // no available slots in any period referenced by the fee.
        let mut scopes: Vec<_> = isolation
            .iter()
            .map(|r| {
                let mut all = r.current.clone();
                all.extend(&r.neighbors);
                ids(&all)
            })
            .collect();
        scopes.sort_by_key(|s| std::cmp::Reverse(s.len()));
        scopes.dedup();
        for r in &isolation {
            if r.current.is_empty() {
                continue;
            }
            let mut all = r.current.clone();
            all.extend_from_slice(&r.neighbors);
            let set = ids(&all);
            let here = bit[r.current[0]];
            let near = r.neighbors.iter().fold(0, |a, &j| a | bit[j]);
            // Require exact activity for each charged period. Otherwise
            // the union of occupied periods would lose the owner's identity.
            for &k in &set {
                for &(j, b) in &groups[k].slots {
                    valid(
                        (here == b) == r.current.contains(&j)
                            && (near & b != 0) == r.neighbors.contains(&j),
                    )?;
                }
            }
            let set = scopes
                .iter()
                .find(|s| {
                    s.len() > set.len()
                        && set.iter().all(|k| s.contains(k))
                        && s.iter().all(|&k| {
                            set.contains(&k)
                                || groups[k].slots.iter().all(|&(_, b)| b & (here | near) == 0)
                        })
                })
                .cloned()
                .unwrap_or(set);
            let fee = tables.entry(set).or_insert_with(|| vec![0; size]);
            for (s, w) in fee.iter_mut().enumerate() {
                if s & here != 0 && s & near == 0 {
                    *w += lp.c[r.penalty] as i32;
                }
            }
        }
        for set in &packs {
            let g = ids(set);
            if g.len() > 1 && !tables.keys().any(|v| g.iter().all(|k| v.contains(k))) {
                tables.insert(g, vec![0; size]);
            }
        }
        let mut factors = vec![];
        for (ids, fee) in tables {
            for (k, &i) in ids.iter().enumerate() {
                for &j in &ids[..k] {
                    for &(x, b) in &groups[i].slots {
                        for &(y, d) in &groups[j].slots {
                            valid(b != d || pairs.contains(&(x, y)))?;
                        }
                    }
                }
            }
            factors.push(Factor { ids, fee });
        }
        valid(factors.iter().map(|r| r.ids.len()).sum::<usize>() <= 4096)?;
        Some(Self {
            groups,
            factors,
            isolation,
            size,
        })
    }

    fn lift(&self, lp: &LinearProgram, state: &[usize]) -> Option<Vec<f64>> {
        let mut x = vec![0.; lp.num_vars];
        for (g, &s) in self.groups.iter().zip(state) {
            x[g.slack] = f64::from(s == 0);
            for &(j, b) in &g.slots {
                x[j] = f64::from(s & b != 0);
            }
        }
        for r in &self.isolation {
            let empty = r.current.iter().all(|&j| x[j] == 0.);
            x[r.vacancy] = f64::from(empty);
            x[r.penalty] = f64::from(!empty && r.neighbors.iter().all(|&j| x[j] == 0.));
        }
        (eval_primal(lp, &x).0 == 0.).then_some(x)
    }
}

const SCALE: i64 = 1 << 16;
type Table = [i64; 64];
const INF: i64 = 1 << 48;

struct Dual {
    unary: Vec<Table>,
    messages: Vec<Vec<Table>>,
    forward: Vec<Table>,
    back: Table,
    minima: Vec<Table>,
    arg: Vec<Vec<usize>>,
}
impl Dual {
    fn new(m: &Model) -> Self {
        let unary = m
            .groups
            .iter()
            .map(|g| {
                let mut table = [0; 64];
                for &s in &g.options {
                    table[s] = SCALE * g.fee[s] as i64;
                }
                table
            })
            .collect();
        Self {
            unary,
            arg: m.factors.iter().map(|r| vec![0; r.ids.len()]).collect(),
            messages: m
                .factors
                .iter()
                .map(|r| vec![[0; 64]; r.ids.len()])
                .collect(),
            forward: vec![[INF; 64]; m.groups.len() + 1],
            back: [0; 64],
            minima: vec![[0; 64]; m.groups.len()],
        }
    }
    // Move all incident unary prices into this factor, then move a
    // fraction of its conditional minima back to every variable. This
    // preserves the objective for every consistent pattern assignment.
    fn update(&mut self, m: &Model, k: usize) -> Option<i64> {
        let r = &m.factors[k];
        let msg = &mut self.messages[k];
        self.forward[0][0] = 0;
        for (i, &j) in r.ids.iter().enumerate() {
            let g = &m.groups[j];
            for &s in &g.options {
                msg[i][s] += self.unary[j][s];
                // With at most 128 summands per DP state and 4096
                // messages, keep all exact sums below the sentinel.
                valid(msg[i][s].abs() <= (1 << 34))?;
            }
            let (left, right) = self.forward.split_at_mut(i + 1);
            right[0].fill(INF);
            for (p, &v) in left[i][..m.size].iter().enumerate() {
                if v == INF {
                    continue;
                }
                for &s in &g.allowed[p] {
                    right[0][p | s] = right[0][p | s].min(v + msg[i][s]);
                }
            }
        }
        for (p, &v) in r.fee.iter().enumerate() {
            self.back[p] = SCALE * v as i64;
        }
        // Recover one minimizing assignment before computing the
        // minimum conditional cost for each group and pattern.
        let mut z = (0..m.size)
            .min_by_key(|&p| self.forward[r.ids.len()][p] + self.back[p])
            .unwrap();
        for (i, &j) in r.ids.iter().enumerate().rev() {
            let b = m.groups[j]
                .options
                .iter()
                .copied()
                .find(|&s| {
                    s & z == s && self.forward[i][s ^ z] + msg[i][s] == self.forward[i + 1][z]
                })
                .unwrap();
            self.arg[k][i] = b;
            z ^= b;
        }
        for (i, &j) in r.ids.iter().enumerate().rev() {
            let mut prev = [INF; 64];
            self.minima[i].fill(INF);
            for (p, &v) in self.forward[i][..m.size].iter().enumerate() {
                if v == INF {
                    continue;
                }
                for &s in &m.groups[j].allowed[p] {
                    let z = self.back[p | s] + msg[i][s];
                    prev[p] = prev[p].min(z);
                    self.minima[i][s] = self.minima[i][s].min(z + v);
                }
            }
            self.back = prev;
        }
        let floor = self.back[0];
        for (i, &j) in r.ids.iter().enumerate() {
            for &s in &m.groups[j].options {
                let share = (self.minima[i][s] - floor) / r.ids.len() as i64;
                msg[i][s] -= share;
                self.unary[j][s] = share;
            }
        }
        // No tuple loses more than its excess above floor. A minimizing
        // tuple loses zero. Thus the new factor minimum is exactly floor.
        Some(floor)
    }
    fn price(&mut self, m: &Model, end: Instant) -> i64 {
        // Periodically raise the prices of locally popular choices,
        // centered by their frequency across all copies of a group.
        // Leave a quiet phase for local minima to settle. The bound
        // uses only complete repricings, regardless of the step rule.
        let mut count = vec![0i64; m.groups.len()];
        for r in &m.factors {
            for &j in &r.ids {
                count[j] += 1;
            }
        }
        let mut freq = vec![[0i64; 64]; m.groups.len()];
        let mut best = m
            .groups
            .iter()
            .map(|g| *g.fee.iter().min().unwrap() as i64 * SCALE)
            .sum::<i64>();
        'sweeps: for sweep in 0usize..4000 {
            if sweep > 0 && sweep % 400 < 360 {
                let step = SCALE * 9 / (60 + sweep as i64);
                freq.fill([0; 64]);
                for (r, choice) in m.factors.iter().zip(&self.arg) {
                    for (&j, &v) in r.ids.iter().zip(choice) {
                        freq[j][v] += step;
                    }
                }
                for ((r, msg), choice) in m.factors.iter().zip(&mut self.messages).zip(&self.arg) {
                    for (i, &j) in r.ids.iter().enumerate() {
                        for &s in &m.groups[j].options {
                            let delta = i64::from(choice[i] == s) * step - freq[j][s] / count[j];
                            msg[i][s] += delta;
                            self.unary[j][s] -= delta;
                        }
                    }
                }
            }
            let mut total = 0i64;
            for k in 0..m.factors.len() {
                let i = if sweep % 2 == 0 {
                    k
                } else {
                    m.factors.len() - 1 - k
                };
                if k.is_multiple_of(32) && Instant::now() >= end {
                    break 'sweeps;
                }
                let Some(floor) = self.update(m, i) else {
                    break 'sweeps;
                };
                total += floor;
            }
            total += m
                .groups
                .iter()
                .enumerate()
                .map(|(i, g)| g.options.iter().map(|&s| self.unary[i][s]).min().unwrap())
                .sum::<i64>();
            best = best.max(total);
        }
        // Integral binary choices force integral vacancies. The
        // cheapest continuous slacks are also zero or one.
        -(-best).div_euclid(SCALE)
    }
}

impl Model {
    fn search(&self, rng: &mut Rng, end: Instant) -> Vec<usize> {
        let mut links = vec![vec![]; self.groups.len()];
        for r in &self.factors {
            for &j in &r.ids {
                links[j].push(r);
            }
        }
        let mut state = vec![0usize; self.groups.len()];
        let mut value: i32 = self.groups.iter().map(|g| g.fee[0]).sum();
        let mut clashes = 0;
        let mut best = value;
        let mut answer = state.clone();
        let mut temp = 1.;
        let mut pressure = 1;
        let mut beta = 1.;
        // Restart from the best assignment. Soften isolation
        // penalties early in each cycle, then restore full prices.
        let period = 20000;
        for step in 0..40_000_000 {
            if step > 0 && step % period == 0 {
                state.clone_from(&answer);
                clashes = 0;
                value = best;
            }
            if step % 2048 == 0 {
                if Instant::now() >= end {
                    break;
                }
                let t = (step % period) as f64 / period as f64;
                temp = if step < period { 2.0 } else { 1.0 } * 0.12f64.powf(t);
                beta = 0.15 + 0.85 * (t * 2.).min(1.);
                pressure = if t < 0.6 { 2 } else { 10 };
            }
            let i = rng.index(state.len());
            let g = &self.groups[i];
            let old = state[i];
            let new = if rng.unit() < 0.5 {
                old ^ g.slots[rng.index(g.slots.len())].1
            } else if rng.unit() < 0.25 {
                0
            } else {
                g.options[rng.index(g.options.len())]
            };
            if old == new {
                continue;
            }
            let base = g.fee[new] - g.fee[old];
            let mut cost = base;
            let mut hard = 0;
            for r in &links[i] {
                let mut mask = 0;
                for &j in &r.ids {
                    if j != i {
                        mask |= state[j];
                    }
                }
                cost += r.fee[mask | new] - r.fee[mask | old];
                hard += (mask & new).count_ones() as i32 - (mask & old).count_ones() as i32;
            }
            let delta = (base + pressure * hard) as f64 + beta * (cost - base) as f64;
            if delta <= 0. || rng.unit() < (-delta / temp).exp() {
                state[i] = new;
                value += cost;
                clashes += hard;
                if clashes == 0 && value < best {
                    best = value;
                    answer.clone_from(&state);
                }
            }
        }
        answer
    }
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Proposal> {
    let m = Model::read(lp)?;
    let now = Instant::now();
    let bound = Dual::new(&m).price(&m, now + end.saturating_duration_since(now) / 2);
    let state = m.search(rng, end);
    Some(Proposal {
        point: m.lift(lp, &state),
        bound: bound as f64,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "Minimize
 obj: 2 a + 2 b + 3 c + 3 d + 5 p + 5 q + 2 s + 2 t
Subject To
 a + b + p >= 1
 c + d + q >= 1
 a + c + y = 1
 b + d + z = 1
 b + d + y + s >= 1
 a + c + z + t >= 1
Bounds
 0 <= p <= 1
 0 <= q <= 1
 0 <= s <= 1
 0 <= t <= 1
 0 <= y <= 1
 0 <= z <= 1
Binary
 a b c d
End";
    #[test]
    fn projected_charges_match_all_original_binary_completions() {
        let mut lp = crate::lp_fmt::parse(SAMPLE).unwrap().lp;
        let mut rng = Rng(77);
        for _ in 0..10 {
            for j in 0..lp.num_vars {
                if lp.is_int[j] {
                    lp.c[j] = rng.index(12) as f64 - 3.;
                }
            }
            let m = Model::read(&lp).unwrap();
            let mut best = f64::INFINITY;
            for bits in 0..1 << lp.num_vars {
                let x: Vec<_> = (0..lp.num_vars)
                    .map(|j| f64::from(bits & (1 << j) != 0))
                    .collect();
                let (err, z) = eval_primal(&lp, &x);
                if err == 0. {
                    best = best.min(z);
                }
            }
            let mut projected = i32::MAX;
            for a in 0..4 {
                for b in 0..4 {
                    let point = m.lift(&lp, &[a, b]);
                    if a & b != 0 {
                        assert!(point.is_none());
                        continue;
                    }
                    let price = m.groups[0].fee[a] + m.groups[1].fee[b] + m.factors[0].fee[a | b];
                    assert_eq!(eval_primal(&lp, &point.unwrap()).1, price as f64);
                    projected = projected.min(price);
                }
            }
            assert_eq!(projected as f64, best);
            let mut dual = Dual::new(&m);
            assert_eq!(dual.update(&m, 0), Some(projected as i64 * SCALE));
            assert!(Dual::new(&m).price(&m, Instant::now()) <= projected as i64);
        }
    }
    #[test]
    fn reject_ambiguous_neighbor_coverage() {
        let lp = crate::lp_fmt::parse(&SAMPLE.replace("b + d + y + s", "b + y + s"))
            .unwrap()
            .lp;
        assert!(Model::read(&lp).is_none());
    }
}
