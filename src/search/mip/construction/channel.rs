//! Branch on integer codes rather than their potentially thousands of
//! one-hot indicators. Every pruning step uses integer arithmetic.
use super::{Instant, LinearProgram, row};

struct Channel {
    code: usize,
    values: Vec<(usize, i64)>,
}
struct Model<'a> {
    lp: &'a LinearProgram,
    obj: usize,
    channels: Vec<Channel>,
    order: Vec<usize>,
    end: Instant,
    point: Option<Vec<f64>>,
    limit: i64,
    nodes: u64,
    budget: u64,
}
type BoxBounds = Vec<(i64, i64)>;
fn integer(a: f64) -> bool {
    a.fract() == 0. && a.abs() <= 10_000_000.
}

impl<'a> Model<'a> {
    fn read(lp: &'a LinearProgram, end: Instant) -> Option<Self> {
        if lp.num_vars > 50000
            || lp.num_cons > 100000
            || lp.c0 != 0.
            || lp.c.iter().filter(|&&c| c != 0.).count() != 1
            || !lp
                .lx
                .iter()
                .chain(&lp.ux)
                .chain(&lp.row_val)
                .all(|&v| integer(v))
            || lp.lc.iter().any(|&a| a != f64::NEG_INFINITY && !integer(a))
            || lp.uc.iter().any(|&a| a != f64::INFINITY && !integer(a))
        {
            return None;
        }
        // Every term and bound has magnitude <= 10^7, and there are
        // <= 50000 terms. Leave headroom for subtracting one activity.
        let obj = lp.c.iter().position(|&v| v == 1.)?;
        let mut channels = vec![];
        let mut integral = lp.is_int.clone();
        let mut fees = vec![];
        let mut costs = vec![];
        let binary = |j: usize| lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.;
        for i in 0..lp.num_cons {
            if lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]]
                .windows(2)
                .any(|t| t[0] >= t[1])
            {
                return None;
            }
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            let size = lp.row_ptr[i + 1] - lp.row_ptr[i];
            if size == 2 && row(lp, i).any(|(j, _)| lp.is_int[j]) {
                for (j, a) in row(lp, i) {
                    if a.abs() == 1. {
                        integral[j] = true;
                    }
                }
            }
            if row(lp, i).any(|(j, a)| j == obj && a == 1.) {
                for (j, v) in row(lp, i).filter(|&(_, a)| a < 0.) {
                    if binary(j) {
                        fees.push(j)
                    } else {
                        costs.push((j, -v as i64))
                    }
                }
            }
            if size < 3 || lp.lc[i] != 1. || !row(lp, i).all(|(j, a)| a == 1. && binary(j)) {
                continue;
            }
            let bits: Vec<_> = row(lp, i).map(|t| t.0).collect();
            let first = bits[0];
            for &k in &lp.row_idx[lp.col_ptr[first]..lp.col_ptr[first + 1]] {
                if lp.lc[k] != 0.
                    || lp.uc[k] != 0.
                    || !(size..=size + 1).contains(&(lp.row_ptr[k + 1] - lp.row_ptr[k]))
                {
                    continue;
                }
                let mut extra = row(lp, k).filter(|(j, _)| bits.binary_search(j).is_err());
                if let Some((code, -1.)) = extra.next()
                    && extra.next().is_none()
                    && !binary(code)
                {
                    let mut values: Vec<_> = bits.iter().map(|&j| (j, 0)).collect();
                    for (j, v) in row(lp, k) {
                        if j != code {
                            values[bits.binary_search(&j).ok()?].1 = v as i64;
                        }
                    }
                    channels.push(Channel { code, values });
                    break;
                }
            }
        }
        if integral.contains(&false)
            || !channels.iter().any(|t| t.values.len() >= 64)
            || channels.len() > 128
        {
            return None;
        }
        let mut order = fees;
        order.extend(
            channels
                .iter()
                .filter(|t| t.values.len() <= 16)
                .map(|t| t.code),
        );
        costs.sort_by_key(|t| std::cmp::Reverse(t.1));
        order.extend(costs.iter().map(|t| t.0));
        Some(Self {
            lp,
            obj,
            channels,
            order,
            end,
            limit: lp.ux[obj] as i64 + 1,
            point: None,
            nodes: 0,
            budget: u64::MAX,
        })
    }
    fn propagate(&self, b: &mut BoxBounds, trigger: Option<usize>) -> bool {
        let lp = self.lp;
        // Products are at most 10^14. The sum of all absolute
        // contributions plus a row side is below i64::MAX.
        let mut pending = vec![trigger.is_none(); lp.num_cons];
        let mut queue: Vec<usize> = if trigger.is_none() {
            (0..lp.num_cons).rev().collect()
        } else {
            vec![]
        };
        let enqueue = |j: usize, pending: &mut [bool], queue: &mut Vec<usize>| {
            for &i in &lp.row_idx[lp.col_ptr[j]..lp.col_ptr[j + 1]] {
                if !pending[i] {
                    pending[i] = true;
                    queue.push(i);
                }
            }
        };
        if let Some(j) = trigger {
            enqueue(j, &mut pending, &mut queue);
            enqueue(self.obj, &mut pending, &mut queue);
        }
        let mut work = 0;
        for _ in 0..40 {
            let mut changed = false;
            for c in &self.channels {
                let mut min = i64::MAX;
                let mut max = i64::MIN;
                let (l, u) = b[c.code];
                for &(j, v) in &c.values {
                    if v < l || v > u {
                        if b[j].0 > 0 {
                            return false;
                        }
                        if b[j].1 != 0 {
                            enqueue(j, &mut pending, &mut queue);
                        }
                        b[j].1 = 0;
                    }
                    if b[j].1 > 0 {
                        min = min.min(v);
                        max = max.max(v);
                    }
                }
                if min > max {
                    return false;
                }
                if b[c.code] != (min, max) {
                    enqueue(c.code, &mut pending, &mut queue);
                }
                b[c.code] = (min, max);
            }
            while let Some(i) = queue.pop() {
                pending[i] = false;
                work += 1;
                // A partial propagation only weakens pruning. At a leaf
                // verify the complete original assignment regardless.
                if work > lp.num_cons * 8 {
                    return true;
                }
                let mut min = 0;
                let mut max = 0;
                for (j, v) in row(lp, i) {
                    let (l, u) = b[j];
                    let a = v as i64;
                    min += a * if a > 0 { l } else { u };
                    max += a * if a > 0 { u } else { l };
                }
                let lower = lp.lc[i] as i64;
                let upper = lp.uc[i] as i64;
                if min > upper || max < lower {
                    return false;
                }
                if min >= lower && max <= upper {
                    continue;
                }
                for (j, v) in row(lp, i) {
                    let (mut l, mut u) = b[j];
                    if l == u || v == 0. {
                        continue;
                    }
                    let a = (v as i64).abs();
                    if min < lower {
                        let span = (max - lower) / a;
                        if v > 0. {
                            l = l.max(b[j].1 - span);
                        } else {
                            u = u.min(b[j].0 + span);
                        }
                    }
                    if max > upper {
                        let span = (upper - min) / a;
                        if v > 0. {
                            u = u.min(b[j].0 + span);
                        } else {
                            l = l.max(b[j].1 - span);
                        }
                    }
                    if l > u {
                        return false;
                    }
                    if b[j] != (l, u) {
                        changed = true;
                        enqueue(j, &mut pending, &mut queue);
                    }
                    b[j] = (l, u);
                }
            }
            if !changed {
                break;
            }
        }
        true
    }
    fn visit(&mut self, mut b: BoxBounds, depth: usize, trigger: Option<usize>) -> bool {
        if Instant::now() >= self.end || depth > 96 || self.nodes >= self.budget {
            return false;
        }
        self.nodes += 1;
        b[self.obj].1 = b[self.obj].1.min(self.limit - 1);
        if b[self.obj].0 > b[self.obj].1 || !self.propagate(&mut b, trigger) {
            return true;
        }
        let free = |&j: &usize| b[j].0 < b[j].1;
        let Some(j) = self
            .order
            .iter()
            .copied()
            .find(free)
            .or_else(|| (0..b.len()).find(free))
        else {
            // The propagation work cap may leave unchecked rows.
            // Check integers directly even above f64's exact range.
            for i in 0..self.lp.num_cons {
                let v: i64 = row(self.lp, i).map(|(k, a)| a as i64 * b[k].0).sum();
                if v < self.lp.lc[i] as i64 || v > self.lp.uc[i] as i64 {
                    return true;
                }
            }
            let x = b.iter().map(|t| t.0 as f64).collect::<Vec<_>>();
            if super::super::eval_primal(self.lp, &x).0 != 0. {
                return false;
            }
            self.limit = b[self.obj].0;
            self.point = Some(x);
            return true;
        };
        let (l, u) = b[j];
        let mid = if u - l <= 16 { l } else { l + (u - l) / 2 };
        let mut left = b.clone();
        left[j].1 = mid;
        b[j].0 = mid + 1;
        self.visit(left, depth + 1, Some(j)) && self.visit(b, depth + 1, Some(j))
    }
}
pub(in crate::search::mip) fn search(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    remaining: &mut u64,
) -> Option<super::super::MipResult> {
    let now = Instant::now();
    let end = now
        + deadline
            .map_or(std::time::Duration::from_secs(1), |d| {
                d.saturating_duration_since(now) / 3
            })
            .min(std::time::Duration::from_secs(4));
    let mut model = Model::read(lp, end)?;
    model.budget = *remaining;
    let b = lp
        .lx
        .iter()
        .zip(&lp.ux)
        .map(|(&l, &u)| (l as i64, u as i64))
        .collect();
    let done = model.visit(b, 0, None);
    *remaining -= model.nodes;
    let x = model.point?;
    let mut result = if done {
        super::super::checked_optimum(lp, x, model.limit as f64)?
    } else {
        let mut result = super::super::MipResult::unknown(lp.num_vars);
        result.offer(lp, x);
        result
    };
    result.nodes = model.nodes;
    Some(result)
}

