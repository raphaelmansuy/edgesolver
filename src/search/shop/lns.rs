//! Adaptive destroy/repair. Only schedules escape this module. A proof in
//! the presence of fixed incumbent orders has no global significance.
use super::*;
use proof::Outcome;

struct Arm {
    fraction: f64,
    credit: f64,
}
pub(super) struct Repair {
    arms: [Arm; 5],
    // Incumbent-relative permutations from other local minima.
    pool: Vec<(u32, Vec<u32>)>,
    rng: Rng,
    free: Vec<bool>,
    order: Vec<usize>,
    chains: Vec<usize>,
    count: usize,
}

impl Repair {
    pub(super) fn new(shop: &Shop, seed: u64) -> Self {
        let mut chains = vec![0; shop.tasks.len()];
        for (i, t) in shop.tasks.iter().enumerate() {
            if t.prev != NIL {
                continue;
            }
            let mut j = i;
            while j != NIL {
                chains[j] = i;
                j = shop.tasks[j].next;
            }
        }
        Self {
            arms: std::array::from_fn(|_| Arm {
                fraction: 0.32,
                credit: 1.,
            }),
            pool: Vec::with_capacity(8),
            rng: Rng(seed),
            free: vec![false; chains.len()],
            order: (0..chains.len()).collect(),
            chains,
            count: 0,
        }
    }
    pub(super) fn remember(&mut self, cost: u32, plan: &Schedule) {
        if self.pool.iter().any(|(c, _)| *c == cost) {
            return;
        }
        if self.pool.len() < 8 {
            self.pool.push((cost, plan.finish.clone()));
            return;
        }
        let worst = self
            .pool
            .iter()
            .enumerate()
            .max_by_key(|(_, e)| e.0)
            .unwrap()
            .0;
        if cost < self.pool[worst].0 {
            self.pool[worst].0 = cost;
            self.pool[worst].1.copy_from_slice(&plan.finish);
        }
    }
    fn destroy(&mut self, shop: &Shop, plan: &Schedule, cost: u32) -> usize {
        let n_arms = if self.pool.len() >= 2 { 5 } else { 4 };
        let mut arm = self.count % n_arms;
        if self.count >= n_arms && self.rng.index(5) != 0 {
            let mut draw =
                self.rng.unit() * self.arms[..n_arms].iter().map(|a| a.credit).sum::<f64>();
            for (k, a) in self.arms[..n_arms].iter().enumerate() {
                draw -= a.credit;
                if draw <= 0. {
                    arm = k;
                    break;
                }
            }
        }
        self.count += 1;
        let fraction = self.arms[arm].fraction;
        let ts = &shop.tasks;
        self.rng.shuffle(&mut self.order);
        let pivot = *self
            .order
            .iter()
            .find(|&&i| plan.finish[i] + (plan.tail[i] - ts[i].duration) == cost)
            .unwrap();
        let center = plan.finish[pivot];
        let n = ts.len();
        self.free.fill(false);
        for &i in &self.order {
            let slack = cost - plan.finish[i] - (plan.tail[i] - ts[i].duration);
            self.free[i] = match arm {
                0 => plan.finish[i].abs_diff(center) as f64 <= cost as f64 * fraction * 0.55,
                1 => false,
                2 => self.rng.unit() < fraction * (if slack < cost / 20 { 1.65 } else { 0.8 }),
                _ => self.rng.unit() < fraction,
            }
        }
        if arm == 1 {
            for &i in &self.order {
                if self.chains[i] == i {
                    self.free[i] = self.rng.unit() < fraction;
                }
            }
            self.free[self.chains[pivot]] = true;
            for i in 0..n {
                self.free[i] = self.free[self.chains[i]]
            }
        }
        self.free[pivot] = true;
        arm
    }

