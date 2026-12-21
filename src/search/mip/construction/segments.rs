//! Weighted interval decomposition. For each layer w the required number
//! of intervals on a line is its initial height plus every positive jump.
//! Different lines share the same stock of intervals (take a maximum).
use super::{Instant, LinearProgram, row, valid};
use std::collections::HashSet;

const MAX: usize = 12;
type Counts = [u8; MAX];
fn partitions(sum: usize, w: usize, c: &mut Counts, out: &mut Vec<Counts>) {
    if w == 0 {
        if sum == 0 {
            out.push(*c)
        }
        return;
    }
    for k in 0..=sum / w {
        c[w - 1] = k as u8;
        partitions(sum - k * w, w - 1, c, out)
    }
}
fn size(c: &Counts) -> usize {
    c.iter().map(|&v| v as usize).sum()
}

struct Line {
    heights: Vec<usize>,
    remaining: Vec<usize>,
}
impl Line {
    fn new(heights: Vec<usize>) -> Self {
        let mut remaining = vec![0; heights.len() + 1];
        for i in (0..heights.len()).rev() {
            let prev = if i == 0 { 0 } else { heights[i - 1] };
            remaining[i] = remaining[i + 1] + heights[i].saturating_sub(prev);
        }
        Self { heights, remaining }
    }
    fn fit(
        &self,
        options: &[Vec<Counts>],
        stock: Counts,
        beam: usize,
        end: Instant,
    ) -> Option<Vec<Counts>> {
        let mut search = Search {
            line: self,
            options,
            dead: HashSet::new(),
            path: vec![],
            end,
            calls: 0,
        };
        search.visit([0; MAX], stock, beam)?.then_some(search.path)
    }
}
struct Search<'a> {
    line: &'a Line,
    options: &'a [Vec<Counts>],
    dead: HashSet<(usize, Counts, Counts)>,
    path: Vec<Counts>,
    end: Instant,
    calls: usize,
}
impl Search<'_> {
    fn visit(&mut self, prev: Counts, left: Counts, budget: usize) -> Option<bool> {
        let i = self.path.len();
        if i == self.line.heights.len() {
            return Some(true);
        }
        self.calls += 1;
        if self.calls.is_multiple_of(512) && Instant::now() >= self.end {
            return None;
        }
        if self.dead.contains(&(i, prev, left)) {
            return Some(false);
        }
        for &parts in &self.options[self.line.heights[i]] {
            let mut avail = left;
            let mut cost = 0;
            let mut possible = true;
            for k in 0..MAX {
                let used = parts[k].saturating_sub(prev[k]);
                if used > avail[k] {
                    possible = false;
                    break;
                }
                avail[k] -= used;
                cost += (k + 1) * used as usize;
            }
            if !possible || cost + self.line.remaining[i + 1] > budget {
                continue;
            }
            self.path.push(parts);
            if self.visit(parts, avail, budget - cost)? {
                return Some(true);
            }
            self.path.pop();
        }
        if self.dead.len() < 100000 {
            self.dead.insert((i, prev, left));
        }
        Some(false)
    }
}

struct Layout {
    w: usize,
    width: usize,
    lines: Vec<Line>,
    total: usize,
    scale: usize,
}
impl Layout {
    fn read(lp: &LinearProgram) -> Option<Self> {
        if lp.num_cons < 8 || lp.c0 != 0. || lp.c.iter().filter(|&&v| v != 0.).count() != 1 {
            return None;
        }
        let obj = lp.c.iter().position(|&v| v == 1.)?;
        let w = (lp.row_ptr[1] - lp.row_ptr[0]).checked_sub(1)?;
        valid((2..=MAX).contains(&w) && obj > 2 + w && lp.row_ptr[3] - lp.row_ptr[2] == w)?;
        let total = obj - 2;
        let cells = total / w - 1;
        valid(total == (cells + 1) * w && cells + 2 < lp.num_cons && cells <= 4096)?;
        let width = (lp.row_ptr[cells + 2 + 1] - lp.row_ptr[cells + 2] == 2)
            .then(|| (cells + 2..lp.num_cons).find(|&i| lp.row_ptr[i + 1] - lp.row_ptr[i] > 3))??;
        let width = lp.row_ptr[width + 1] - lp.row_ptr[width] - 1;
        valid((2..=64).contains(&width) && cells % width == 0)?;
        let steps = cells / width * w * (width - 1);
        let last = cells + 2 + 8 * steps + cells / width * w;
        valid(lp.num_vars == obj + 1 + 10 * steps && lp.num_cons == last + 1 + 3 * steps)?;
        let eq = |i: usize| lp.lc[i] == 0. && lp.uc[i] == 0.;
        for i in 0..=1 {
            valid(
                eq(i)
                    && row(lp, i).eq((0..w)
                        .map(|j| (j, if i == 0 { -((j + 1) as f64) } else { -1. }))
                        .chain([(total + i, 1.)])),
            )?;
        }
        valid(lp.is_int[..total].iter().all(|&v| v) && lp.lx[..total].iter().all(|&v| v == 0.))?;
        let mut heights = vec![];
        for i in 0..cells {
            let b = -lp.lc[i + 2];
            valid(lp.uc[i + 2] == -b && b.fract() == 0. && (0.0..=MAX as f64).contains(&b))?;
            valid(row(lp, i + 2).eq((0..w).map(|j| ((i + 1) * w + j, -((j + 1) as f64)))))?;
            heights.push(b as usize);
        }
        let scale = row(lp, last).next()?.1;
        valid(
            scale.fract() == 0.
                && (1.0..=100000.).contains(&scale)
                && eq(last)
                && row(lp, last).eq([(total, scale), (total + 1, 1.), (obj, -1.)]),
        )?;
        // Only the inequalities needed for the relaxation are matched.
        // Unused sign indicators can restrict the full model further.
        for g in 0..cells / width * w {
            let a = cells + 2 + g * (8 * (width - 1) + 1);
            let first = w + g / w * width * w + g % w;
            let z = obj + 1 + g * (width - 1) * 10;
            let b = a + 8 * (width - 1);
            valid(
                lp.uc[b] == 0.
                    && row(lp, b).eq([(g % w, -1.), (first, 1.)]
                        .into_iter()
                        .chain((0..width - 1).map(|t| (z + 10 * t + 1, 1.)))),
            )?;
            for t in 0..width - 1 {
                let j = z + 10 * t;
                let i = a + 8 * t;
                let r = last + 1 + 3 * (g * (width - 1) + t);
                let u = first + t * w;
                valid(
                    eq(r)
                        && row(lp, r).eq([(u, -1.), (u + w, 1.), (j, -1.)])
                        && eq(i)
                        && row(lp, i).eq([(j, 1.), (j + 2, -1.)])
                        && eq(i + 1)
                        && row(lp, i + 1).eq([(j + 1, 1.), (j + 3, -1.)])
                        && lp.lx[j + 1] >= 0.
                        && lp.uc[i + 3] == 0.
                        && row(lp, i + 3).eq([(j + 2, 1.), (j + 3, -1.)]),
                )?;
            }
        }
        let lines = heights
            .chunks(width)
            .map(|h| Line::new(h.to_vec()))
            .collect();
        Some(Self {
            lines,
            width,
            w,
            total,
            scale: scale as usize,
        })
    }

