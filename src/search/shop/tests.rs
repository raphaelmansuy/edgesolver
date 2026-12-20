use super::*;
use proof::Outcome;

pub(super) fn generate(rng: &mut Rng, jobs: usize, machines: usize, zero: bool) -> Shop {
    let mut tasks = Vec::new();
    let mut by_machine = vec![vec![]; machines];
    let mut order: Vec<_> = (0..machines).collect();
    for job in 0..jobs {
        rng.shuffle(&mut order);
        let mut prev = NIL;
        for (k, &machine) in order.iter().enumerate() {
            let i = tasks.len();
            let last = k + 1 == machines;
            tasks.push(Task {
                start: 2 * i,
                end: 2 * i + 1,
                job,
                machine,
                prev,
                next: if last { NIL } else { i + 1 },
                duration: if zero && last && job % 2 == 0 {
                    0
                } else {
                    1 + rng.index(12) as u32
                },
            });
            by_machine[machine].push(i);
            prev = i;
        }
    }
    Shop {
        tasks,
        by_machine,
        bound: 0,
    }
}

// Independent oracle. Interleave the next job operations in every possible
// order, scheduling each at first availability. Every feasible order has
// a topological traversal represented here.
pub(super) fn enumerate(
    shop: &Shop,
    next: &mut [usize],
    end: &mut [u32],
    free: &mut [u32],
    best: &mut u32,
) {
    let mut done = true;
    for j in 0..next.len() {
        let i = next[j];
        if i == NIL {
            continue;
        }
        done = false;
        let t = shop.tasks[i];
        let (prev, slot) = (end[j], free[t.machine]);
        let finish = prev.max(slot) + t.duration;
        if finish >= *best {
            continue;
        }
        next[j] = t.next;
        end[j] = finish;
        free[t.machine] = finish;
        enumerate(shop, next, end, free, best);
        next[j] = i;
        end[j] = prev;
        free[t.machine] = slot;
    }
    if done {
        *best = (*best).min(*end.iter().max().unwrap())
    }
}

#[test]
fn caps_agree_with_exhaustive_interleavings() {
    let mut rng = Rng(71);
    let mut branched = 0;
    let mut backtracked = 0;
    for case in 0..400 {
        let (jobs, machines) = match case % 4 {
            0 => (4, 2),
            1 => (2, 5),
            _ => (3, 3),
        };
        let shop = generate(&mut rng, jobs, machines, case % 5 == 0);
        let mut optimum = u32::MAX;
        let mut next: Vec<_> = (0..jobs).map(|j| j * machines).collect();
        enumerate(
            &shop,
            &mut next,
            &mut vec![0; jobs],
            &mut vec![0; machines],
            &mut optimum,
        );
        assert!(initial_bound(&shop).1 <= optimum);
        for reverse in [false, true] {
            let mut tree = proof::Tree::new(&shop).unwrap();
            tree.reverse = reverse;
            let mut plan = Schedule::new(jobs * machines);
            for cap in [optimum - 1, optimum, optimum + 7] {
                let mut visits = 0;
                let result = tree.decide(cap, || {
                    visits += 1;
                    false
                });
                if visits > 1 {
                    branched += 1;
                    if cap < optimum {
                        backtracked += 1
                    }
                }
                if cap < optimum {
                    assert!(matches!(result, Outcome::Impossible))
                } else {
                    assert!(matches!(result, Outcome::Witness));
                    let cost = tree.witness(&mut plan).unwrap();
                    assert!((optimum..=cap).contains(&cost));
                }
                if visits > 1 {
                    let mut left = 1;
                    assert!(matches!(
                        tree.decide(cap, || {
                            left -= 1;
                            left < 0
                        }),
                        Outcome::Interrupted
                    ));
                }
            }
        }
    }
    assert!(branched > 100);
    assert!(backtracked > 0);
}

#[test]
fn incremental_insertions_match_full_topological_pass() {
    let mut rng = Rng(38);
    let mut counts = [0; 4];
    for k in 0..50 {
        let shop = generate(&mut rng, 8, 6, k % 2 == 0);
        let t = &shop.tasks;
        let mut plan = Schedule::new(t.len());
        for ids in &shop.by_machine {
            for pair in ids.windows(2) {
                plan.link(pair[0], pair[1])
            }
        }
        plan.evaluate(t).unwrap();
        for _ in 0..1000 {
            let a = rng.index(t.len());
            let later = rng.index(2) == 1;
            let hops = 1 + rng.index(4);
            let mut b = a;
            for _ in 0..hops {
                b = if later { plan.after[b] } else { plan.before[b] };
                if b == NIL {
                    break;
                }
            }
            if b == NIL
                || if later {
                    plan.tail[b] <= at(&plan.tail, t[a].next)
                } else {
                    plan.finish[b] <= at(&plan.finish, t[a].prev)
                }
            {
                continue;
            }
            counts[later as usize + 2 * usize::from(hops > 1)] += 1;
            plan.insert(t, Move { a, b, later });
            let finish = plan.finish.clone();
            let tail = plan.tail.clone();
            plan.evaluate(t).unwrap();
            assert_eq!(finish, plan.finish);
            assert_eq!(tail, plan.tail);
        }
    }
    assert!(counts.iter().all(|&n| n > 1000));
}