#[test]
fn encoded_signed_values_match_exhaustive_search_and_obey_limits() {
    // A one-hot row with a missing zero coefficient in the code equation.
    let names: Vec<_> = (0..64).map(|i| format!("b{i}")).collect();
    let codes = (0..64)
        .filter(|i| *i != 32)
        .map(|i| format!("{:+} b{i}", i - 32))
        .collect::<Vec<_>>()
        .join(" ");
    for floor in [-21, 0, 7, 25] {
        let input = format!(
            "Min z\nSubject To\n one: {} = 1\n map: {codes} - z = 0\n range: 3 z >= {floor}\nBounds\n -32 <= z <= 31\nBinary {}\nGeneral z\nEnd",
            names.join(" + "),
            names.join(" ")
        );
        let mut lp = crate::lp_fmt::parse(&input).unwrap().lp;
        let opt = (-32..=31).find(|&v| 3 * v >= floor).unwrap() as f64;
        let mut budget = 100;
        let r = search(&lp, None, &mut budget).unwrap();
        assert_eq!(r.primal_obj, opt);
        assert_eq!(r.dual_bound, opt);
        assert_eq!(r.nodes, 100 - budget);
        let mut budget = 1;
        assert!(search(&lp, None, &mut budget).is_none());
        assert_eq!(budget, 0);
        lp.is_int[0] = false;
        assert!(Model::read(&lp, Instant::now()).is_none());
    }
}
