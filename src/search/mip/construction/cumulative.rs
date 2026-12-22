//! Recover rectangular loads from exact-one decisions and a telescoping
//! inventory equation. A relocation only changes the two exposed ends.
use super::{
    Instant, LinearProgram, Proposal, Rng, incident, matches_row, row, unique_columns, valid,
};

mod price;
struct Job {
    start: usize,
    delay: usize,
    first: usize,
    choices: Vec<usize>,
    demand: i32,
    duration: usize,
}
struct Schedule {
    capacity: i32,
    levels: Vec<usize>,
    jobs: Vec<Job>,
}

impl Schedule {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let n = lp.c.iter().filter(|&&v| v != 0.).count();
        valid(
            lp.c0 == 0.
                && (4..=500).contains(&n)
                && lp.num_cons > 3 * n
                && lp.num_cons - 3 * n <= 10000
                && lp.c.iter().all(|&v| v == 0. || v == 1.)
                && unique_columns(lp),
        )?;
        let mut groups = vec![];
        let mut next = vec![None; lp.num_vars];
        let mut root = None;
        for i in 0..lp.num_cons {
            if lp.lc[i] == 1. && lp.uc[i] == 1. {
                valid(
                    row(lp, i)
                        .all(|(j, a)| lp.is_int[j] && a == 1. && lp.lx[j] == 0. && lp.ux[j] == 1.),
                )?;
                groups.push(i);
            }
            if lp.lc[i] != 0. || lp.uc[i] != 0. {
                continue;
            }
            let mut continuous = row(lp, i).filter(|&(j, _)| !lp.is_int[j]);
            let Some((j, a)) = continuous.next() else {
                continue;
            };
            if let Some((k, b)) = continuous.next() {
                valid(continuous.next().is_none() && a.abs() == 1. && a == -b)?;
                let (prev, col) = if a < 0. { (j, k) } else { (k, j) };
                valid(next[prev].replace((i, col)).is_none())?;
            } else if lp.row_ptr[i + 1] - lp.row_ptr[i] == 1 {
                valid(root.replace(j).is_none())?;
            }
        }
        valid(groups.len() == n)?;
        let mut levels = vec![root?];
        let mut shape = vec![vec![]; lp.num_vars];
        while let Some((i, j)) = next[*levels.last()?].take() {
            for (k, a) in row(lp, i).filter(|&(k, _)| lp.is_int[k]) {
                valid(a.abs() <= 10000. && a.fract() == 0.)?;
                shape[k].push((levels.len(), a as i32));
            }
            levels.push(j);
        }
        let cap = lp.ux[levels[0]];
        valid(
            levels.len() + 3 * n == lp.num_cons
                && (1.0..=100000.).contains(&cap)
                && cap.fract() == 0.
                && levels.iter().all(|&j| lp.lx[j] == 0. && lp.ux[j] == cap),
        )?;
        let mut owned = vec![false; lp.num_vars];
        for &j in &levels {
            valid(!std::mem::replace(&mut owned[j], true))?;
        }
        let mut jobs = vec![];
        for g in groups {
            let mut choices: Vec<_> = row(lp, g).map(|v| v.0).collect();
            choices.sort_unstable_by_key(|&j| shape[j].first().copied());
            let &[(first, w), (stop, v)] = shape[*choices.first()?].as_slice() else {
                return None;
            };
            valid(
                w < 0
                    && v == -w
                    && first < stop
                    && choices
                        .iter()
                        .enumerate()
                        .all(|(t, &j)| shape[j] == [(first + t, w), (stop + t, v)]),
            )?;
            let link = incident(lp, choices[0]).find(|&i| {
                lp.lc[i] == 0.
                    && lp.uc[i] == 0.
                    && row(lp, i).filter(|&(k, _)| !lp.is_int[k]).count() == 1
            })?;
            let start = row(lp, link).find(|&(k, a)| !lp.is_int[k] && a == 1.)?.0;
            valid(
                lp.lx[start] == first as f64
                    && row(lp, link).all(|(j, a)| {
                        j == start
                            || (a <= -(first as f64)
                                && a.fract() == 0.
                                && choices.get((-a) as usize - first) == Some(&j))
                    }),
            )?;
            let delay = incident(lp, start).find_map(|i| {
                if lp.lc[i] != -(first as f64) || lp.row_ptr[i + 1] - lp.row_ptr[i] != 2 {
                    return None;
                }
                row(lp, i)
                    .find(|&(j, a)| j != start && a == 1. && lp.c[j] == 1.)
                    .map(|x| x.0)
            })?;
            valid(
                lp.row_ptr[link + 1] - lp.row_ptr[link] == choices.len() + 1
                    && incident(lp, delay).any(|i| {
                        lp.lc[i] == -(first as f64)
                            && matches_row(lp, i, &[(delay, 1.), (start, -1.)])
                    }),
            )?;
            for j in choices.iter().copied().chain([start, delay]) {
                valid(!std::mem::replace(&mut owned[j], true))?;
            }
            jobs.push(Job {
                start,
                delay,
                first,
                choices,
                demand: -w,
                duration: stop - first,
            });
        }
        valid(owned.iter().all(|&v| v))?;
        jobs.sort_by_key(|j| (j.first, j.duration, j.demand, j.choices.len()));
        Some(Self {
            capacity: cap as i32,
            levels,
            jobs,
        })
    }

    fn load(&self, x: &[usize], excess: &mut [i32]) {
        excess.fill(-self.capacity);
        for (j, &s) in self.jobs.iter().zip(x) {
            for v in &mut excess[s..s + j.duration] {
                *v += j.demand
            }
        }
    }

    fn search(&self, rng: &mut Rng, end: Instant) -> Option<Vec<usize>> {
        let mut excess = vec![0; self.levels.len()];
        let mut x: Vec<_> = self
            .jobs
            .iter()
            .map(|j| j.first + rng.index(j.choices.len()))
            .collect();
        self.load(&x, &mut excess);
        let mut over = excess.iter().map(|&v| i64::from(v.max(0))).sum::<i64>();
        let mut cost = x
            .iter()
            .zip(&self.jobs)
            .map(|(&s, j)| (s - j.first) as i32)
            .sum::<i32>();
        let mut best = i32::MAX;
        let mut plan = x.clone();
        // Reheat a feasible schedule at several scales. The full capacity
        // test always decides acceptance as an incumbent.
        const EPOCH: usize = 200_000;
        for i in 0..20_000_000 {
            if i % 4096 == 0 && Instant::now() >= end {
                break;
            }
            if i % EPOCH == 0 && best < i32::MAX {
                x.clone_from(&plan);
                self.load(&x, &mut excess);
                over = 0;
                cost = best;
            }
            let idx = rng.index(x.len());
            let j = &self.jobs[idx];
            let old = x[idx];
            let new = if rng.index(2) == 0 {
                j.first + rng.index(j.choices.len())
            } else {
                (old + 5)
                    .saturating_sub(rng.index(11))
                    .clamp(j.first, j.first + j.choices.len() - 1)
            };
            if old == new {
                continue;
            }
            let (l, r, z) = if new > old {
                (old, new, j.demand)
            } else {
                (new, old, -j.demand)
            };
            let count = (r - l).min(j.duration);
            let last = r + j.duration - 1;
            let mut diff = 0;
            for h in 0..count {
                let (p, q) = (excess[l + h], excess[last - h]);
                diff += (p - z).max(0) - p.max(0) + (q + z).max(0) - q.max(0);
            }
            let dc = new as i32 - old as i32;
            let phase = (i % EPOCH) as f64 / EPOCH as f64;
            let weight = 0.18 * (1. - phase * 0.8);
            let delta = diff as f64 + weight * dc as f64;
            if delta > 0. {
                let heat = if best == i32::MAX {
                    3. * (-4. * phase).exp()
                } else {
                    [1.6, 0.9, 0.6][(i / EPOCH) % 3] * (-3. * phase).exp()
                };
                if rng.unit() >= (-delta / heat).exp() {
                    continue;
                }
            }
            for h in 0..count {
                excess[l + h] -= z;
                excess[last - h] += z;
            }
            x[idx] = new;
            cost += dc;
            over += i64::from(diff);
            if over == 0 && cost < best {
                best = cost;
                plan.clone_from(&x);
                if best == 0 {
                    break;
                }
            }
        }
        (best < i32::MAX).then_some(plan)
    }
}