#[test]
fn proof_limits_are_conservative() {
    let mut rng = Rng(1);
    assert!(proof::Tree::new(&generate(&mut rng, 33, 2, false)).is_some());
    let mut shop = generate(&mut rng, 3, 3, false);
    shop.tasks[0].duration = u32::MAX / 4;
    assert!(proof::Tree::new(&shop).is_none());
    let shop = generate(&mut rng, 32, 2, false);
    let mut tree = proof::Tree::new(&shop).unwrap();
    assert!(matches!(tree.decide(1000, || true), Outcome::Interrupted));
    assert!(matches!(tree.decide(1000, || false), Outcome::Witness));
}

#[test]
fn learning_caps() {
    let mut rng = Rng(813);
    for case in 0..500 {
        let shop = generate(&mut rng, 3, 3, false);
        let mut optimum = u32::MAX;
        enumerate(
            &shop,
            &mut [0, 3, 6],
            &mut [0; 3],
            &mut [0; 3],
            &mut optimum,
        );
        let mut plan = Schedule::new(9);
        for cap in [optimum - 1, optimum, optimum + 5] {
            let mut engine = learn::Engine::new(&shop, cap, &plan);
            let result = engine.solve(|| false);
            if cap < optimum {
                assert!(matches!(result, Outcome::Impossible), "case {case}")
            } else {
                assert!(matches!(result, Outcome::Witness), "case {case}");
                assert!(engine.witness(&mut plan).unwrap() <= cap);
            }
        }
    }
}

#[test]
fn learned_bounds_and_reuse_match_independent_tree() {
    let mut rng = Rng(729);
    let mut total = [0; 3];
    for k in 0..160 {
        let shop = generate(&mut rng, 5 + k % 2, 5, false);
        let mut plan = Schedule::new(shop.tasks.len());
        for ids in &shop.by_machine {
            for w in ids.windows(2) {
                plan.link(w[0], w[1])
            }
        }
        let mut upper = plan.evaluate(&shop.tasks).unwrap().0;
        let mut lower = initial_bound(&shop).1;
        let mut tree = proof::Tree::new(&shop).unwrap();
        while lower < upper {
            let mid = (lower + upper) / 2;
            match tree.decide(mid, || false) {
                Outcome::Impossible => lower = mid + 1,
                Outcome::Witness => upper = mid,
                Outcome::Interrupted => panic!("unexpected interruption"),
            }
        }
        let optimum = upper;
        let mut e = learn::Engine::new(&shop, optimum + 1, &plan);
        e.temporal = false;
        for cap in [optimum + 1, optimum, optimum - 1] {
            e.tighten(cap);
            let r = e.solve(|| false);
            if cap < optimum {
                assert!(matches!(r, Outcome::Impossible))
            } else {
                assert!(matches!(r, Outcome::Witness));
                assert!((optimum..=cap).contains(&e.witness(&mut plan).unwrap()));
            }
            let mut f = learn::Engine::new(&shop, cap, &plan);
            f.strong = true;
            let result = f.solve(|| false);
            assert_eq!(matches!(result, Outcome::Impossible), cap < optimum);
            total[0] += f.failures;
            total[1] += f.jumps;
            total[2] += f.units;
        }
    }
    assert!(total.iter().all(|&n| n > 0), "{total:?}");
}

#[test]
fn fixed_repair_is_not_a_global_refutation() {
    let mut rng = Rng(47);
    let shop = generate(&mut rng, 5, 5, false);
    let mut plan = Schedule::new(shop.tasks.len());
    for ids in &shop.by_machine {
        for w in ids.windows(2) {
            plan.link(w[0], w[1])
        }
    }
    let cap = plan.evaluate(&shop.tasks).unwrap().0 - 1;
    let mut e = learn::Engine::new(&shop, cap, &plan);
    e.freeze(&plan, &[false; 25]);
    assert!(matches!(e.solve(|| false), Outcome::Impossible));
    let mut f = learn::Engine::new(&shop, cap, &plan);
    f.strong = true;
    assert!(matches!(f.solve(|| true), Outcome::Interrupted));
    assert!(matches!(f.solve(|| false), Outcome::Witness));
    assert!(f.witness(&mut plan).unwrap() <= cap);
}

