//! Branch on sites, keeping the assignment constraints dualized. All
//! price evaluations are integral multiples of 1/S. A subgradient step
//! only chooses the NEXT certificate and cannot invalidate an old one.
use super::Instant;
use std::collections::BTreeMap;
const S: i64 = 256;

#[derive(Clone)]
struct Node {
    fixed: Vec<i8>,
    lambda: Vec<i64>,
}

struct Median {
    rows: Vec<Vec<(i64, usize)>>,
    site: Vec<i64>,
    base: i64,
    p: usize,
}
impl Median {
    fn price(&self, node: &mut Node, cap: i64, rounds: usize) -> (i64, Option<usize>) {
        let n = self.site.len();
        let mut open = vec![false; n];
        let mut free = vec![];
        let mut need = self.p;
        for (j, &v) in node.fixed.iter().enumerate() {
            match v {
                1 => {
                    open[j] = true;
                    need -= 1
                }
                0 => free.push(j),
                _ => {}
            }
        }
        if need == 0 || need == free.len() {
            if need > 0 {
                for j in free {
                    open[j] = true
                }
            }
            let value = self.base
                - self
                    .site
                    .iter()
                    .zip(&open)
                    .filter_map(|(&v, &b)| b.then_some(v))
                    .sum::<i64>()
                + self
                    .rows
                    .iter()
                    .map(|r| r.iter().find(|&&(_, j)| open[j]).unwrap().0)
                    .sum::<i64>();
            return (value, None);
        }
        let mut freq = vec![0i64; n];
        let mut savings = vec![0; n];
        let mut lam = node.lambda.clone();
        let mut grad = vec![0; lam.len()];
        let mut stops = vec![0; lam.len()];
        let mut best = i64::MIN;
        let mut weight = 1.6;
        let mut stale = 0;
        for _ in 0..rounds {
            savings.copy_from_slice(&self.site);
            let mut value = self.base;
            for ((row, &l), stop) in self.rows.iter().zip(&lam).zip(&mut stops) {
                value += l;
                *stop = 0;
                for &(c, j) in row {
                    if c >= l {
                        break;
                    }
                    savings[j] += l - c;
                    *stop += 1;
                }
            }
            // For each client i, min c_ij over open sites is at least
            // λ_i - sum_open max(λ_i-c_ij,0). Also save the x cost.
            free.select_nth_unstable_by_key(need, |&j| (-savings[j], j));
            for (i, &j) in free.iter().enumerate() {
                open[j] = i < need;
                freq[j] += i64::from(open[j]);
            }
            for (j, &b) in open.iter().enumerate() {
                if b {
                    value -= savings[j]
                }
            }
            if value > best {
                best = value;
                node.lambda.copy_from_slice(&lam);
                if best > cap - S {
                    return (cap, None);
                }
                stale = 0;
            } else {
                stale += 1;
                if stale >= 5 {
                    weight *= 0.6;
                    stale = 0;
                }
            }
            let mut norm = 0;
            for ((row, &k), g) in self.rows.iter().zip(&stops).zip(&mut grad) {
                *g = 1 - row[..k].iter().filter(|&&(_, j)| open[j]).count() as i64;
                norm += *g * *g;
            }
            if norm == 0 {
                return (value, None);
            }
            let step = ((cap - value) as f64 * weight / norm as f64)
                .round()
                .max(1.) as i64;
            for (l, &g) in lam.iter_mut().zip(&grad) {
                *l = (*l + step * g).clamp(0, 1_000_000_000 * S);
            }
        }
        let branch = free
            .into_iter()
            .min_by_key(|&j| ((2 * freq[j] - rounds as i64).abs(), j));
        (best, branch)
    }
}

pub(super) fn bound(
    costs: &[Vec<f64>],
    site: Vec<i64>,
    p: usize,
    cutoff: i64,
    end: Instant,
) -> f64 {
    let n = site.len();
    let base = site.iter().sum::<i64>() * S;
    let model = Median {
        base,
        site: site.into_iter().map(|v| v * S).collect(),
        p,
        rows: costs
            .iter()
            .map(|r| {
                let mut v: Vec<_> = r
                    .iter()
                    .enumerate()
                    .map(|(j, &c)| (c as i64 * S, j))
                    .collect();
                v.sort_unstable();
                v
            })
            .collect(),
    };
    let cap = cutoff * S;
    let root = Node {
        fixed: vec![0; n],
        lambda: model.rows.iter().map(|r| r[n / p - 1].0).collect(),
    };
    let mut queue = BTreeMap::from([((0, 0), root)]);
    let mut answer = cap;
    let mut work = 0;
    // The least inherited price covers the entire unprocessed frontier.
    // Never stop between the two children of a split.
    while let Some(((parent, _), mut node)) = queue.pop_first() {
        if parent >= answer {
            break;
        }
        if Instant::now() >= end || work >= 50000 || queue.len() >= 8192 {
            answer = parent;
            break;
        }
        let (price, branch) = model.price(&mut node, cap, if work == 0 { 300 } else { 36 });
        work += 1;
        let lb = parent.max(price);
        if lb >= answer {
            continue;
        }
        if let Some(j) = branch {
            for v in [-1, 1] {
                node.fixed[j] = v;
                queue.insert((lb, 3 * work + i32::from(v)), node.clone());
            }
        } else {
            answer = lb
        }
    }

    ((answer + S - 1) / S) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn compare_all_cardinalities_to_enumeration() {
        let end = Instant::now() + Duration::from_secs(10);
        for seed in 0..12 {
            let n = 8;
            let site: Vec<i64> = (0..n).map(|j| 1 + (j * 5 + seed) % 11).collect();
            let rows: Vec<Vec<f64>> = (0..15)
                .map(|i| {
                    (0..n)
                        .map(|j| ((i * 17 + j * (23 + i * 7) + seed * (i + j + 1)) % 31) as f64)
                        .collect()
                })
                .collect();
            for p in 1..n as usize {
                let optimum = (0..1u32 << n)
                    .filter(|x| x.count_ones() == p as u32)
                    .map(|x| {
                        let closed = site
                            .iter()
                            .enumerate()
                            .filter_map(|(j, &v)| (x & (1 << j) == 0).then_some(v))
                            .sum::<i64>();
                        closed
                            + rows
                                .iter()
                                .map(|r| {
                                    r.iter()
                                        .enumerate()
                                        .filter_map(|(j, &v)| {
                                            (x & (1 << j) != 0).then_some(v as i64)
                                        })
                                        .min()
                                        .unwrap()
                                })
                                .sum::<i64>()
                    })
                    .min()
                    .unwrap();
                for cap in [optimum - 1, optimum, optimum + 25] {
                    assert_eq!(
                        bound(&rows, site.clone(), p, cap, end),
                        cap.min(optimum) as f64
                    );
                }
                assert_eq!(bound(&rows, site.clone(), p, optimum, Instant::now()), 0.);
            }
        }
    }
}
