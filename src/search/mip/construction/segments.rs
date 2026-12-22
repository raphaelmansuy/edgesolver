//! Weighted interval decomposition. For each layer w the required number
//! of intervals on a line is its initial height plus every positive jump.
//! Different lines share the same stock of intervals (take a maximum).
use super::{Instant, LinearProgram, incident, matches_row, positive, row, valid};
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

// Identify a copy or binary complement from its exact two-term equation.
fn partner(lp: &LinearProgram, j: usize, complement: bool) -> Option<usize> {
    let b = if complement { -1. } else { 0. };
    incident(lp, j).find_map(|i| {
        if lp.lc[i] != b || lp.uc[i] != b || lp.row_ptr[i + 1] - lp.row_ptr[i] != 2 {
            return None;
        }
        let (k, a) = row(lp, i).find(|&(k, _)| k != j)?;
        let v = if complement { -1. } else { -a };
        (a.abs() == 1. && (!complement || a == -1.) && row(lp, i).any(|t| t == (j, v))).then_some(k)
    })
}

struct Jump {
    delta: [usize; 2],
    rise: [usize; 2],
    positive: [usize; 3],
    nonpositive: [usize; 3],
}
impl Jump {
    fn read(lp: &LinearProgram, d: usize) -> Option<Self> {
        let a = partner(lp, d, false)?;
        // delta = next - previous, rise >= delta, rise >= 0.
        let b = incident(lp, a).find_map(|i| {
            let (k, _) = row(lp, i).find(|&(k, _)| k != a)?;
            (lp.uc[i] == 0. && matches_row(lp, i, &[(a, 1.), (k, -1.)])).then_some(k)
        })?;
        let y = partner(lp, b, false)?;
        valid(lp.lx[y] >= 0.)?;
        // Big-M indicators are needed only to lift a witness. They never
        // enter the lower bound. Check the entire lifted point at exit.
        let indicator = |len| {
            incident(lp, b).find_map(|i| {
                if lp.uc[i] != 0.
                    || lp.row_ptr[i + 1] - lp.row_ptr[i] != len
                    || !row(lp, i).any(|t| t == (b, 1.))
                {
                    return None;
                }
                row(lp, i).find(|&(j, v)| j != a && v < 0.).map(|t| t.0)
            })
        };
        let p = indicator(2)?;
        let n = indicator(3)?;
        let pair = |j| {
            let k = partner(lp, j, false)?;
            Some((k, partner(lp, k, true)?))
        };
        let (pc, neg) = pair(p)?;
        let (nc, pos) = pair(n)?;
        valid(incident(lp, pos).any(|i| {
            lp.lc[i] == -1. && lp.uc[i] == -1. && matches_row(lp, i, &[(pos, -1.), (neg, -1.)])
        }))?;
        Some(Self {
            delta: [d, a],
            rise: [y, b],
            positive: [p, pc, pos],
            nonpositive: [n, nc, neg],
        })
    }
    fn write(&self, x: &mut [f64], d: f64) {
        for j in self.delta {
            x[j] = d
        }
        for j in self.rise {
            x[j] = d.max(0.)
        }
        for j in self.positive {
            x[j] = f64::from(d > 0.)
        }
        for j in self.nonpositive {
            x[j] = f64::from(d <= 0.)
        }
    }
}

struct Layout {
    w: usize,
    lines: Vec<Line>,
    stock: Vec<usize>,
    totals: [usize; 3],
    scale: usize,
    cells: Vec<Vec<usize>>,
    paths: Vec<Vec<usize>>,
    jumps: Vec<Option<Jump>>,
}

// A height is a weighted sum of distinct nonnegative integer columns.
// The coefficient determines the layer, regardless of the column index.
fn layers(lp: &LinearProgram, i: usize, total: Option<usize>) -> Option<Vec<usize>> {
    let w = (lp.row_ptr[i + 1] - lp.row_ptr[i]).checked_sub(usize::from(total.is_some()))?;
    valid((2..=MAX).contains(&w))?;
    let mut cols = vec![usize::MAX; w];
    for (j, v) in row(lp, i) {
        if Some(j) == total {
            valid(v == 1.)?;
            continue;
        }
        let layer = positive(-v)? as usize - 1;
        valid(layer < w && cols[layer] == usize::MAX && lp.is_int[j] && lp.lx[j] == 0.)?;
        cols[layer] = j;
    }
    valid(!cols.contains(&usize::MAX))?;
    Some(cols)
}

