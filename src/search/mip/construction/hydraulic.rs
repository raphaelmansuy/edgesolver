//! Primal construction for directed flow networks with head losses and
//! triangulated pump curves. Restrict the support to a rooted tree. A
//! branch's flow then depends only on the destinations below it.
mod energy;
use super::{Instant, LinearProgram, Proposal, incident, row, unique_columns, valid};

fn coeff(lp: &LinearProgram, i: usize, j: usize) -> f64 {
    row(lp, i).find(|&(k, _)| k == j).map_or(0., |v| v.1)
}
fn width(lp: &LinearProgram, i: usize) -> usize {
    lp.row_ptr[i + 1] - lp.row_ptr[i]
}

struct Face {
    flag: usize,
    vars: [usize; 3],
    flow: [f64; 3],
    speed: [f64; 3],
    gain: [f64; 3],
    power: [f64; 3],
}
struct Pump {
    flow_row: usize,
    active: usize,
    installed: usize,
    speed: usize,
    gain: usize,
    power: usize,
    band: Vec<(f64, f64)>,
    faces: Vec<Face>,
}
impl Pump {
    fn read(lp: &LinearProgram, flow: usize, gain: usize) -> Option<Self> {
        let eq = incident(lp, gain)
            .find(|&i| lp.lc[i] == 0. && lp.uc[i] == 0. && coeff(lp, i, gain) == -1.)?;
        let weights: Vec<_> = row(lp, eq)
            .filter_map(|(j, _)| (j != gain).then_some(j))
            .collect();
        let w = *weights.first()?;
        let mut outputs = vec![];
        for i in incident(lp, w).filter(|&i| i != eq && lp.lc[i] == 0. && lp.uc[i] == 0.) {
            let j = row(lp, i).find(|&(_, a)| a == -1.)?.0;
            outputs.push((j, i));
        }
        let &(active, _) = outputs.iter().find(|&&(j, _)| lp.is_int[j])?;
        let &(speed, s) = outputs
            .iter()
            .find(|&&(j, _)| !lp.is_int[j] && lp.c[j] == 0.)?;
        let &(power, p) = outputs.iter().find(|&&(j, _)| lp.c[j] > 0.)?;
        let installed = incident(lp, active).find_map(|i| {
            if width(lp, i) != 2 {
                return None;
            }
            row(lp, i)
                .find(|&(j, _)| lp.is_int[j] && lp.c[j] > 0.)
                .map(|v| v.0)
        })?;
        let f = incident(lp, flow).find(|&i| {
            width(lp, i) > 3 && coeff(lp, i, active) > 0. && coeff(lp, i, flow) == -1.
        })?;
        let mut vertices = std::collections::BTreeMap::<usize, Vec<usize>>::new();
        for j in weights {
            let i = incident(lp, j)
                .find(|&i| lp.uc[i] == 0. && lp.lc[i] < 0. && coeff(lp, i, j) == 1.)?;
            for (k, a) in row(lp, i) {
                if lp.is_int[k] && a == -1. {
                    vertices.entry(k).or_default().push(j)
                }
            }
        }
        let mut faces = vec![];
        for (flag, v) in vertices {
            let vars: [usize; 3] = v.try_into().ok()?;
            let values = |i| vars.map(|j| coeff(lp, i, j));
            faces.push(Face {
                flag,
                vars,
                flow: values(f),
                speed: values(s),
                gain: values(eq),
                power: values(p),
            });
        }
        // Store speed limits as affine functions of flow.
        let mut limits = vec![];
        for i in incident(lp, flow).filter(|&i| {
            width(lp, i) == 3 && coeff(lp, i, active) != 0. && coeff(lp, i, speed) < 0.
        }) {
            let a = coeff(lp, i, speed);
            let b = coeff(lp, i, active);
            if lp.uc[i].is_finite() {
                limits.push(((lp.uc[i] - b) / a, -1. / a));
            }
            if lp.lc[i].is_finite() {
                limits.push(((lp.lc[i] - b) / a, 1. / a));
            }
        }
        valid(!faces.is_empty())?;
        Some(Self {
            flow_row: f,
            active,
            installed,
            speed,
            gain,
            power,
            band: limits,
            faces,
        })
    }
}

