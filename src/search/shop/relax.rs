//! Project onto one machine or a few full jobs. Neither projection's
//! schedule is an upper bound for the original shop.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Clone, Copy)]
struct Slot {
    r: u64,
    p: u64,
    q: u64,
}

// Nonpreemptive single machine with releases and delivery times.
// Schrage gives an order. Branch around the last interference task of
// its critical block (Carlier). Use u64 for artificial release dates.
fn machine(a: &mut [Slot], fuel: &mut usize, floor: u64) -> u64 {
    let mut by_r: Vec<_> = (0..a.len()).collect();
    by_r.sort_unstable_by_key(|&i| a[i].r);
    let mut ready = BinaryHeap::new();
    let mut order = Vec::with_capacity(a.len());
    let (mut end, mut cost, mut k, mut b) = (0, 0, 0, 0);
    // Last idle time before the critical delivery.
    let (mut start, mut block) = (0, 0);
    while order.len() < a.len() {
        if ready.is_empty() && end < a[by_r[k]].r {
            end = a[by_r[k]].r;
            start = order.len();
        }
        while k < a.len() && a[by_r[k]].r <= end {
            let i = by_r[k];
            ready.push((a[i].q, i));
            k += 1;
        }
        let (_, i) = ready.pop().unwrap();
        end += a[i].p;
        if cost <= end + a[i].q {
            cost = end + a[i].q;
            b = order.len();
            block = start;
        }
        order.push(i);
    }
    if cost <= floor {
        return floor;
    }
    let Some(c) = (block..b).rfind(|&i| a[order[i]].q < a[order[b]].q) else {
        return cost;
    };
    let (mut r, mut p, mut q) = (u64::MAX, 0, u64::MAX);
    for &i in &order[c + 1..=b] {
        r = r.min(a[i].r);
        p += a[i].p;
        q = q.min(a[i].q);
    }
    let i = order[c];
    let old = a[i];
    let base = floor
        .max(r + p + q)
        .max(r.min(old.r) + p + old.p + q.min(old.q));
    // If c lies between members of K, r(K)+p(K)+p(c)+q(K)
    // is a lower bound. Always include that case, even at a cutoff.
    let mut bound = cost.min(r + p + old.p + q);
    if *fuel == 0 || base >= bound {
        return base.min(cost);
    }
    *fuel -= 1;
    for after in [true, false] {
        if after {
            a[i].r = old.r.max(r + p);
        } else {
            a[i].q = old.q.max(q + p);
        }
        let forced = base.max(a[i].r + old.p + a[i].q);
        if forced < bound {
            bound = bound.min(if *fuel > 0 && (a[i].r != old.r || a[i].q != old.q) {
                machine(a, fuel, forced)
            } else {
                forced
            });
        }
        a[i] = old;
    }
    bound
}

// Only collisions whose time windows can intersect at the test cap
// need vertices. Consecutive retained tasks carry the minimum distance
// along the original job, including every skipped processing time.
#[derive(Clone, Copy)]
struct Point {
    task: usize,
    release: u32,
    slack: u32,
    p: u32,
    next: usize,
}
struct Projection {
    points: Vec<Point>,
    pairs: Vec<(usize, usize)>,
}

impl Projection {
    fn new(shop: &Shop, roots: &[usize], rem: &[u32], cap: u32) -> Option<Self> {
        let mut rows = vec![Vec::new(); shop.by_machine.len()];
        let mut points = Vec::new();
        for &root in roots {
            let mut i = root;
            while i != NIL {
                let t = shop.tasks[i];
                rows[t.machine].push(points.len());
                points.push(Point {
                    task: i,
                    release: rem[root] - rem[i],
                    slack: cap - rem[root],
                    p: t.duration,
                    next: if t.next == NIL { NIL } else { points.len() + 1 },
                });
                i = t.next;
            }
        }
        let mut pairs = vec![];
        let mut index = vec![NIL; points.len()];
        for mut row in rows {
            row.sort_unstable_by_key(|&i| points[i].release);

            for (k, &i) in row.iter().enumerate() {
                for &j in &row[k + 1..] {
                    let (a, b) = (points[i], points[j]);
                    if a.release + a.slack + a.p <= b.release {
                        break;
                    }
                    pairs.push((i, j));
                    if pairs.len() > 4096 {
                        return None;
                    }
                    index[i] = 0;
                    index[j] = 0;
                }
            }
        }
        let mut compact = vec![];
        for i in (0..points.len()).rev() {
            let mut v = points[i];
            if v.next != NIL {
                v.next = index[v.next];
            }
            if index[i] == NIL {
                index[i] = v.next;
            } else {
                index[i] = compact.len();
                compact.push(v);
            }
        }
        for (i, j) in &mut pairs {
            *i = index[*i];
            *j = index[*j];
        }
        Some(Self {
            points: compact,
            pairs,
        })
    }