impl Layout {
    fn read(lp: &LinearProgram) -> Option<Self> {
        if lp.num_cons < 8 || lp.c0 != 0. || lp.c.iter().filter(|&&v| v != 0.).count() != 1 {
            return None;
        }
        let obj = lp.c.iter().position(|&v| v == 1.)?;
        let eq = |i: usize| lp.lc[i] == 0. && lp.uc[i] == 0.;
        let cost = incident(lp, obj).find(|&i| eq(i) && lp.row_ptr[i + 1] - lp.row_ptr[i] == 3)?;
        let (beam, scale) = row(lp, cost).find(|&(_, v)| v > 1.)?;
        let (size, _) = row(lp, cost).find(|&(_, v)| v == 1.)?;
        valid(
            scale.fract() == 0.
                && scale <= 100000.
                && matches_row(lp, cost, &[(beam, scale), (size, 1.), (obj, -1.)])
                && super::unique_columns(lp),
        )?;
        let stock = incident(lp, beam)
            .filter(|&i| i != cost && eq(i))
            .find_map(|i| layers(lp, i, Some(beam)))?;
        let w = stock.len();
        let mut terms: Vec<_> = stock.iter().map(|&j| (j, -1.)).collect();
        terms.push((size, 1.));
        valid(incident(lp, size).any(|i| eq(i) && matches_row(lp, i, &terms)))?;
        let mut cells = vec![];
        let mut heights = vec![];
        let mut role = vec![None; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i]
                || lp.row_ptr[i + 1] - lp.row_ptr[i] != w
                || !row(lp, i).any(|(_, v)| v == -(w as f64))
            {
                continue;
            }
            let b = -lp.lc[i];
            valid(b.fract() == 0. && (0.0..=MAX as f64).contains(&b) && cells.len() < 4096)?;
            let cols = layers(lp, i, None)?;
            for (k, &j) in cols.iter().enumerate() {
                valid(role[j].replace((cells.len(), k)).is_none())?;
            }
            cells.push(cols);
            heights.push(b as usize);
        }
        valid(!cells.is_empty())?;
        // Each directed link must occur in every layer. Keep the original
        // coordinates for lifting instead of sorting the entire matrix.
        let mut next = vec![None; cells.len()];
        let mut prev = vec![None; cells.len()];
        let mut jumps: Vec<Option<Jump>> = (0..cells.len() * w).map(|_| None).collect();
        for i in (0..lp.num_cons).filter(|&i| eq(i) && lp.row_ptr[i + 1] - lp.row_ptr[i] == 3) {
            let Some((j, _)) = row(lp, i).find(|&(j, v)| role[j].is_some() && v == 1.) else {
                continue;
            };
            let (to, k) = role[j]?;
            let (u, _) = row(lp, i).find(|&(u, v)| role[u].is_some() && v == -1.)?;
            let (from, layer) = role[u]?;
            let (d, _) = row(lp, i).find(|&(d, v)| role[d].is_none() && v == -1.)?;
            valid(
                layer == k
                    && next[from].replace(to).is_none_or(|c| c == to)
                    && prev[to].replace(from).is_none_or(|c| c == from),
            )?;
            valid(jumps[to * w + k].replace(Jump::read(lp, d)?).is_none())?;
        }
        let mut paths = vec![];
        let mut lines = vec![];
        let mut seen = vec![false; cells.len()];
        for start in (0..cells.len()).filter(|&i| prev[i].is_none()) {
            let mut path = vec![];
            let mut cursor = Some(start);
            while let Some(c) = cursor {
                valid(path.len() < 64 && !std::mem::replace(&mut seen[c], true))?;
                path.push(c);
                cursor = next[c];
            }
            for k in 0..w {
                let mut terms = vec![(stock[k], -1.), (cells[start][k], 1.)];
                for &to in &path[1..] {
                    terms.push((jumps[to * w + k].as_ref()?.rise[0], 1.));
                }
                valid(
                    incident(lp, cells[start][k])
                        .any(|i| lp.uc[i] == 0. && matches_row(lp, i, &terms)),
                )?;
            }
            lines.push(Line::new(path.iter().map(|&i| heights[i]).collect()));
            paths.push(path);
        }
        valid(seen.iter().all(|&b| b))?;
        Some(Self {
            w,
            lines,
            stock,
            totals: [beam, size, obj],
            scale: scale as usize,
            cells,
            paths,
            jumps,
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
        for (&j, v) in self.stock.iter().zip(stock) {
            x[j] = v as f64
        }
        let [weight, count, obj] = self.totals;
        x[weight] = beam as f64;
        x[count] = size(&stock) as f64;
        x[obj] = (self.scale * beam + size(&stock)) as f64;
        for &l in order {
            let path = self.lines[l].fit(parts, stock, beam, end)?;
            for (t, &i) in self.paths[l].iter().enumerate() {
                for (k, &j) in self.cells[i].iter().enumerate() {
                    x[j] = path[t][k] as f64;
                    if t > 0 {
                        self.jumps[i * self.w + k]
                            .as_ref()?
                            .write(&mut x, path[t][k] as f64 - path[t - 1][k] as f64)
                    }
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

#[test]
fn shuffled_interval_layers_require_all_links() {
    // Heights 1 then 3. One weight-1 and one weight-2 segment attain
    // the minimum beam of three, using two segments.
    let mut text = String::from(
        "Min z\nSubject To\n -a -2 b = -1\n t - z + 10 w = 0\n -s - u + t = 0\n -u -2 s + w = 0\n -2 e - c = -3\n",
    );
    for (i, from, to, stock) in [(1, "b", "e", "s"), (2, "a", "c", "u")] {
        text += &format!(
            " {to} - d{i} - {from} = 0\n y{i} + {from} - {stock} <= 0\n d{i} - f{i} = 0\n y{i} - g{i} = 0\n f{i} - g{i} <= 0\n g{i} - 5 p{i} <= 0\n g{i} - f{i} - 5 n{i} <= 0\n pc{i} - p{i} = 0\n nc{i} - n{i} = 0\n -pc{i} - m{i} = -1\n -nc{i} - l{i} = -1\n -m{i} - l{i} = -1\n"
        );
    }
    text += "General a b c e s u\nEnd";
    let parse = |s: &str| crate::lp_fmt::parse(s).unwrap().lp;
    let lp = parse(&text);
    assert_eq!(solve(&lp, None).unwrap().primal_obj, 32.);
    for bad in [
        text.replace("f1 - g1 <= 0", "f1 - g1 <= 1"),
        text.replace("e - d1 - b", "e - d1 - a"),
        text.replace("y2 + a", "2 y2 + a"),
    ] {
        assert!(Layout::read(&parse(&bad)).is_none());
    }
}
