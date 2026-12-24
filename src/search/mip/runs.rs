//! Primal-only dynamic programming for gated flow chains with shared
//! packing constraints. Restrict each supply to a consecutive run of
//! service arcs, then stop. Bypasses are omitted, so even a complete
//! search here has no implications for the global dual.
use super::LinearProgram;
use crate::time::Instant;
use std::collections::HashMap;

const GROUPS: usize = 12;
type State = [u8; GROUPS];
struct Run {
    replaces: Option<usize>,
    vars: Vec<usize>,
    weight: f64,
    cost: f64,
    price: f64,
    len: u8,
}

struct Stage {
    choices: Vec<Vec<Run>>,
    cap: f64,
    reward: f64,
}
struct Label {
    score: f64,
    from: usize,
    pick: State,
    state: State,
}

struct Network {
    stages: Vec<Stage>,
    baseline: Vec<usize>,
    base: f64,
}

impl Network {
    fn detect(lp: &LinearProgram, prices: &[f64], end: Option<Instant>) -> Option<Self> {
        if lp.num_vars > 12000 || lp.num_cons > 12000 {
            return None;
        }
        let row =
            |i: usize| (lp.row_ptr[i]..lp.row_ptr[i + 1]).map(|k| (lp.col_idx[k], lp.row_val[k]));
        let mut stages = vec![];
        let mut gate = vec![None; lp.num_vars];
        let mut cover = vec![None; lp.num_vars];
        let mut target = vec![None; lp.num_vars];
        let mut sources = vec![];
        for i in 0..lp.num_cons {
            if end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            if lp.lc[i] == 1. && lp.uc[i] == 1. && row(i).all(|(j, v)| !lp.is_int[j] && v == 1.) {
                for (j, _) in row(i) {
                    cover[j] = Some(i);
                }
            } else if lp.uc[i] > 0.
                && lp.uc[i].is_finite()
                && row(i).all(|(j, v)| lp.is_int[j] && v > 0.)
            {
                let mut reward = 0_f64;
                let mut patterns = vec![(0., 0.)];
                if lp.row_ptr[i + 1] - lp.row_ptr[i] > 18 || stages.len() >= 32 {
                    return None;
                }
                for (j, w) in row(i) {
                    gate[j] = Some((stages.len(), w));
                    for k in 0..patterns.len() {
                        let (a, p) = patterns[k];
                        if a + w <= lp.uc[i] + 1e-8 {
                            reward = reward.max(p + prices[j]);
                            patterns.push((a + w, p + prices[j]));
                        }
                    }
                }
                stages.push(Stage {
                    cap: lp.uc[i],
                    reward,
                    choices: vec![],
                });
            } else if lp.uc[i] == lp.lc[i] && matches!(lp.uc[i], 0. | -1.) {
                if lp.uc[i] == -1. {
                    sources.push((i, None));
                }
                for (j, v) in row(i) {
                    if v == 1. {
                        if lp.is_int[j] {
                            sources.push((i, Some(j)));
                        } else {
                            target[j] = Some(i);
                        }
                    }
                }
            } else {
                return None;
            }
        }
        let n = stages.len();
        if n < 2 {
            return None;
        }
        let mut successor = vec![None; lp.num_cons];
        let mut at = vec![None; lp.num_cons];
        let mut start = vec![];
        let mut baseline = vec![];
        let mut options = vec![];
        let mut base = lp.c0;
        let stop = |i| {
            row(i)
                .find(|&(j, v)| v == -1. && target[j].is_none() && cover[j].is_none())
                .map(|(j, _)| j)
        };
        for (mut i, y) in sources {
            if options.len() > 32000 || end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let (t, weight, price, mut cost, mut vars, replaces) = if let Some(j) = y {
                let (t, w) = gate[j]?;
                (t, w, prices[j], lp.c[j], vec![j], None)
            } else {
                let j = stop(i)?;
                base += lp.c[j];
                baseline.push(j);
                (0, 0., 0., -lp.c[j], vec![], Some(j))
            };
            let mut prev: Option<usize> = None;
            let mut first = 0;
            for u in t..n {
                let Some((j, _)) = row(i).find(|&(j, v)| v == -1. && cover[j].is_some()) else {
                    break;
                };
                let k = cover[j]?;
                if at[k].replace(u).is_some_and(|v| v != u) {
                    return None;
                }
                if let Some(p) = prev {
                    if successor[p].replace(k).is_some_and(|v| v != k) {
                        return None;
                    }
                } else {
                    first = k;
                    if u == 0 && !start.contains(&k) {
                        start.push(k);
                    }
                }
                prev = Some(k);
                vars.push(j);
                cost += lp.c[j];
                i = target[j]?;
                if let Some(last) = stop(i) {
                    let mut path = vars.clone();
                    path.push(last);
                    options.push((
                        first,
                        t,
                        Run {
                            vars: path,
                            replaces,
                            cost: cost + lp.c[last],
                            price,
                            weight,
                            len: (u + 1 - t) as u8,
                        },
                    ));
                }
            }
        }
        let m = start.len();
        if !(2..=GROUPS).contains(&m) {
            return None;
        }
        let mut group = vec![None; lp.num_cons];
        for (g, &first) in start.iter().enumerate() {
            let mut id = first;
            for (t, stage) in stages.iter_mut().enumerate() {
                if t > 0 {
                    id = successor[id]?;
                }
                if group[id].replace(g).is_some() {
                    return None;
                }
                stage.choices.push(vec![]);
            }
        }
        for (k, t, r) in options {
            stages[t].choices[group[k]?].push(r);
        }
        Some(Self {
            stages,
            baseline,
            base,
        })
    }