    pub(super) fn attempt(
        &mut self,
        shop: &Shop,
        plan: &mut Schedule,
        run: &mut Run<'_>,
        exchange: &Exchange,
    ) -> Result<()> {
        let cost = plan.evaluate(&shop.tasks).ok_or("invalid repair order")?.0;
        let arm = self.destroy(shop, plan, cost);
        let cap = if self.count.is_multiple_of(3) {
            cost
        } else {
            cost - 1
        };
        let mut sub = learn::Engine::new(shop, cap, plan);
        if arm == 4 {
            // Keep relative orders shared by two good schedules. A small
            // set of free operations may cross even those common arcs.
            let peer = &self.pool[self.rng.index(self.pool.len())].1;
            sub.intersect(plan, peer, &self.free);
        } else {
            sub.freeze(plan, &self.free)
        }
        run.repairs += 1;
        // Vary repair depth. Shallow calls diversify, deeper ones explore
        // a larger fraction of the incumbent's critical region.
        let end = run
            .probes
            .saturating_add(if self.count.is_multiple_of(8) {
                900
            } else {
                120
            })
            .min(run.opt.iterations - 1);
        let result = sub.solve(|| {
            if run.done()
                || run.probes >= end
                || exchange.upper.load(Relaxed) <= exchange.lower.load(Relaxed)
            {
                return true;
            }
            run.probes += 1;
            false
        });
        let a = &mut self.arms[arm];
        let mut reward = 0.1;
        match result {
            Outcome::Witness => {
                let new = sub.witness(plan).ok_or("cyclic neighborhood witness")?;
                if new > cap {
                    return Err("repair exceeds cap".into());
                }
                reward = if new < cost { 6. } else { 0.4 };
                a.fraction += 0.02;
            }
            Outcome::Impossible => a.fraction += 0.035,
            Outcome::Interrupted => a.fraction -= 0.055,
        }
        a.fraction = a.fraction.clamp(0.1, 0.8);
        a.credit = 0.88 * a.credit + 0.12 * reward;
        Ok(())
    }
}

#[test]
fn adaptive_repairs_only_return_feasible_schedules() {
    let shop = super::tests::generate(&mut Rng(308), 7, 6, false);
    let mut plan = Schedule::new(shop.tasks.len());
    let mut repair = Repair::new(&shop, 54);
    // Start with two valid schedules, reversing the job order on all
    // machines at once. Both are acyclic by job rank.
    for reverse in [true, false] {
        for ids in &shop.by_machine {
            let mut prev = NIL;
            for k in 0..ids.len() {
                let i = ids[if reverse { ids.len() - 1 - k } else { k }];
                plan.link(prev, i);
                prev = i;
            }
            plan.link(prev, NIL);
        }
        repair.remember(plan.evaluate(&shop.tasks).unwrap().0, &plan);
    }
    assert_eq!(repair.pool.len(), 2);
    let mut cost = plan.evaluate(&shop.tasks).unwrap().0;
    let initial = cost;
    let exchange = Exchange::new();
    let mut run = Run {
        m: &Model::default(),
        opt: &Options::default(),
        clock: Instant::now(),
        probes: 0,
        visits: 0,
        bound: None,
        nodes: 0,
        failures: 0,
        repairs: 0,
        starts: 0,
        best: vec![],
        x: vec![],
    };
    for _ in 0..100 {
        repair
            .attempt(&shop, &mut plan, &mut run, &exchange)
            .unwrap();
        let new = plan.evaluate(&shop.tasks).unwrap().0;
        assert!(new <= cost);
        repair.remember(new, &plan);
        cost = new;
    }
    assert!(cost < initial);
    assert!(
        repair
            .arms
            .iter()
            .all(|a| a.credit != 1. && (0.1..=0.8).contains(&a.fraction))
    );
    assert_eq!(run.repairs, 100);
    assert!(run.probes <= 88 * 120 + 12 * 900);
    assert_eq!(exchange.lower.load(Relaxed), 0);
    assert_eq!(exchange.upper.load(Relaxed), u32::MAX);
    assert_eq!(run.nodes, 0);
}