    // Branch on a conflict of the earliest relaxed schedule. Each
    // orientation pushes a nondecreasing delay down a job. Propagate
    // selected arcs to a fixed point. No conclusion on exhaustion.
    fn decide(
        &self,
        delay: &mut [u32],
        arcs: &mut Vec<(usize, usize)>,
        fuel: &mut usize,
    ) -> Option<bool> {
        if arcs.len() > 192 || *fuel == 0 {
            return None;
        }
        let a = &self.points;
        loop {
            *fuel = fuel.checked_sub(1)?;
            let mut changed = false;
            for &(i, mut j) in arcs.iter() {
                let end = a[i].release + delay[i] + a[i].p;
                let need = end.saturating_sub(a[j].release);
                if need > a[j].slack {
                    return Some(false);
                }
                while j != NIL && delay[j] < need {
                    delay[j] = need;
                    changed = true;
                    j = a[j].next;
                }
            }
            if !changed {
                break;
            }
        }
        let mut choice = None;
        let mut least = u64::MAX;
        for &(i, j) in &self.pairs {
            let (x, y) = (a[i], a[j]);
            let (s, t) = (x.release + delay[i], y.release + delay[j]);
            if s + x.p <= t || t + y.p <= s {
                continue;
            }
            let ij = (y.release + y.slack).checked_sub(s + x.p);
            let ji = (x.release + x.slack).checked_sub(t + y.p);
            if ij.is_none() && ji.is_none() {
                return Some(false);
            }
            let score = u64::from(ij.unwrap_or(0)) + u64::from(ji.unwrap_or(0));
            if score < least {
                choice = Some((i, j, ij, ji));
                least = score;
            }
        }
        let Some((i, j, ij, ji)) = choice else {
            return Some(true);
        };
        let mut branches = [(i, j, ij), (j, i, ji)];
        if ji > ij {
            branches.reverse();
        }
        for (u, v, slack) in branches {
            if slack.is_none() {
                continue;
            }
            arcs.push((u, v));
            let mut trial = delay.to_vec();
            let result = self.decide(&mut trial, arcs, fuel);
            if result == Some(true) {
                delay.copy_from_slice(&trial);
            }
            arcs.pop();
            if result != Some(false) {
                return result;
            }
        }
        Some(false)
    }
}

fn jobs(shop: &Shop, rem: &[u32], mut lower: u32) -> u32 {
    let mut roots: Vec<_> = shop
        .tasks
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (t.prev == NIL).then_some(i))
        .collect();
    roots.sort_unstable_by_key(|&i| Reverse(rem[i]));
    roots.truncate(6);
    if roots.len() < 2 {
        return lower;
    }
    let mut fuel = 2000;
    let mut step = 1u32;
    for count in 2..=roots.len() {
        let mut upper = u32::MAX;
        for _ in 0..32 {
            let cap = lower.saturating_add(step - 1).min(upper - 1);
            let Some(p) = Projection::new(shop, &roots[..count], rem, cap) else {
                return lower;
            };
            if p.pairs.len() > 1024 {
                return lower;
            }
            match p.decide(&mut vec![0; p.points.len()], &mut vec![], &mut fuel) {
                Some(true) => {
                    upper = cap;
                    if cap == lower {
                        break;
                    }
                }
                Some(false) => {
                    lower = cap + 1;
                    step = step.saturating_mul(2);
                }
                None => return lower,
            }
            if lower == upper {
                break;
            }
            if upper < u32::MAX {
                step = (upper - lower).div_ceil(2);
            }
        }
        step = 1;
    }
    lower
}

pub(super) fn strengthen(shop: &Shop, rem: &[u32], mut lower: u32) -> (u32, u32) {
    let n = shop.tasks.len();
    if shop.tasks.iter().any(|t| t.duration == 0) {
        return (lower, lower);
    }
    let mut release = vec![0; n];
    for (root, t) in shop.tasks.iter().enumerate() {
        if t.prev == NIL {
            let mut i = root;
            while i != NIL {
                release[i] = rem[root] - rem[i];
                i = shop.tasks[i].next;
            }
        }
    }
    // On very large shops prioritize the busiest machines. A subset
    // of independently valid lower bounds still gives a valid maximum.
    let mut machines: Vec<_> = shop.by_machine.iter().collect();
    if n > 120_000 {
        machines.sort_by_cached_key(|ids| {
            Reverse(ids.iter().map(|&i| shop.tasks[i].duration).sum::<u32>())
        });
        machines.truncate(16);
    }
    let mut slots = Vec::new();
    for ids in machines {
        if ids.len() > 2048 {
            continue;
        }
        slots.clear();
        for &i in ids {
            let p = shop.tasks[i].duration;
            slots.push(Slot {
                r: release[i] as u64,
                p: p as u64,
                q: (rem[i] - p) as u64,
            });
        }
        lower = machine(
            &mut slots,
            &mut (if ids.len() > 256 { 6 } else { 48 }),
            lower as u64,
        ) as u32;
    }
    // Very short routes already have the full tree.
    let projected = if shop.by_machine.len() >= 4 {
        jobs(shop, rem, lower)
    } else {
        lower
    };
    (lower, projected)
}