    fn plan(
        &self,
        beam: usize,
        stock: Counts,
        parts: &[Vec<Counts>],
        order: &[usize],
        lp: &LinearProgram,
        end: Instant,
    ) -> Option<Vec<f64>> {
        let mut x = vec![0.; lp.num_vars];
        let w = self.w;
        for j in 0..w {
            x[j] = stock[j] as f64
        }
        x[self.total] = beam as f64;
        x[self.total + 1] = size(&stock) as f64;
        x[self.total + 2] = (self.scale * beam + size(&stock)) as f64;
        for &l in order {
            let path = self.lines[l].fit(parts, stock, beam, end)?;
            for (t, c) in path.iter().enumerate() {
                for j in 0..w {
                    x[(1 + l * self.width + t) * w + j] = c[j] as f64;
                    if t == 0 {
                        continue;
                    }
                    let d = c[j] as f64 - path[t - 1][j] as f64;
                    let y = d.max(0.);
                    let pos = f64::from(d > 0.);
                    let neg = 1. - pos;
                    let z = self.total + 3 + 10 * ((l * w + j) * (self.width - 1) + t - 1);
                    x[z..z + 10].copy_from_slice(&[d, y, d, y, pos, neg, neg, neg, pos, pos]);
                }
            }
        }
        Some(x)
    }
}

pub(in crate::search::mip) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
) -> Option<super::super::MipResult> {
    let layout = Layout::read(lp)?;
    let now = Instant::now();
    let end = now
        + deadline.map_or(std::time::Duration::from_secs(2), |d| {
            d.saturating_duration_since(now) / 2
        });
    let mut order: Vec<_> = (0..layout.lines.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(layout.lines[i].remaining[0]));
    let beam = layout.lines[order[0]].remaining[0];
    if beam > 60 || beam >= layout.scale {
        return None;
    }
    let parts: Vec<_> = (0..=MAX)
        .map(|v| {
            let mut options = vec![];
            partitions(v, layout.w, &mut [0; MAX], &mut options);
            options.sort_by_key(size);
            options
        })
        .collect();
    let mut stocks = vec![];
    partitions(beam, layout.w, &mut [0; MAX], &mut stocks);
    stocks.sort_by_key(size);
    for stock in stocks {
        if Instant::now() >= end {
            return None;
        }
        if let Some(x) = layout.plan(beam, stock, &parts, &order, lp, end) {
            let cost = (layout.scale * beam + size(&stock)) as f64;
            return super::super::checked_optimum(lp, x, cost);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interval_dp_matches_explicit_single_segment_schedules() {
        let mut options = vec![];
        for value in 0..=6 {
            let mut p = vec![];
            partitions(value, 3, &mut [0; MAX], &mut p);
            options.push(p)
        }
        let mut stock = [0; MAX];
        stock[..3].fill(1);
        let mut possible = HashSet::from([[0usize; 4]]);
        for w in 1..=3 {
            for base in possible.clone() {
                for a in 0..4 {
                    for b in a..4 {
                        let mut h = base;
                        for v in &mut h[a..=b] {
                            *v += w
                        }
                        possible.insert(h);
                    }
                }
            }
        }
        let end = Instant::now() + std::time::Duration::from_secs(5);
        for mask in 0usize..7usize.pow(4) {
            let h = std::array::from_fn(|i| mask / 7usize.pow(i as u32) % 7);
            assert_eq!(
                Line::new(Vec::from(h))
                    .fit(&options, stock, 6, end)
                    .is_some(),
                possible.contains(&h),
                "{h:?}"
            )
        }
    }
}