struct Pipe {
    link: usize,
    flow: usize,
    copy: usize,
    open: usize,
    loss: usize,
    size: usize,
    dimensions: usize,
    offset: f64,
    factor: f64,
    sizes: Vec<(usize, f64, f64)>,
    pumps: Vec<Pump>,
}
impl Pipe {
    fn read(lp: &LinearProgram, q: usize, head: &[bool]) -> Option<(usize, usize, Self)> {
        let pair = |integer: bool| {
            incident(lp, q).find_map(|i| {
                if width(lp, i) != 2 || lp.uc[i] != 0. || coeff(lp, i, q) != 1. {
                    return None;
                }
                row(lp, i)
                    .find(|&(j, a)| j != q && lp.is_int[j] == integer && a < 0.)
                    .map(|v| v.0)
            })
        };
        let open = pair(true)?;
        let copy = pair(false)?;
        let link = incident(lp, open)
            .find(|&i| lp.uc[i].is_finite() && width(lp, i) >= 5 && coeff(lp, i, open) > 0.)?;
        let mut ends = [None; 2];
        let mut pumps = vec![];
        let mut resistance = None;
        for (j, a) in row(lp, link).filter(|&(j, _)| j != open) {
            if head[j] {
                ends[usize::from(a > 0.)] = Some(j)
            } else if a > 0. {
                resistance = Some((j, a))
            } else {
                pumps.push(Pump::read(lp, q, j)?)
            }
        }
        let (loss, factor) = resistance?;
        let eq = incident(lp, loss).find(|&i| lp.lc[i] == 0. && lp.uc[i] == 0.)?;
        let mut sizes = vec![];
        for (j, a) in row(lp, eq).filter(|&(j, _)| j != loss) {
            let i = incident(lp, j)
                .find(|&i| width(lp, i) == 2 && coeff(lp, i, copy) == 1. && lp.uc[i].is_finite())?;
            sizes.push((j, lp.uc[i] - coeff(lp, i, j), -a));
        }
        sizes.sort_by(|a, b| a.1.total_cmp(&b.1));
        let first = sizes.first()?.0;
        let (size, dimensions) = incident(lp, first).find_map(|i| {
            if i == eq || lp.lc[i] != 0. || lp.uc[i] != 0. {
                return None;
            }
            row(lp, i)
                .find(|&(j, a)| !lp.is_int[j] && a == 1.)
                .map(|v| (v.0, i))
        })?;
        let offset = lp.uc[link] - coeff(lp, link, open);
        Some((
            ends[0]?,
            ends[1]?,
            Self {
                link,
                flow: q,
                copy,
                open,
                loss,
                size,
                dimensions,
                offset,
                factor,
                sizes,
                pumps,
            },
        ))
    }
}

type Weights = [f64; 3];
fn dot(a: Weights, b: Weights) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn mix(a: Weights, b: Weights, t: f64) -> Weights {
    std::array::from_fn(|j| a[j] + t * (b[j] - a[j]))
}

#[derive(Clone, Copy)]
struct Setting {
    change: f64,
    cost: f64,
    run: Option<(usize, usize, Weights)>,
}

impl Face {
    // Slicing a triangular operating patch by a prescribed flow gives a
    // segment. Intersect it with the speed envelope before sampling head.
    fn slice(&self, q: f64, band: &[(f64, f64)]) -> Option<(Weights, Weights)> {
        let mut cuts = vec![];
        for i in 0..3 {
            let j = (i + 1) % 3;
            let d = self.flow[j] - self.flow[i];
            if d == 0. {
                continue;
            }
            let t = (q - self.flow[i]) / d;
            if (-1e-9..=1. + 1e-9).contains(&t) {
                let mut v = [0.; 3];
                v[j] = t.clamp(0., 1.);
                v[i] = 1. - v[j];
                cuts.push(v);
            }
        }
        let a = *cuts.first()?;
        let b = *cuts.iter().max_by(|&&x, &&y| {
            let dist = |v: Weights| (0..3).map(|k| (v[k] - a[k]).abs()).sum::<f64>();
            dist(x).total_cmp(&dist(y))
        })?;
        let (mut l, mut h) = (0.0f64, 1.0f64);
        for &(base, slope) in band {
            let margin = |v| (dot(v, self.speed) - base - slope.abs() * q) * slope.signum();
            let (x, y) = (margin(a), margin(b));
            if x < -1e-9 && y < -1e-9 {
                return None;
            }
            if x < -1e-9 {
                l = l.max(x / (x - y))
            }
            if y < -1e-9 {
                h = h.min(x / (x - y))
            }
        }
        (l <= h).then(|| (mix(a, b, l), mix(a, b, h)))
    }
}

