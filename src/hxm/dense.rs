//! Specialize rectangular declarations only when all bounds are invariant,
//! all subscripts are the induction variables, and the RHS has known effects.
//! Any later write can deoptimize to the normal indexed environment.
use super::*;
use std::sync::Arc;
mod matrix;

pub(super) enum Dense {
    Intervals {
        first: usize,
        height: usize,
        width: usize,
    },
    Numbers {
        cells: Arc<Vec<f64>>,
        width: Option<usize>,
        table: Option<usize>,
        rows: HashMap<usize, usize>,
    },
    Bits {
        first: Id,
        len: usize,
    },
}

fn variable(e: &Expr) -> Option<&str> {
    match &e.1 {
        Kind::Name(ix)
            if ix.is_empty()
                && !matches!(e.0.s.as_str(), "true" | "false" | "inf" | "io" | "nil") =>
        {
            Some(&e.0.s)
        }
        _ => None,
    }
}

fn indexed<'a>(expr: &'a Expr, index: &str) -> Option<&'a str> {
    if let Kind::Name(ix) = &expr.1
        && let [i] = ix.as_slice()
        && variable(i) == Some(index)
        && expr.0.s != index
    {
        Some(&expr.0.s)
    } else {
        None
    }
}

impl Compiler<'_> {
    fn extent(&self, b: &Bind, outer: Option<&str>) -> Option<usize> {
        let Bind(_, lo, inclusive, Some(hi), None) = b else {
            return None;
        };
        if !matches!(lo.1, Kind::Number(0.)) {
            return None;
        }
        self.positive_end(hi, *inclusive, outer)
    }

    fn positive_end(&self, hi: &Expr, inclusive: bool, outer: Option<&str>) -> Option<usize> {
        let value = match hi.1 {
            Kind::Number(n) => Val::Num(n),
            _ => {
                let name = variable(hi)?;
                if Some(name) == outer {
                    return None;
                }
                self.get(name)?
            }
        };
        usize::try_from(value.int().ok()? + i64::from(inclusive))
            .ok()
            .filter(|&n| n > 0)
    }

    pub(super) fn bulk(&mut self, b: &[Bind], body: &[Stmt]) -> Result<bool> {
        if b.len() == 1
            && let [Stmt(_, Action::For(inner_b, inner_body))] = body
            && inner_b.len() == 1
        {
            return self.bulk_pair(&b[0], Some(&inner_b[0]), inner_body);
        }
        match b {
            [b0] => self.bulk_pair(b0, None, body),
            [b0, b1] => self.bulk_pair(b0, Some(b1), body),
            _ => Ok(false),
        }
    }

    fn bulk_pair(&mut self, b0: &Bind, b1: Option<&Bind>, body: &[Stmt]) -> Result<bool> {
        let [Stmt(t, Action::Assign(ix, op, rhs, false))] = body else {
            return Ok(false);
        };
        let arity = 1 + usize::from(b1.is_some());
        if ix.len() != arity
            || variable(&ix[0]) != Some(b0.0.as_str())
            || b1.is_some_and(|second| {
                variable(&ix[1]) != Some(second.0.as_str()) || b0.0 == second.0
            })
        {
            return Ok(false);
        }
        let key = &t.s;
        if self.dims.contains_key(key) || self.dense.contains_key(key) || self.get(key).is_some() {
            return Ok(false);
        }
        let Some(n) = self.extent(b0, None) else {
            return Ok(false);
        };
        let width = if let Some(second) = b1 {
            let Some(w) = self.extent(second, Some(&b0.0)) else {
                return Ok(false);
            };
            Some(w)
        } else {
            None
        };
        let size = n.saturating_mul(width.unwrap_or(1));
        let ticks = if width.is_some() {
            size.saturating_add(n)
        } else {
            n
        };
        let is_bool = matches!(&rhs.1,Kind::Call(f,a) if f=="bool" && a.is_empty())
            && self.phase == "model"
            && op == "<-"
            && width.is_none();
        if let (Some(second), Some(w)) = (b1, width)
            && self.phase == "input"
            && op == "="
            && !self
                .env
                .keys()
                .any(|s| s.strip_prefix(key).is_some_and(|v| v.starts_with('[')))
            && let Some(cells) = self.try_euclidean_2d(&b0.0, n, &second.0, w, rhs)?
        {
            if ticks > self.expansion_limit - self.expanded {
                return Err("expansion limit exceeded".into());
            }
            self.expanded += ticks;
            self.dense.insert(
                key.clone(),
                Dense::Numbers {
                    cells: Arc::new(cells),
                    width: Some(w),
                    table: None,
                    rows: HashMap::new(),
                },
            );
            return Ok(true);
        }
        let b_slice: Vec<&str> = std::iter::once(b0.0.as_str())
            .chain(b1.map(|s| s.0.as_str()))
            .collect();
        if let Some(w) = width
            && op == "<-"
            && self.phase == "model"
            && let Kind::Call(f, args) = &rhs.1
            && f == "interval"
            && let [lo, hi] = args.as_slice()
            && !b_slice.contains(&key.as_str())
            && !self
                .env
                .keys()
                .chain(self.locals.iter().flat_map(|s| s.keys()))
                .any(|s| {
                    s == key
                        || s.strip_prefix(key)
                            .is_some_and(|suffix| suffix.starts_with('['))
                })
            && let Some(lo) = self.invariant_int_names(lo, &b_slice)
            && let Some(hi) = self.invariant_int_names(hi, &b_slice)
            && lo <= hi
        {
            self.charge_matrix(n, w)?;
            let first = self.m.intervals.len();
            self.m.intervals.reserve(size);
            self.m.constraints.reserve(size);
            self.m.vars.reserve(2 * size);
            self.m.nodes.reserve(3 * size);
            for i in 0..n {
                for j in 0..w {
                    let a = self.m.named_decision(
                        format_args!("start({key}[{i}][{j}])"),
                        lo as f64,
                        hi as f64,
                        false,
                    );
                    let z = self.m.named_decision(
                        format_args!("end({key}[{i}][{j}])"),
                        lo as f64,
                        hi as f64,
                        false,
                    );
                    let order = self.m.push(Op::Call(OpCode::Le), vec![a, z]);
                    self.m.constraints.push(order);
                    self.m.intervals.push((a, z));
                }
            }
            self.dense.insert(
                key.clone(),
                Dense::Intervals {
                    first,
                    height: n,
                    width: w,
                },
            );
            return Ok(true);
        }
        let reader = match &rhs.1 {
            Kind::Member(base, method, Some(a))
                if self.phase == "input"
                    && op == "="
                    && a.is_empty()
                    && matches!(method.as_str(), "readInt" | "readDouble")
                    && let Some(stream) = variable(base)
                    && !b_slice.contains(&stream)
                    && self.get(stream) == Some(Val::Reader) =>
            {
                Some(method.as_str())
            }
            _ => None,
        };
        if !is_bool && reader.is_none() {
            return Ok(false);
        }
        // CLI globals may define individual elements, even without dims.
        if self
            .env
            .keys()
            .any(|s| s.strip_prefix(key).is_some_and(|v| v.starts_with('[')))
        {
            return Ok(false);
        }
        if ticks > self.expansion_limit - self.expanded {
            return Err("expansion limit exceeded".into());
        }
        self.expanded += ticks;
        let array = if let Some(method) = reader {
            let cells = self.read_numbers(size, method == "readInt")?;
            Dense::Numbers {
                cells: Arc::new(cells),
                width,
                table: None,
                rows: HashMap::new(),
            }
        } else {
            let first = self.m.nodes.len();
            self.m.vars.reserve(n);
            self.m.nodes.reserve(n + 8);
            self.m
                .names
                .try_reserve(n.saturating_mul(key.len() + 8))
                .map_err(|_| "decision labels too large")?;
            for i in 0..n {
                self.m
                    .named_decision(format_args!("{key}[{i}]"), 0., 1., false);
            }
            Dense::Bits { first, len: n }
        };
        self.dense.insert(key.clone(), array);
        Ok(true)
    }

    fn invariant_int_names(&self, e: &Expr, names: &[&str]) -> Option<i64> {
        match e.1 {
            Kind::Number(n) => Val::Num(n).int().ok(),
            _ => {
                let k = variable(e)?;
                if names.contains(&k) {
                    return None;
                }
                self.get(k)?.int().ok()
            }
        }
    }

    fn read_1d_vec(&self, name: &str, len: usize) -> Option<Vec<f64>> {
        if let Some(Dense::Numbers {
            cells, width: None, ..
        }) = self.dense.get(name)
            && cells.len() == len
        {
            return Some((**cells).clone());
        }
        let mut out = Vec::with_capacity(len);
        for k in 0..len {
            let Some(Val::Num(v)) = self.env.get(&format!("{name}[{k}]")) else {
                return None;
            };
            out.push(*v);
        }
        Some(out)
    }

    /// Fast-path pure Euclidean 2D distance matrices `sqrt((a[i]-b[j])^2 + (c[i]-d[j])^2)` (with optional `round`)
    /// directly into flat `Dense::Numbers` (~2ms & 8MB for 1,000x1,000 instead of 1M BTreeMap String keys!).
    fn try_euclidean_2d(
        &self,
        i_var: &str,
        n: usize,
        j_var: &str,
        w: usize,
        rhs: &Expr,
    ) -> Result<Option<Vec<f64>>> {
        let (round_out, inner) = match &rhs.1 {
            Kind::Call(f, args) if f == "round" && args.len() == 1 => (true, &args[0]),
            _ => (false, rhs),
        };
        let Kind::Call(f_sq, sq_args) = &inner.1 else {
            return Ok(None);
        };
        if f_sq != "sqrt" || sq_args.len() != 1 {
            return Ok(None);
        }
        let Kind::Call(f_add, add_args) = &sq_args[0].1 else {
            return Ok(None);
        };
        if f_add != "+" || add_args.len() != 2 {
            return Ok(None);
        }
        fn parse_diff<'a>(e: &'a Expr, i_var: &str, j_var: &str) -> Option<(&'a str, &'a str)> {
            let Kind::Call(op, args) = &e.1 else {
                return None;
            };
            if op != "-" || args.len() != 2 {
                return None;
            }
            if let (Some(a), Some(b)) = (indexed(&args[0], i_var), indexed(&args[1], j_var)) {
                Some((a, b))
            } else if let (Some(b), Some(a)) = (indexed(&args[0], j_var), indexed(&args[1], i_var))
            {
                Some((a, b))
            } else {
                None
            }
        }
        fn parse_sq_diff<'a>(e: &'a Expr, i_var: &str, j_var: &str) -> Option<(&'a str, &'a str)> {
            match &e.1 {
                Kind::Call(op, args) if op == "*" && args.len() == 2 => {
                    let d0 = parse_diff(&args[0], i_var, j_var)?;
                    let d1 = parse_diff(&args[1], i_var, j_var)?;
                    (d0 == d1).then_some(d0)
                }
                Kind::Call(op, args)
                    if (op == "^" || op == "pow")
                        && args.len() == 2
                        && matches!(args[1].1, Kind::Number(2.0)) =>
                {
                    parse_diff(&args[0], i_var, j_var)
                }
                _ => None,
            }
        }
        let Some((x_i, x_j)) = parse_sq_diff(&add_args[0], i_var, j_var) else {
            return Ok(None);
        };
        let Some((y_i, y_j)) = parse_sq_diff(&add_args[1], i_var, j_var) else {
            return Ok(None);
        };
        let (Some(xi), Some(xj), Some(yi), Some(yj)) = (
            self.read_1d_vec(x_i, n),
            self.read_1d_vec(x_j, w),
            self.read_1d_vec(y_i, n),
            self.read_1d_vec(y_j, w),
        ) else {
            return Ok(None);
        };
        let mut cells = Vec::with_capacity(n.saturating_mul(w));
        for a in 0..n {
            let (xa, ya) = (xi[a], yi[a]);
            for b in 0..w {
                let dx = xa - xj[b];
                let dy = ya - yj[b];
                let d = (dx * dx + dy * dy).sqrt();
                let v = if round_out { d.round() } else { d };
                if !v.is_finite() {
                    return Err("invalid distance entry".into());
                }
                cells.push(v);
            }
        }
        Ok(Some(cells))
    }

    pub(super) fn spill(&mut self, key: &str) {
        let Some(array) = self.dense.remove(key) else {
            return;
        };
        match array {
            Dense::Intervals {
                first,
                height,
                width,
            } => {
                self.dims.insert(key.into(), height);
                for i in 0..height {
                    self.dims.insert(format!("{key}[{i}]"), width);
                    for j in 0..width {
                        let (a, z) = self.m.intervals[first + i * width + j];
                        self.env
                            .insert(format!("{key}[{i}][{j}]"), Val::Interval(a, z));
                    }
                }
            }
            Dense::Bits { first, len } => {
                self.dims.insert(key.into(), len);
                for i in 0..len {
                    self.env.insert(format!("{key}[{i}]"), Val::Ref(first + i));
                }
            }
            Dense::Numbers { cells, width, .. } => {
                self.dims
                    .insert(key.into(), cells.len() / width.unwrap_or(1));
                for (i, &v) in cells.iter().enumerate() {
                    let label = if let Some(w) = width {
                        if i % w == 0 {
                            self.dims.insert(format!("{key}[{}]", i / w), w);
                        }
                        format!("{key}[{}][{}]", i / w, i % w)
                    } else {
                        format!("{key}[{i}]")
                    };
                    self.env.insert(label, Val::Num(v));
                }
            }
        }
    }

    pub(super) fn dense_lookup(&mut self, key: &str, ix: &[Val]) -> Result<Val> {
        let array = self.dense.get_mut(key).unwrap();
        let offset = |i: Val, n: usize| -> Result<usize> {
            let j = i.int()? as usize;
            if j >= n {
                return Err(format!("undefined name or index {key}[{j}]"));
            }
            Ok(j)
        };
        match (array, ix) {
            (
                Dense::Intervals {
                    first,
                    height,
                    width,
                },
                [i @ Val::Num(_), j @ Val::Num(_)],
            ) => {
                let (a, z) =
                    self.m.intervals[*first + offset(*i, *height)? * *width + offset(*j, *width)?];
                return Ok(Val::Interval(a, z));
            }
            (Dense::Bits { first, len }, [i @ Val::Num(_)]) => {
                return Ok(Val::Ref(*first + offset(*i, *len)?));
            }
            (
                Dense::Numbers {
                    cells, width: None, ..
                },
                [i @ Val::Num(_)],
            ) => return Ok(Val::Num(cells[offset(*i, cells.len())?])),
            (
                Dense::Numbers {
                    cells,
                    width: Some(w),
                    ..
                },
                [i @ Val::Num(_), j @ Val::Num(_)],
            ) => {
                return Ok(Val::Num(
                    cells[offset(*i, cells.len() / *w)? * *w + offset(*j, *w)?],
                ));
            }
            (
                Dense::Numbers {
                    cells,
                    width,
                    table,
                    rows,
                },
                indices,
            ) if self.phase == "model" && indices.len() == 1 + usize::from(width.is_some()) => {
                let w = width.unwrap_or(1);
                let (id, indices) = if let [i @ Val::Num(_), _] = indices {
                    let row = offset(*i, cells.len() / w)?;
                    if w > 100_000 {
                        return Err("invalid array size".into());
                    }
                    let id = *rows.entry(row).or_insert_with(|| {
                        self.m
                            .tables
                            .push((1, cells[row * w..(row + 1) * w].to_vec().into()));
                        self.m.tables.len() - 1
                    });
                    (id, &indices[1..])
                } else {
                    if cells.len() / w > 100_000 {
                        return Err("invalid array size".into());
                    }
                    let id = *table.get_or_insert_with(|| {
                        self.m.tables.push((w, cells.clone()));
                        self.m.tables.len() - 1
                    });
                    (id, indices)
                };
                let args = indices
                    .iter()
                    .map(|v| v.node(&mut self.m))
                    .collect::<Result<_>>()?;
                return Ok(Val::Ref(self.m.push(Op::Table(id), args)));
            }
            _ => (),
        }
        self.spill(key);
        self.lookup(key, ix)
    }

    // Fuse a weighted sum without changing reduction order or hiding its
    // decision dependencies from incremental propagation.
    pub(super) fn dot(&mut self, b: &[Bind], e: &Expr) -> Result<Option<Val>> {
        if let [i, j] = b
            && let Some(name) = matrix::cell(e, &i.0, &j.0)
            && name != i.0
            && name != j.0
            && let Some((n, w)) = self.rectangle(b)
            && let Some(cells) = self.numeric_matrix(name, n, w)
        {
            self.charge_matrix(n, w)?;
            let sum = cells.iter().sum::<f64>();
            if !sum.is_finite() {
                return Err("invalid constant arithmetic sum".into());
            }
            return Ok(Some(Val::Num(sum)));
        }
        let [bind] = b else { return Ok(None) };
        let Kind::Call(op, a) = &e.1 else {
            return Ok(None);
        };
        let [left, right] = a.as_slice() else {
            return Ok(None);
        };
        if op != "*" {
            return Ok(None);
        }
        let Some(n) = self.extent(bind, None) else {
            return Ok(None);
        };
        for (a, b) in [(left, right), (right, left)] {
            if let Some(x) = indexed(a, &bind.0)
                && let Some(y) = indexed(b, &bind.0)
                && self.get(x).is_none()
                && self.get(y).is_none()
                && let Some(Dense::Numbers {
                    cells, width: None, ..
                }) = self.dense.get(x)
                && let Some(&Dense::Bits { first, len }) = self.dense.get(y)
                && len == n
                && cells.len() == n
            {
                if n > self.expansion_limit - self.expanded {
                    return Err("expansion limit exceeded".into());
                }
                self.expanded += n;
                return Ok(Some(Val::Ref(
                    self.m
                        .push(Op::Dot(cells.clone()), (first..first + n).collect()),
                )));
            }
        }
        Ok(None)
    }

    // A frequent result format is a delimited list of the indices of
    // selected items. Prove that neither the filter nor the body can call
    // user code. Then scan the verified bits once and write directly.
    pub(super) fn print_selected(&mut self, binds: &[Bind], body: &[Stmt]) -> Result<bool> {
        use std::fmt::Write;
        if self.phase != "output" || self.writer_closed {
            return Ok(false);
        }
        let [Bind(i, lo, inclusive, Some(hi), Some(test))] = binds else {
            return Ok(false);
        };
        let [Stmt(_, Action::Print(Some(writer), newline, inner, items))] = body else {
            return Ok(false);
        };
        if !inner.is_empty() || writer == i || self.get(writer) != Some(Val::Writer) {
            return Ok(false);
        }
        let Kind::Call(op, operands) = &test.1 else {
            return Ok(false);
        };
        let [
            Expr(_, Kind::Member(base, field, None)),
            Expr(_, Kind::Number(target)),
        ] = operands.as_slice()
        else {
            return Ok(false);
        };
        if op != "==" || field != "value" || !matches!(*target, 0.0 | 1.0) {
            return Ok(false);
        }
        let Some(key) = indexed(base, i) else {
            return Ok(false);
        };
        let Some(&Dense::Bits { first, len }) = self.dense.get(key) else {
            return Ok(false);
        };
        if self.get(key).is_some() || !matches!(lo.1, Kind::Number(0.)) {
            return Ok(false);
        }
        if self.positive_end(hi, *inclusive, None) != Some(len) {
            return Ok(false);
        }
        let parts = match items.as_slice() {
            [Expr(_, Kind::Call(op, parts))] if op == "+" => parts.as_slice(),
            items => items,
        };
        let suffix = match parts {
            [j] if variable(j) == Some(i) => "",
            [j, Expr(_, Kind::Text(s))] if variable(j) == Some(i) => s.as_str(),
            _ => return Ok(false),
        };
        if len > self.expansion_limit - self.expanded {
            return Err("expansion limit exceeded".into());
        }
        self.expanded += len;
        self.m.extend_values(&mut self.values)?;
        let file = self.file.as_mut().ok_or("closed output")?;
        for (j, &bit) in self.values[first..first + len].iter().enumerate() {
            if bit == *target {
                write!(file, "{j}{suffix}").unwrap();
                if *newline {
                    file.push('\n')
                }
            }
        }
        Ok(true)
    }
}
