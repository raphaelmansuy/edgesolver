//! A path of self-stress modes has a scalar interface. For q = a + N t,
//! equilibrium is automatic and compatibility requires N^T diag(1/E) σ = 0.
//! Eliminate one mode at a time, carrying an affine interface law.
use super::super::{incident, matches_row, unique_columns, valid};
use super::{
    Bar, Instant, LinearProgram,
    interval::{I, pt},
};
use std::collections::BTreeMap;
const INF: f64 = f64::INFINITY;
const NEG: f64 = f64::NEG_INFINITY;

#[derive(Clone, Copy)]
struct Section {
    area: I,
    stress: I,
    price: f64,
}

// The heuristic can guess the formulation. A dual bound needs implications
// checked on the original rows, including every binary-product gate.
fn verify(lp: &LinearProgram, bars: &[Bar], dofs: &[usize]) -> Option<Vec<Vec<Section>>> {
    valid(lp.c0 == 0. && unique_columns(lp))?;
    let has = |terms: &[(usize, f64)], lo, hi| {
        incident(lp, terms[0].0)
            .any(|i| lp.lc[i] >= lo && lp.uc[i] <= hi && matches_row(lp, i, terms))
    };
    let mut used = vec![false; lp.num_vars];
    bars.iter()
        .map(|b| {
            let (x, q, y, s) = (b.area, b.force, b.stress, b.limit);
            valid(
                !std::mem::replace(&mut used[q], true)
                    && b.levels.len() <= 5
                    && [b.base, s, b.stiffness, b.buckling, lp.c[x]]
                        .iter()
                        .all(|v| (1e-10..=1e8).contains(v))
                    && b.base.fract() == 0.
                    && has(&[(y, 1.)], -s, INF)
                    && has(&[(y, 1.)], NEG, s)
                    && has(&[(x, -b.buckling), (y, -1.)], NEG, 0.)
                    && has(&[(y, -1.), (b.strain, b.stiffness)], 0., 0.),
            )?;
            let mut geometry = vec![(b.strain, -1.)];
            for &(j, a) in &b.direction {
                valid(a.abs() <= 1e8)?;
                geometry.push((dofs[j], a));
            }
            valid(has(&geometry, 0., 0.))?;
            let mut balance = vec![(q, -1.), (y, b.base)];
            let section = |area: f64| Section {
                area: pt(area),
                stress: I((-b.buckling * area).next_down().max(-s), s),
                price: (lp.c[x] * area).next_down(),
            };
            let mut area = b.base;
            let mut levels = vec![section(area)];
            let mut prev = None;
            for &(z, p, w) in &b.levels {
                valid(
                    lp.is_int[z]
                        && lp.lx[z] >= 0.
                        && lp.ux[z] <= 1.
                        && w.fract() == 0.
                        && (1.0..=1e8).contains(&w)
                        && has(&[(p, 1.), (z, -s)], NEG, 0.)
                        && has(&[(p, 1.), (z, s)], 0., INF)
                        && has(&[(p, 1.), (z, s), (y, -1.)], NEG, s)
                        && has(&[(p, 1.), (z, -s), (y, -1.)], -s, INF),
                )?;
                if let Some(k) = prev {
                    valid(has(&[(k, 1.), (z, -1.)], 0., INF))?;
                }
                prev = Some(z);
                balance.push((p, w));
                area += w;
                levels.push(section(area));
            }
            valid(has(&balance, 0., 0.))?;
            Some(levels)
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Mode {
    j: usize,
    a: I,
    b: I,
    c: I,
}
#[derive(Default)]
struct Cell {
    private: Vec<Mode>,
    right: Option<Mode>,
    residual: I,
    choices: Vec<Choice>,
}

fn path(bars: &[Bar], load: &[f64], sections: &[Vec<Section>]) -> Option<Vec<Cell>> {
    let (m, n) = (bars.len(), load.len());
    let dim = m.checked_sub(n)?;
    valid((2..=64).contains(&dim) && load.iter().all(|v| v.abs() <= 1e8))?;
    let mut rows = vec![vec![pt(0.); m + 1]; n];
    for (j, bar) in bars.iter().enumerate() {
        for &(i, a) in &bar.direction {
            rows[i][j] = pt(a)
        }
    }
    for (r, &f) in rows.iter_mut().zip(load) {
        r[m] = pt(f)
    }
    let mut free: Vec<_> = (0..m).collect();
    let mut pivot = vec![None; m];
    for i in 0..n {
        // Prefer sparse pivots to expose local null vectors.
        let mut best = (usize::MAX, 0., 0, 0);
        for (pos, &j) in free.iter().enumerate() {
            let (mut count, mut peak, mut k) = (0, 0., i);
            for (h, r) in rows.iter().enumerate().skip(i) {
                let v = r[j].mid().abs();
                if v > 1e-8 {
                    count += 1;
                    if v > peak {
                        peak = v;
                        k = h;
                    }
                }
            }
            if count > 0 && (count, -peak) < (best.0, best.1) {
                best = (count, -peak, pos, k);
            }
        }
        let j = free.remove(best.2);
        rows.swap(i, best.3);
        pivot[j] = Some(i);
        let inv = rows[i][j].inv()?;
        for x in &mut rows[i] {
            *x = *x * inv;
            valid(x.bounded())?;
        }
        rows[i][j] = pt(1.);
        let current = rows[i].clone();
        for (h, r) in rows.iter_mut().enumerate() {
            let f = r[j];
            if h == i || f == pt(0.) {
                continue;
            }
            for (x, &y) in r.iter_mut().zip(&current) {
                if y != pt(0.) {
                    *x = *x - f * y;
                    valid(x.bounded())?;
                }
            }
            r[j] = pt(0.);
        }
    }

    let mut cells: Vec<_> = (0..dim).map(|_| Cell::default()).collect();
    let mut edges = vec![vec![]; dim];
    for (j, bar) in bars.iter().enumerate() {
        let mut a = pivot[j].map_or(pt(0.), |i| rows[i][m]);
        let mut active = vec![];
        for (k, &col) in free.iter().enumerate() {
            let b = pivot[j].map_or(pt(f64::from(j == col)), |i| -rows[i][col]);
            if b.mid().abs() > 1e-7 {
                b.inv()?;
                active.push((k, b));
            } else if b != pt(0.) {
                // A small coefficient need not be zero. Relax its contribution
                // to BOTH equilibrium and the corresponding virtual work.
                a = a + (b * sections[col].last()?.area * pt(bars[col].limit)).sym();
                cells[k].residual =
                    cells[k].residual + (b * pt(bar.limit) * pt(bar.stiffness).inv()?).sym();
            }
        }
        valid(a.bounded())?;
        match *active.as_slice() {
            [(k, b)] => cells[k].private.push(Mode { j, a, b, c: pt(0.) }),
            [(k, b), (l, c)] => {
                edges[k].push((l, Mode { j, a, b, c }));
                edges[l].push((k, Mode { j, a, b: c, c: b }));
            }
            _ => return None,
        }
    }
    valid(
        edges.iter().all(|e| e.len() <= 2)
            && edges.iter().map(Vec::len).sum::<usize>() == 2 * (dim - 1),
    )?;
    let mut at = (0..dim)
        .filter(|&i| edges[i].len() == 1)
        .min_by_key(|&i| cells[i].private.len())?;
    let mut out = vec![];
    let mut seen = vec![false; dim];
    loop {
        seen[at] = true;
        let mut cell = std::mem::take(&mut cells[at]);
        let next = edges[at].iter().find(|(i, _)| !seen[*i]);
        cell.right = next.map(|e| e.1);
        out.push(cell);
        let Some(&(i, _)) = next else { break };
        at = i;
    }
    (out.len() == dim).then_some(out)
}

struct Choice {
    t: I,
    h: I,
    k: I,
    price: f64,
    suffix: f64,
    levels: Vec<usize>,
}
fn add(a: f64, b: f64) -> f64 {
    (a + b).next_down()
}
fn compile(
    cells: &mut [Cell],
    bars: &[Bar],
    sections: &[Vec<Section>],
    end: Instant,
) -> Option<()> {
    let mut left = pt(0.);
    for cell in cells {
        let right = cell.right.map_or(pt(0.), |v| {
            v.b * pt(bars[v.j].limit) * pt(bars[v.j].stiffness.recip().next_up())
        });
        let outside = left.sym() + right.sym();
        left = cell.right.map_or(pt(0.), |v| {
            v.c * pt(bars[v.j].limit) * pt(bars[v.j].stiffness.recip().next_up())
        });
        let mut count = 1;
        for v in &cell.private {
            count *= sections[v.j].len();
            valid(count <= 20000)?;
        }
        'local: for mut id in 0..count {
            if id % 256 == 0 {
                valid(Instant::now() < end)?;
            }
            let mut levels = vec![];
            let (mut t, mut h, mut k, mut price) = (I(-1e20, 1e20), cell.residual, pt(0.), 0.);
            for v in &cell.private {
                let r = &sections[v.j];
                levels.push(id % r.len());
                let s = r[id % r.len()];
                id /= r.len();
                let Some(u) = t.meet((s.area * s.stress - v.a) * v.b.inv()?) else {
                    continue 'local;
                };
                t = u;
                let w = v.b * (s.area * pt(bars[v.j].stiffness)).inv()?;
                h = h + w * v.a;
                k = k + w * v.b;
                price = add(price, s.price);
            }
            valid(k.0 > 0. && k.bounded() && h.bounded())?;
            if let Some(t) = t.meet((outside - h) * k.inv()?) {
                cell.choices.push(Choice {
                    t,
                    h,
                    k,
                    price,
                    suffix: price,
                    levels,
                });
            }
        }
        cell.choices.sort_by(|u, v| u.price.total_cmp(&v.price));
        cell.choices.first()?;
    }
    Some(())
}

// Price adjacent cells backwards. Their shared stress must agree with the
// force law and with BOTH local compatibility equations.
fn suffix(cells: &mut [Cell], bars: &[Bar], sections: &[Vec<Section>], end: Instant) -> Option<()> {
    let extent =
        |v: Mode, b: I| (b * pt(bars[v.j].limit) * pt(bars[v.j].stiffness.recip().next_up())).sym();
    for i in (0..cells.len() - 1).rev() {
        let (prev, rest) = cells.split_at_mut(i + 1);
        let next = &rest[0];
        let outside_l = if i == 0 {
            pt(0.)
        } else {
            let l = prev[i - 1].right?;
            extent(l, l.c)
        };
        let outside_r = next.right.map_or(pt(0.), |r| extent(r, r.b));
        let cell = &mut prev[i];
        let v = cell.right?;
        let e = pt(bars[v.j].stiffness);
        let (x, y) = (e * v.b.inv()?, e * v.c.inv()?);
        let right: Vec<_> = next
            .choices
            .iter()
            .map(|r| ((outside_r - r.h - r.k * r.t) * y, v.c * r.t, r.suffix))
            .collect();
        let sizes = &sections[v.j];
        for u in &mut cell.choices {
            valid(Instant::now() < end)?;
            let s = (outside_l - u.h - u.k * u.t) * x;
            let q = v.a + v.b * u.t;
            let mut best = INF;
            for &(t, f, w) in &right {
                if add(w, sizes[0].price) >= best {
                    break;
                }
                let Some(shared) = s.meet(t) else { continue };
                for a in sizes {
                    if shared
                        .meet(a.stress)
                        .is_some_and(|p| (p * a.area).meet(q + f).is_some())
                    {
                        best = best.min(add(w, a.price));
                        break;
                    }
                }
            }
            u.suffix = add(u.price, best);
        }
        cell.choices.sort_by(|a, b| a.suffix.total_cmp(&b.suffix));
    }
    Some(())
}

#[derive(Clone, Copy, Debug)]
struct State {
    t: I,
    p: I,
    q: I,
    cost: f64,
    trace: (usize, usize, usize),
}
impl State {
    fn key(self, scale: f64) -> [i64; 4] {
        [
            self.t.0.max(-0.5) * 0.15,
            self.t.1.min(0.5) * 0.15,
            self.p.mid() * 0.4,
            self.q.mid() * 0.05,
        ]
        .map(|x| (x * scale).round() as i64)
    }
    fn merge(&mut self, r: Self, beam: bool) {
        if beam {
            if r.cost < self.cost {
                *self = r
            }
        } else {
            self.t = self.t.hull(r.t);
            self.p = self.p.hull(r.p);
            self.q = self.q.hull(r.q);
            self.cost = self.cost.min(r.cost);
        }
    }
}

struct Chain<'a> {
    cells: &'a [Cell],
    bars: &'a [Bar],
    sections: &'a [Vec<Section>],
    end: Instant,
}
impl Chain<'_> {
    // The beam can suggest a design but never supplies a lower bound.
    // A complete pass may coarsen intervals, never drop a cheap prefix.
    fn transfer(&self, mut cap: f64, beam: bool, scale: f64) -> Option<(f64, Option<Vec<usize>>)> {
        let mut paths = vec![State {
            t: I(-1e20, 1e20),
            p: pt(0.),
            q: pt(0.),
            cost: 0.,
            trace: (0, 0, 0),
        }];
        let mut history = vec![];
        let mut winner = None;
        for (i, cell) in self.cells.iter().enumerate() {
            let mut buckets = BTreeMap::<_, State>::new();
            let floor = self.cells.get(i + 1).map_or(0., |c| c.choices[0].suffix);
            for (id, r) in paths.iter().enumerate() {
                valid(Instant::now() < self.end)?;
                for (k, u) in cell.choices.iter().enumerate() {
                    if add(r.cost, u.suffix) >= cap {
                        break;
                    }
                    let Some(t) = r.t.meet(u.t) else { continue };
                    let (g, m) = (r.p + u.h, r.q + u.k);
                    let inv = m.inv()?;
                    let cost = add(r.cost, u.price);
                    let Some(v) = cell.right else {
                        if t.meet(-g * inv).is_some() && cost < cap {
                            cap = cost;
                            winner = Some((id, k, 0));
                        }
                        continue;
                    };
                    let e = pt(self.bars[v.j].stiffness);
                    let w = v.b * e.inv()?;
                    let cross = (v.b * v.c).inv()?;
                    for (l, s) in self.sections[v.j].iter().enumerate() {
                        let cost = add(cost, s.price);
                        if add(cost, floor) >= cap {
                            break;
                        }
                        let Some(t) = t.meet((-w * s.stress - g) * inv) else {
                            continue;
                        };
                        // g + m t + b σ/E = 0, A σ = a + b t + c t'.
                        // Schur complement gives c σ/E = p' + q' t'.
                        let ea = e * s.area;
                        let d = ea * m + v.b * v.b;
                        let f = v.c * d.inv()?;
                        let state = State {
                            t: (-ea * g - v.b * v.a - d * t) * cross,
                            p: f * (m * v.a - v.b * g),
                            q: f * v.c * m,
                            cost,
                            trace: (id, k, l),
                        };
                        valid(state.t.bounded() && state.p.bounded() && state.q.bounded())?;
                        buckets
                            .entry(state.key(scale))
                            .and_modify(|x| x.merge(state, beam))
                            .or_insert(state);
                        valid(buckets.len() <= 50000)?;
                    }
                }
            }
            if beam {
                history.push(paths);
            }
            paths = buckets.into_values().collect();
            if beam {
                paths.sort_by(|a, b| a.cost.total_cmp(&b.cost));
                paths.truncate(400);
            }
            if paths.is_empty() {
                break;
            }
        }
        let design = winner.filter(|_| beam).map(|mut trace| {
            let mut levels = vec![0; self.bars.len()];
            for (cell, layer) in self.cells.iter().zip(history).rev() {
                let (id, k, l) = trace;
                for (v, &idx) in cell.private.iter().zip(&cell.choices[k].levels) {
                    levels[v.j] = idx;
                }
                if let Some(v) = cell.right {
                    levels[v.j] = l;
                }
                trace = layer[id].trace;
            }
            levels
        });
        Some((cap, design))
    }
}

pub(super) fn solve(
    lp: &LinearProgram,
    bars: &[Bar],
    dofs: &[usize],
    load: &[f64],
    cutoff: f64,
    end: Instant,
) -> Option<(f64, Option<Vec<usize>>)> {
    let sections = verify(lp, bars, dofs)?;
    let mut cells = path(bars, load, &sections)?;
    compile(&mut cells, bars, &sections, end)?;
    suffix(&mut cells, bars, &sections, end)?;
    let mut bound = cells[0].choices[0].suffix;
    valid(bound < 1e30)?;
    let chain = Chain {
        cells: &cells,
        bars,
        sections: &sections,
        end,
    };
    let (target, design) = chain.transfer(cutoff, true, 800.).unwrap_or((cutoff, None));
    for scale in [6000., 24000.] {
        let Some((value, _)) = chain.transfer(target, false, scale) else {
            break;
        };
        bound = bound.max(value);
        if bound >= target - 1e-7 {
            break;
        }
    }
    (bound < 1e30).then_some((bound, design))
}