pub(super) fn build(
    lp: &LinearProgram,
    rng: &mut Rng,
    end: Instant,
    extended: Instant,
) -> Option<Proposal> {
    let s = Schedule::read(lp)?;
    let plan = s.search(rng, end)?;
    let mut excess = vec![0; s.levels.len()];
    s.load(&plan, &mut excess);
    let mut x = vec![0.; lp.num_vars];
    for (&j, h) in s.levels.iter().zip(excess) {
        x[j] = (h + s.capacity) as f64;
    }
    for (j, t) in s.jobs.iter().zip(plan) {
        x[j.start] = t as f64;
        x[j.delay] = (t - j.first) as f64;
        x[j.choices[t - j.first]] = 1.;
    }
    valid(super::super::eval_primal(lp, &x).0 <= 1e-7)?;
    Some(Proposal {
        point: Some(x),
        bound: s.price(extended),
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn interval_prices_respect_exhaustive_schedules() {
        let end = Instant::now() + Duration::from_secs(30);
        let mut checked = 0;
        for seed in 0usize..24 {
            let model = Schedule {
                capacity: 3 + (seed % 3) as i32,
                levels: vec![0; 8],
                jobs: (0..4)
                    .map(|i| Job {
                        start: 0,
                        delay: 0,
                        first: (seed >> i) % 2,
                        choices: vec![0; 4],
                        demand: 1 + ((seed + i) % 3) as i32,
                        duration: 1 + ((seed / 3 + i) % 3),
                    })
                    .collect(),
            };
            let exact = (0..256)
                .filter_map(|mut code| {
                    let mut load = [0; 8];
                    let mut cost = 0;
                    for j in &model.jobs {
                        let t = j.first + code % 4;
                        cost += code % 4;
                        code /= 4;
                        for x in &mut load[t..t + j.duration] {
                            *x += j.demand;
                        }
                    }
                    load.iter().all(|&v| v <= model.capacity).then_some(cost)
                })
                .min();
            if let Some(opt) = exact {
                let price = model.price(end);
                assert!((0.0..=opt as f64).contains(&price));
                assert_eq!(model.price(Instant::now()), 0.);
                checked += usize::from(price > 0.);
            }
        }
        assert!(checked >= 5);
    }
}