// Transfer a feasible projected delay vector to the repair heuristic.
// If the full set cannot be solved, keep the remaining jobs elastic.
pub(super) fn seed(shop: &Shop, rem: &[u32], cap: u32, time: &mut [u32]) {
    let mut roots: Vec<_> = shop
        .tasks
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (t.prev == NIL).then_some(i))
        .collect();
    roots.sort_unstable_by_key(|&i| Reverse(rem[i]));
    for count in [roots.len(), 6, 4, 2] {
        if count > roots.len() || count > 16 {
            continue;
        }
        let Some(p) = Projection::new(shop, &roots[..count], rem, cap) else {
            continue;
        };
        let mut delay = vec![0; p.points.len()];
        if p.decide(&mut delay, &mut vec![], &mut 512) != Some(true) {
            continue;
        }
        let mut offsets = vec![0; time.len()];
        for (point, d) in p.points.iter().zip(delay) {
            offsets[point.task] = d;
        }
        for &root in &roots[..count] {
            let mut wait = 0;
            let mut i = root;
            while i != NIL {
                wait = wait.max(offsets[i]);
                time[i] = rem[root] - rem[i] + wait;
                i = shop.tasks[i].next;
            }
        }
        break;
    }
}

#[cfg(test)]
mod checks {
    use super::super::tests::{enumerate, generate};
    use super::*;

    fn optimum(a: &mut [Slot], time: u64, cost: u64) -> u64 {
        if a.is_empty() {
            return cost;
        }
        let mut best = u64::MAX;
        for i in 0..a.len() {
            a.swap(i, 0);
            let end = time.max(a[0].r) + a[0].p;
            let next = cost.max(end + a[0].q);
            best = best.min(optimum(&mut a[1..], end, next));
            a.swap(i, 0);
        }
        best
    }

    #[test]
    fn nonpreemption_can_raise_a_load_bound() {
        let mut a = [Slot { r: 0, p: 10, q: 0 }, Slot { r: 4, p: 2, q: 6 }];
        assert_eq!(machine(&mut a, &mut 48, 12), 16);
        for x in &mut a {
            x.r += u32::MAX as u64;
        }
        assert_eq!(machine(&mut a, &mut 48, 0), u32::MAX as u64 + 16);
    }

    #[test]
    fn machine_cutoffs_are_safe_for_every_permutation() {
        let mut rng = Rng(377);
        for k in 0..700 {
            let mut a: Vec<_> = (0..=k % 7)
                .map(|_| Slot {
                    r: rng.index(30) as u64,
                    p: 1 + rng.index(9) as u64,
                    q: rng.index(30) as u64,
                })
                .collect();
            let best = optimum(&mut a, 0, 0);
            for mut fuel in [0, 1, 3, 6] {
                let bound = machine(&mut a, &mut fuel, best / 2);
                assert!((best / 2..=best).contains(&bound));
            }
            assert_eq!(machine(&mut a, &mut 10000, 0), best);
        }
    }

    #[test]
    fn projected_jobs_match_full_interleavings() {
        let mut rng = Rng(399);
        for case in 0..300 {
            let (j, m) = [(2, 5), (3, 3), (4, 2)][case % 3];
            let shop = generate(&mut rng, j, m, false);
            let rem = remaining_work(&shop);
            let mut roots: Vec<_> = (0..j).map(|i| i * m).collect();
            let mut best = u32::MAX;
            enumerate(
                &shop,
                &mut roots,
                &mut vec![0; j],
                &mut vec![0; m],
                &mut best,
            );
            for cap in [best - 1, best, best + 1] {
                if roots.iter().any(|&i| rem[i] > cap) {
                    continue;
                }
                let p = Projection::new(&shop, &roots, &rem, cap).unwrap();
                let mut delays = vec![0; p.points.len()];
                assert_eq!(p.decide(&mut delays, &mut vec![], &mut 0), None);
                assert_eq!(
                    p.decide(&mut delays, &mut vec![], &mut 100000),
                    Some(cap >= best)
                );
            }
        }
        let shop = generate(&mut rng, 100, 1, false);
        assert!(
            Projection::new(
                &shop,
                &(0..100).collect::<Vec<_>>(),
                &remaining_work(&shop),
                2000
            )
            .is_none()
        );
    }

    #[test]
    fn medium_root_stops_and_respects_a_pipeline_schedule() {
        let mut shop = generate(&mut Rng(11), 92, 92, false);
        shop.by_machine.iter_mut().for_each(Vec::clear);
        for (i, t) in shop.tasks.iter_mut().enumerate() {
            t.duration = 1;
            t.machine = i % 92;
            shop.by_machine[t.machine].push(i);
        }
        assert_eq!(proof::Tree::root_bound(&shop, 180, || true), 180);
        // Start task k of job j at j+k. The last finishes at 183.
        assert_eq!(proof::Tree::root_bound(&shop, 180, || false), 183);
    }
}
