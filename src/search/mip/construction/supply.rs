//! Elastic demands coupled by shared activation choices. A block substitution
//! changes all dependent flows together. Only original-space points escape.
use super::{Instant, LinearProgram, incident, row, valid};

struct Resource {
    slack: usize,
    scale: f64,
    cap: f64,
    overflow: Option<(usize, f64)>,
}
impl Resource {
    fn cost(&self, v: f64) -> f64 {
        if v <= self.cap + 1e-9 {
            0.
        } else {
            self.overflow
                .map_or(f64::INFINITY, |(_, price)| price * (v - self.cap))
        }
    }
}

struct Demand {
    amount: f64,
    shortage: usize,
    choices: Vec<usize>,
}
#[derive(Default)]
struct Route {
    usage: Vec<(usize, f64)>,
    gates: Vec<usize>,
}
struct Block {
    modes: Vec<usize>,
    orders: Vec<Demand>,
    plan: Vec<usize>,
}

pub(super) fn build(p: &LinearProgram, end: Instant) -> Option<Vec<f64>> {
    valid(p.is_int.contains(&true) && p.is_int.contains(&false) && p.lx.iter().all(|&v| v >= 0.))?;
    let mut incumbent = super::Incumbent::new();
    let mut routes: Vec<_> = (0..p.num_vars).map(|_| Route::default()).collect();
    let mut resources = vec![];
    let mut orders = vec![];
    let mut pack = vec![None; p.num_vars];
    let mut width = vec![0; p.num_cons];
    for i in 0..p.num_cons {
        if i % 256 == 0 {
            valid(Instant::now() < end)?;
        }
        if p.uc[i] >= 1. && row(p, i).all(|(j, a)| p.is_int[j] && a == 1.) {
            if p.uc[i] == 1. {
                for (j, _) in row(p, i) {
                    valid(pack[j].replace(i).is_none())?;
                }
            }
            continue;
        }
        valid(p.uc[i] == 0.)?;
        let mut neg = row(p, i).filter(|&(_, a)| a < 0.);
        let (j, a) = neg.next()?;
        if p.is_int[j] {
            valid(p.lx[j] == 0. && p.ux[j] == 1. && neg.next().is_none())?;
            for (k, b) in row(p, i).filter(|&(k, _)| k != j) {
                valid(!p.is_int[k] && b > 0.)?;
                valid(routes[k].gates.len() < 16)?;
                routes[k].gates.push(j);
            }
            continue;
        }
        valid(p.lc[i] == 0.)?;
        if p.lx[j] == p.ux[j] {
            let mut choices = vec![];
            let mut shortage = None;
            for (k, b) in row(p, i).filter(|&(k, _)| k != j) {
                valid(!p.is_int[k] && b == 1. && p.lx[k] == 0.)?;
                if incident(p, k).count() == 1 {
                    valid(shortage.replace(k).is_none())?;
                } else {
                    choices.push(k);
                }
            }
            valid(!choices.is_empty())?;
            orders.push(Demand {
                amount: -a * p.lx[j],
                shortage: shortage?,
                choices,
            });
        } else {
            let mut sinks = row(p, i).filter(|&(_, b)| b < 0.).collect::<Vec<_>>();
            valid(
                sinks.len() <= 2
                    && sinks
                        .iter()
                        .all(|&(k, _)| incident(p, k).count() == 1 && p.lx[k] == 0.),
            )?;
            sinks.sort_by(|&(j, a), &(k, b)| (p.c[j] / -a).total_cmp(&(p.c[k] / -b)));
            let (slack, b) = sinks[0];
            valid(p.c[slack] == 0.)?;
            for (k, z) in row(p, i).filter(|&(_, z)| z > 0.) {
                routes[k].usage.push((resources.len(), z));
            }
            resources.push(Resource {
                slack,
                scale: -b,
                cap: -b * p.ux[slack],
                overflow: sinks.get(1).map(|&(k, z)| (k, p.c[k] / -z)),
            });
            valid(resources.len() <= 64)?;
        }
    }
    valid(!orders.is_empty() && !resources.is_empty())?;
    // Choose the widest common family. A private selector can only
    // couple alternatives of one order and needs no separate search.
    for r in &routes {
        for &g in &r.gates {
            if let Some(i) = pack[g] {
                width[i] += 1;
            }
        }
    }
    let mut blocks = std::collections::BTreeMap::<usize, Block>::new();
    for d in orders {
        valid(d.choices.len() <= 128 && Instant::now() < end)?;
        let i = routes[d.choices[0]]
            .gates
            .iter()
            .filter_map(|&g| pack[g])
            .filter(|&i| {
                d.choices
                    .iter()
                    .all(|&j| routes[j].gates.iter().any(|&g| pack[g] == Some(i)))
            })
            .max_by_key(|&i| width[i])?;
        blocks
            .entry(i)
            .or_insert_with(|| Block {
                modes: row(p, i).map(|(k, _)| k).collect(),
                orders: vec![],
                plan: vec![],
            })
            .orders
            .push(d);
    }
    let mut blocks: Vec<_> = blocks.into_values().collect();
    for block in &mut blocks {
        valid(block.modes.len() <= 32 && block.orders.len() <= 512)?;
        block.orders.sort_by(|a, b| b.amount.total_cmp(&a.amount));
    }
    // Reserve capacity for inflexible blocks before giving flexible
    // ones a choice of cheaper, capacity-limited resources.
    blocks.sort_by(|a, b| {
        a.modes
            .len()
            .cmp(&b.modes.len())
            .then_with(|| b.orders[0].amount.total_cmp(&a.orders[0].amount))
    });
    let mut load = vec![0.; resources.len()];
    let mut trial = load.clone();
    let mut plan = vec![];

    for _ in 0..8 {
        for block in &mut blocks {
            if Instant::now() >= end {
                return incumbent.point;
            }
            for (&j, d) in block.plan.iter().zip(&block.orders) {
                for &(r, a) in &routes[j].usage {
                    load[r] -= a * d.amount;
                }
            }
            let mut best = f64::INFINITY;
            for &mode in &block.modes {
                trial.copy_from_slice(&load);
                plan.clear();
                let mut score = 0.;
                for d in &block.orders {
                    let mut selected = d.shortage;
                    let mut cost = p.c[selected] * d.amount;
                    for &j in &d.choices {
                        if !routes[j].gates.contains(&mode) {
                            continue;
                        }
                        let mut delta = p.c[j] * d.amount;
                        for &(r, a) in &routes[j].usage {
                            let res = &resources[r];
                            delta += res.cost(trial[r] + a * d.amount) - res.cost(trial[r]);
                        }
                        if delta < cost {
                            cost = delta;
                            selected = j;
                        }
                    }
                    score += cost;
                    for &(r, a) in &routes[selected].usage {
                        trial[r] += a * d.amount;
                    }
                    plan.push(selected);
                }
                if score < best {
                    best = score;
                    block.plan.clone_from(&plan);
                }
            }
            for (&j, d) in block.plan.iter().zip(&block.orders) {
                for &(r, a) in &routes[j].usage {
                    load[r] += a * d.amount;
                }
            }
        }
        let mut next = p.lx.clone();
        for b in &blocks {
            for (&j, d) in b.plan.iter().zip(&b.orders) {
                next[j] = d.amount;
                for &g in &routes[j].gates {
                    next[g] = 1.;
                }
            }
        }
        // Recompute in matrix order so accumulated changes never enter
        // the balance equations of the returned plan.
        load.fill(0.);
        for (j, r) in routes.iter().enumerate() {
            for &(i, a) in &r.usage {
                load[i] += a * next[j];
            }
        }
        for (r, &v) in resources.iter().zip(&load) {
            next[r.slack] = (v / r.scale).min(p.ux[r.slack]);
            if let Some((j, _)) = r.overflow {
                let a = p.col_val[p.col_ptr[j]];
                next[j] = ((v - r.cap) / -a).max(0.);
            }
        }
        if !incumbent.improve(p, &next) {
            break;
        }
    }
    incumbent.point
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mip::eval_primal;
    use std::time::Duration;

    #[test]
    fn forced_orders_keep_their_capacity_under_reordering() {
        for flip in [false, true] {
            // Two orders of sizes three and six. Only the larger one
            // can be routed away from the resource of capacity six.
            let mut terms = vec![
                (0, 0, 1.),
                (0, 3, -1.),
                (0, 5, 1.),
                (1, 1, 1.),
                (1, 2, 1.),
                (1, 4, -1.),
                (1, 6, 1.),
                (2, 0, 1.),
                (2, 1, 1.),
                (2, 7, -1.),
                (3, 0, 1.),
                (3, 8, -10.),
                (4, 1, 1.),
                (4, 9, -10.),
                (5, 2, 1.),
                (5, 10, -10.),
                (6, 8, 1.),
                (7, 9, 1.),
                (7, 10, 1.),
            ];
            if flip {
                for (r, _, _) in &mut terms {
                    if *r < 2 {
                        *r = 1 - *r;
                    }
                }
            }
            let mut lower = vec![0.; 11];
            lower[3] = 3.;
            lower[4] = 6.;
            let mut flags = vec![false; 11];
            flags[8..].fill(true);
            let p = LinearProgram::from_triplets(
                11,
                8,
                0.,
                vec![0., -5., -2., 0., 0., 100., 100., 0., 0., 0., 0.],
                lower,
                vec![10., 10., 10., 3., 6., 3., 6., 6., 1., 1., 1.],
                vec![
                    0.,
                    0.,
                    0.,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                vec![0., 0., 0., 0., 0., 0., 1., 1.],
                flags,
                vec![],
                terms,
            );
            assert!(build(&p, Instant::now()).is_none());
            let x = build(&p, Instant::now() + Duration::from_secs(1)).unwrap();
            assert_eq!(eval_primal(&p, &x), (0., -12.));
            assert_eq!(&x[..3], &[3., 0., 6.]);
        }
    }
}