impl Pipe {
    fn fill(&self, lp: &LinearProgram, x: &mut [f64], q: f64) -> Option<()> {
        let &(bit, _, friction) = self.sizes.iter().find(|v| q <= v.1 + 1e-8)?;
        x[bit] = 1.;
        x[self.flow] = q;
        x[self.copy] = q;
        x[self.size] = -coeff(lp, self.dimensions, bit);
        x[self.loss] = friction;
        x[self.open] = f64::from(q > 0.);
        Some(())
    }
    fn options(
        &self,
        lp: &LinearProgram,
        q: f64,
        step: f64,
        required: Option<f64>,
    ) -> Vec<Setting> {
        let Some(&(_, _, loss)) = self.sizes.iter().find(|v| q <= v.1 + 1e-8) else {
            return vec![];
        };
        let change = self.offset - self.factor * loss;
        let mut out = vec![Setting {
            change,
            cost: lp.c[self.open],
            run: None,
        }];
        for (k, pump) in self.pumps.iter().enumerate() {
            for (f, face) in pump.faces.iter().enumerate() {
                let Some((a, b)) = face.slice(q, &pump.band) else {
                    continue;
                };
                let mut push = |v| {
                    out.push(Setting {
                        change: change + dot(v, face.gain),
                        cost: lp.c[self.open]
                            + lp.c[pump.installed]
                            + lp.c[pump.power] * dot(v, face.power),
                        run: Some((k, f, v)),
                    })
                };
                push(a);
                push(b);
                let (s, t) = (
                    (change + dot(a, face.gain)) / step,
                    (change + dot(b, face.gain)) / step,
                );
                if let Some(goal) = required {
                    let z = (goal / step - s) / (t - s);
                    if (0.0..=1.).contains(&z) {
                        push(mix(a, b, z));
                    }
                } else if (s - t).abs() > 1e-8 && s.abs().max(t.abs()) < 1000. {
                    for z in s.min(t).ceil() as i32..=s.max(t).floor() as i32 {
                        push(mix(a, b, (z as f64 - s) / (t - s)));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let mut best = f64::NEG_INFINITY;
        out.retain(|v| {
            if let Some(goal) = required {
                return v.change >= goal - 1e-9;
            }
            let level = (v.change / step + 1e-8).floor();
            if level <= best {
                return false;
            }
            best = level;
            true
        });
        out
    }
}

struct Network {
    nodes: Vec<usize>,
    pressure: f64,
    demand: f64,
    pipes: Vec<Vec<Option<Pipe>>>,
}

impl Network {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let mut head = vec![false; lp.num_vars];
        let mut fixed = None;
        let mut balance = vec![];
        for i in 0..lp.num_cons {
            if width(lp, i) == 1 && lp.lc[i] > 0. {
                let (j, a) = row(lp, i).next()?;
                if !lp.is_int[j] && a == 1. {
                    head[j] = true;
                    if lp.lc[i] == lp.uc[i] {
                        valid(fixed.replace((j, lp.lc[i])).is_none())?;
                    }
                }
            } else if width(lp, i) > 1
                && lp.lc[i] == lp.uc[i]
                && lp.lc[i] != 0.
                && row(lp, i).all(|(j, a)| !lp.is_int[j] && a.abs() == 1.)
            {
                balance.push(i);
            }
        }
        let (source, pressure) = fixed?;
        let n = balance.len();
        valid((3..=10).contains(&n) && unique_columns(lp))?;
        let mut arcs = std::collections::BTreeSet::new();
        let mut demand = None;
        for i in balance {
            if lp.lc[i] < 0. {
                let v = -lp.lc[i];
                valid(demand.replace(v).is_none_or(|u| u == v))?;
            }
            for (j, _) in row(lp, i) {
                arcs.insert(j);
            }
        }
        valid(arcs.len() == n * (n - 1) / 2)?;
        let mut links = vec![];
        let mut nodes = vec![];
        for q in arcs {
            let (a, b, pipe) = Pipe::read(lp, q, &head)?;
            nodes.extend([a, b]);
            links.push((a, b, pipe));
        }
        nodes.sort_unstable();
        nodes.dedup();
        valid(nodes.len() == n)?;
        // A complete acyclic orientation has distinct indegrees 0..n-1.
        nodes.sort_by_key(|j| links.iter().filter(|v| v.1 == *j).count());
        valid(nodes[0] == source)?;
        let mut pipes: Vec<Vec<_>> = (0..n).map(|_| (0..n).map(|_| None).collect()).collect();
        for (a, b, pipe) in links {
            let i = nodes.iter().position(|&v| v == a)?;
            let j = nodes.iter().position(|&v| v == b)?;
            valid(i < j && pipes[i][j].replace(pipe).is_none())?;
        }
        Some(Self {
            nodes,
            pipes,
            pressure,
            demand: demand?,
        })
    }
}

#[derive(Clone, Copy)]
struct Entry {
    price: f64,
    subset: usize,
    setting: usize,
    next: usize,
}
const EMPTY: Entry = Entry {
    price: f64::INFINITY,
    subset: 0,
    setting: 0,
    next: 0,
};

impl Network {
    fn tree(&self, lp: &LinearProgram, end: Instant, step: f64) -> Option<Vec<f64>> {
        let n = self.nodes.len();
        let count = 1usize << (n - 1);
        let levels = (lp.ux[self.nodes[0]] - self.pressure) / step;
        valid((0.0..500.).contains(&levels))?;
        let depth = 1 + levels as usize;
        valid(depth <= 500 && n * count * depth <= 2_000_000)?;
        let mut table = vec![vec![vec![]; count]; n];
        let mut selected = vec![vec![None; n]; n];
        for i in (0..n).rev() {
            table[i][0] = vec![Entry { price: 0., ..EMPTY }; depth];
            let mut branch = vec![vec![]; count];
            for mask in (1..count).filter(|&v| v % (1 << i) == 0) {
                valid(Instant::now() < end)?;
                let j = 1 + mask.trailing_zeros() as usize;
                let bit = 1 << (j - 1);
                let below = &table[j][mask ^ bit];
                let q = mask.count_ones() as f64 * self.demand;
                let opts = self.pipes[i][j].as_ref()?.options(lp, q, step, None);
                // Round pressure DOWN only for search. Propagate the true
                // changes during reconstruction and check all original rows.
                let mut costs = vec![EMPTY; depth];
                for (k, opt) in opts.iter().enumerate() {
                    let gain = (opt.change / step + 1e-8).floor() as i64;
                    if gain.unsigned_abs() >= depth as u64 {
                        continue;
                    }
                    for (h, e) in costs.iter_mut().enumerate() {
                        let next = (h as i64 + gain) as usize;
                        let Some(child) = below.get(next) else {
                            continue;
                        };
                        let price = child.price + opt.cost;
                        if price < e.price {
                            *e = Entry {
                                price,
                                subset: mask,
                                setting: k,
                                next,
                            };
                        }
                    }
                }
                branch[mask] = costs;
                // Partition destinations into child branches. The smallest
                // remaining vertex must head one branch, by topological order.
                let mut best = vec![EMPTY; depth];
                let mut part = mask;
                while part != 0 {
                    if part & bit != 0 {
                        let rest = &table[i][mask ^ part];
                        for (h, e) in best.iter_mut().enumerate() {
                            let route = branch[part][h];
                            let price = route.price + rest[h].price;
                            if price < e.price {
                                *e = Entry { price, ..route };
                            }
                        }
                    }
                    part = (part - 1) & mask;
                }
                table[i][mask] = best;
            }
        }
        let mut x = vec![0.; lp.num_vars];
        x[self.nodes[0]] = self.pressure;
        let mut stack = vec![(0, count - 1, 0)];
        while let Some((i, mut mask, h)) = stack.pop() {
            while mask != 0 {
                let e = table[i][mask][h];
                valid(e.price.is_finite() && e.subset != 0)?;
                let j = 1 + e.subset.trailing_zeros() as usize;
                let q = e.subset.count_ones() as f64 * self.demand;
                let pipe = self.pipes[i][j].as_ref()?;
                let option = pipe.options(lp, q, step, None)[e.setting];
                x[self.nodes[j]] = x[self.nodes[i]] + option.change;
                selected[i][j] = Some((q, option));
                stack.push((j, e.subset ^ (1 << (j - 1)), e.next));
                mask ^= e.subset;
            }
        }
        // Spend the common downstream pressure slack. A smaller gain on
        // one edge lowers the head of every descendant by the same amount.
        for i in 0..n {
            for j in i + 1..n {
                let Some((q, op)) = selected[i][j] else {
                    continue;
                };
                let mut below = vec![j];
                for (k, _) in self.nodes.iter().enumerate().skip(j + 1) {
                    if below.iter().any(|&v| selected[v][k].is_some()) {
                        below.push(k)
                    }
                }
                let slack = below
                    .iter()
                    .map(|&v| x[self.nodes[v]] - self.pressure)
                    .fold(f64::INFINITY, f64::min);
                if slack <= 1e-9 {
                    continue;
                }
                let pipe = self.pipes[i][j].as_ref()?;
                let demand = op.change - slack;
                if let Some(better) = pipe
                    .options(lp, q, step, Some(demand))
                    .into_iter()
                    .find(|v| v.cost < op.cost && v.change >= demand - 1e-9)
                {
                    for k in below {
                        x[self.nodes[k]] += better.change - op.change
                    }
                    selected[i][j] = Some((q, better));
                }
            }
        }
        for (pipes, uses) in self.pipes.iter().zip(selected) {
            for (p, choice) in pipes.iter().zip(uses) {
                let Some(pipe) = p else { continue };
                pipe.fill(lp, &mut x, choice.map_or(0., |v| v.0))?;
                if let Some((k, f, v)) = choice.and_then(|v| v.1.run) {
                    let pump = &pipe.pumps[k];
                    let face = &pump.faces[f];
                    x[pump.active] = 1.;
                    x[pump.installed] = 1.;
                    x[face.flag] = 1.;
                    for (j, w) in face.vars.into_iter().zip(v) {
                        x[j] = w
                    }
                    x[pump.speed] = dot(v, face.speed);
                    x[pump.gain] = dot(v, face.gain);
                    x[pump.power] = dot(v, face.power);
                }
            }
        }
        for i in 0..lp.num_cons {
            if width(lp, i) == 1 && lp.lc[i] == lp.uc[i] {
                let (j, a) = row(lp, i).next()?;
                x[j] = lp.lc[i] / a;
            }
        }
        Some(x)
    }
}

pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    if lp.num_vars < 1000 || lp.c.iter().any(|&v| v < 0.) {
        return None;
    }
    let model = Network::read(lp)?;
    let mut best = None;
    let mut value = f64::INFINITY;
    for step in [1., 0.25] {
        if let Some(x) = model.tree(lp, end, step) {
            let (err, z) = super::super::eval_primal(lp, &x);
            if err <= 1e-7 && z < value {
                best = Some(x);
                value = z;
            }
        }
    }
    let point = best?;
    let bound = model.energy(lp).unwrap_or(f64::NEG_INFINITY);
    Some(Proposal {
        point: Some(point),
        bound,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_flow_section_obeys_both_speed_limits() {
        let f = Face {
            flag: 0,
            vars: [1, 2, 3],
            flow: [0., 0., 2.],
            speed: [0., 4., 2.],
            gain: [0.; 3],
            power: [0.; 3],
        };
        let (a, b) = f.slice(1., &[(1., 0.5), (2., -0.5)]).unwrap();
        for v in [a, b] {
            assert_eq!(dot(v, f.flow), 1.);
            assert_eq!(v.iter().sum::<f64>(), 1.);
            assert!(v.iter().all(|&x| x >= 0.));
        }
        assert_eq!((dot(a, f.speed) - dot(b, f.speed)).abs(), 1.);
        assert!(f.slice(1., &[(2., 1.), (1., -0.5)]).is_none());
        assert!(f.slice(3., &[]).is_none());
        assert_eq!(f.slice(2., &[]).unwrap().0, [0., 0., 1.]);
    }
}