#[test]
fn region_partition_covers_every_schedule() {
    let mut rng = Rng(12);
    for _ in 0..45 {
        let shop = generate(&mut rng, 3, 3, false);
        let mut optimum = u32::MAX;
        enumerate(
            &shop,
            &mut [0, 3, 6],
            &mut [0; 3],
            &mut [0; 3],
            &mut optimum,
        );
        let plan = Schedule::new(9);
        for cap in [optimum - 1, optimum] {
            let mut scout = learn::Engine::new(&shop, cap, &plan);
            let mut steps = 0;
            scout.solve(|| {
                steps += 1;
                steps > 4
            });
            let cuts = scout.split(4);
            let mut fits = false;
            for region in 0..16 {
                let mut e = learn::Engine::new(&shop, cap, &plan);
                e.temporal = false;
                e.start_region(&cuts, region, &scout);
                match e.solve(|| false) {
                    Outcome::Witness => fits = true,
                    Outcome::Impossible => {}
                    Outcome::Interrupted => panic!("unexpected interruption"),
                }
            }
            assert_eq!(fits, cap == optimum);
        }
    }
}

#[test]
fn release_tree_matches_every_threshold_cut() {
    let mut rng = Rng(913);
    for jobs in [3, 32, 33, 64, 65, 100, 129, 257] {
        let shop = generate(&mut rng, jobs, 5, true);
        let (rem, bound) = load_bound(&shop);
        let mut brute = 0;
        let t = &shop.tasks;
        for ids in &shop.by_machine {
            let mut sorted = ids.clone();
            let release = |i: usize| rem[t[i].job * 5] - rem[i];
            sorted.sort_by_key(|&i| std::cmp::Reverse(release(i)));
            for &i in ids {
                let q = rem[i] - t[i].duration;
                let mut load = 0;
                for &j in &sorted {
                    if rem[j] - t[j].duration >= q {
                        load += t[j].duration;
                        brute = brute.max(release(j) + load + q);
                    }
                }
            }
        }
        assert_eq!(bound, brute);
    }
}

#[test]
fn wide_order_decisions_across_word_boundaries() {
    for jobs in [33, 64, 65, 100, 129] {
        let mut shop = generate(&mut Rng(51), jobs, 1, false);
        let mut guide = Schedule::new(jobs);
        for (i, task) in shop.tasks.iter_mut().enumerate().take(jobs) {
            task.duration = 1;
            if i > 0 {
                guide.link(i - 1, i)
            }
        }
        let opt = jobs as u32;
        assert_eq!(guide.evaluate(&shop.tasks).unwrap().0, opt);
        let mut tree = proof::Tree::new(&shop).unwrap();
        assert!(matches!(
            tree.decide(opt - 1, || false),
            Outcome::Impossible
        ));
        assert!(matches!(tree.decide(opt, || false), Outcome::Witness));
        assert_eq!(tree.witness(&mut Schedule::new(jobs)), Some(opt));
        let mut learner = learn::Engine::new(&shop, opt - 1, &guide);
        assert!(matches!(learner.solve(|| false), Outcome::Impossible));
        let mut learner = learn::Engine::new(&shop, opt, &guide);
        learner.strong = true;
        let mut free = vec![false; jobs];
        free[0] = true;
        free[jobs - 1] = true;
        learner.freeze(&guide, &free);
        assert!(matches!(learner.solve(|| false), Outcome::Witness));
        assert_eq!(learner.witness(&mut guide), Some(opt));
    }
    let shop = generate(&mut Rng(34), 2, 70, false);
    let mut learner = learn::Engine::new(&shop, 5000, &Schedule::new(140));
    assert!(matches!(learner.solve(|| false), Outcome::Witness));
}

#[test]
fn block_summaries_preserve_both_rotation_scores() {
    let mut rng = Rng(938);
    let shop = generate(&mut rng, 80, 7, false);
    let t = &shop.tasks;
    let mut plan = Schedule::new(t.len());
    for ids in &shop.by_machine {
        for w in ids.windows(2) {
            plan.link(w[0], w[1]);
        }
    }
    plan.evaluate(t).unwrap();
    for ids in &shop.by_machine {
        for a in 0..ids.len() - 1 {
            let mut mid = Segment::default();
            for b in a + 1..ids.len() {
                let first = Segment::one(t[ids[a]], &plan);
                let last = Segment::one(t[ids[b]], &plan);
                for (later, s) in [
                    (true, mid.then(last).then(first)),
                    (false, last.then(first).then(mid)),
                ] {
                    assert_eq!(
                        s.score(
                            at(&plan.finish, plan.before[ids[a]]),
                            at(&plan.tail, plan.after[ids[b]])
                        ),
                        plan.estimate(t, &ids[a..=b], later)
                    );
                }
                mid = mid.then(last);
            }
        }
    }
}