    // Charge each run its gate price and subtract the improvement in
    // shortest remaining path cost. Along any complete chain these suffix
    // terms telescope. Return the offset used to scale the search window.
    fn reprice(&mut self) -> Option<f64> {
        let mut base = self.base;
        let stages = &mut self.stages;
        let n = stages.len();
        let mut suffix = vec![[0.; GROUPS]; n + 1];
        for (t, s) in stages.iter_mut().enumerate().rev() {
            for (g, opts) in s.choices.iter_mut().enumerate() {
                let mut value = f64::INFINITY;
                for a in opts.iter_mut() {
                    a.cost += suffix[t + a.len as usize][g] + a.price;
                    value = value.min(a.cost);
                }
                if !value.is_finite() {
                    return None;
                }
                suffix[t][g] = value;
                for a in opts.iter_mut() {
                    a.cost -= value;
                }
                opts.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            }
            base -= s.reward;
        }
        base += suffix[0].iter().sum::<f64>();
        Some(base)
    }

    fn search(mut self, nvars: usize, end: Option<Instant>) -> Option<Vec<f64>> {
        let base = self.reprice()?;
        let stages = &self.stages;
        let n = stages.len();
        // Only the first uncovered period of each group affects the future.
        // Keep one cheapest predecessor per state and backtrack at the end.
        let mut layers = vec![vec![Label {
            score: 0.,
            from: 0,
            pick: [0; GROUPS],
            state: [0; GROUPS],
        }]];
        for (t, s) in stages.iter().enumerate() {
            if end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let mut layer = Layer {
                stage: s,
                labels: vec![],
                map: HashMap::new(),
                limit: base.abs() * 0.004,
                work: 0,
                end,
            };
            for (from, r) in layers.last()?.iter().enumerate() {
                let mut due = vec![];
                let mut credit = 0.;
                let mut load = 0.;
                for (g, opts) in s.choices.iter().enumerate() {
                    if r.state[g] == t as u8 {
                        let price = opts.iter().map(|a| a.price).fold(0., f64::max);
                        credit += price;
                        load += opts.iter().map(|a| a.weight).fold(f64::INFINITY, f64::min);
                        due.push((g, price));
                    }
                }
                if load <= s.cap + 1e-8 {
                    let mut next = Label {
                        from,
                        state: r.state,
                        score: r.score,
                        pick: [0; GROUPS],
                    };
                    // Remaining groups may earn at most their individual
                    // maximum prices against this stage's packing reward.
                    layer.extend(&due, &mut next, 0., s.reward - credit)?;
                }
            }
            if layer.labels.is_empty() {
                return None;
            }
            layers.push(layer.labels);
        }
        let mut x = vec![0.; nvars];
        for j in self.baseline {
            x[j] = 1.;
        }
        let mut id = 0;
        for t in (0..n).rev() {
            let label = &layers[t + 1][id];
            for (g, &p) in label.pick.iter().enumerate() {
                if p == 0 {
                    continue;
                }
                let a = &stages[t].choices[g][p as usize - 1];
                if let Some(j) = a.replaces {
                    x[j] = 0.;
                }
                for &j in &a.vars {
                    x[j] = 1.;
                }
            }
            id = label.from;
        }
        Some(x)
    }
}

struct Layer<'a> {
    stage: &'a Stage,
    labels: Vec<Label>,
    map: HashMap<State, usize>,
    limit: f64,
    work: usize,
    end: Option<Instant>,
}
impl Layer<'_> {
    fn extend(
        &mut self,
        due: &[(usize, f64)],
        next: &mut Label,
        weight: f64,
        penalty: f64,
    ) -> Option<()> {
        self.work += 1;
        if self.work.is_multiple_of(4096)
            && (self.work > 20_000_000
                || self.labels.len() > 150000
                || self.end.is_some_and(|d| Instant::now() >= d))
        {
            return None;
        }
        let Some((&(g, p), rest)) = due.split_first() else {
            let id = *self.map.entry(next.state).or_insert(self.labels.len());
            let new = Label {
                score: next.score + penalty,
                ..*next
            };
            if id == self.labels.len() {
                self.labels.push(new);
            } else if self.labels[id].score > new.score {
                self.labels[id] = new;
            }
            return Some(());
        };
        for (k, a) in self.stage.choices[g].iter().enumerate() {
            if next.score + a.cost > self.limit {
                break;
            }
            let w = weight + a.weight;
            let delta = penalty + p - a.price;
            if next.score + a.cost + delta > self.limit || w > self.stage.cap + 1e-8 {
                continue;
            }
            next.pick[g] = u8::try_from(k + 1).ok()?;
            next.state[g] += a.len;
            next.score += a.cost;
            self.extend(rest, next, w, delta)?;
            next.score -= a.cost;
            next.state[g] -= a.len;
        }
        Some(())
    }
}

pub(super) fn priced(
    orig: &LinearProgram,
    map: &[usize],
    pool: &LinearProgram,
    y: &[f64],
    deadline: Option<Instant>,
) -> Option<Vec<f64>> {
    let mut prices = vec![0.; orig.num_vars];
    for (i, &v) in y.iter().enumerate().take(pool.num_cons) {
        let r = pool.row_ptr[i]..pool.row_ptr[i + 1];
        if v < 0. && r.clone().all(|k| pool.is_int[pool.col_idx[k]]) {
            for k in r {
                prices[map[pool.col_idx[k]]] -= v * pool.row_val[k];
            }
        }
    }
    let end = deadline.map(|d| {
        let now = Instant::now();
        now + (d.saturating_duration_since(now) / 5).min(std::time::Duration::from_millis(200))
    });
    let x = Network::detect(orig, &prices, end)?.search(orig.num_vars, end)?;
    if super::eval_primal(orig, &x).0 > 1e-7 {
        return None;
    }
    Some(map.iter().map(|&j| x[j]).collect())
}
