//! Fuse rectangular input permutations and constraints only after proving
//! their shape. Mismatches return to the scalar interpreter before any write.
use super::*;

pub(super) fn cell<'a>(e: &'a Expr, i: &str, j: &str) -> Option<&'a str> {
    let Kind::Name(ix) = &e.1 else { return None };
    indices(ix, i, j).then_some(&e.0.s)
}
fn indices(ix: &[Expr], i: &str, j: &str) -> bool {
    matches!(ix,[a,b] if variable(a)==Some(i) && variable(b)==Some(j))
}
fn binary<'a>(e: &'a Expr, op: &str) -> Option<(&'a Expr, &'a Expr)> {
    if let Kind::Call(f, args) = &e.1
        && f == op
        && let [x, y] = args.as_slice()
    {
        Some((x, y))
    } else {
        None
    }
}

impl Compiler<'_> {
    pub(super) fn invariant_integer(&self, e: &Expr, b: &[Bind]) -> Option<i64> {
        match e.1 {
            Kind::Number(n) => Val::Num(n).int().ok(),
            _ => {
                let k = variable(e)?;
                if b.iter().any(|v| v.0 == k) {
                    return None;
                }
                self.get(k)?.int().ok()
            }
        }
    }

    pub(super) fn fresh_matrix(&self, key: &str, b: &[Bind]) -> bool {
        !b.iter().any(|v| v.0 == key)
            && !self.dims.contains_key(key)
            && !self.dense.contains_key(key)
            && !self
                .env
                .keys()
                .chain(self.locals.iter().flat_map(|s| s.keys()))
                .any(|s| {
                    s == key
                        || s.strip_prefix(key)
                            .is_some_and(|suffix| suffix.starts_with('['))
                })
    }

    pub(super) fn rectangle(&self, b: &[Bind]) -> Option<(usize, usize)> {
        let [i, j] = b else { return None };
        if i.0 == j.0 {
            return None;
        }
        Some((self.extent(i, None)?, self.extent(j, Some(&i.0))?))
    }

    pub(super) fn numeric_matrix(&self, key: &str, n: usize, w: usize) -> Option<Arc<Vec<f64>>> {
        if let Some(Dense::Numbers {
            width: Some(width),
            cells,
            ..
        }) = self.dense.get(key)
            && *width == w
            && cells.len() / w == n
            && self.get(key).is_none()
        {
            Some(cells.clone())
        } else {
            None
        }
    }

    pub(super) fn charge_matrix(&mut self, n: usize, w: usize) -> Result<()> {
        let count = n.saturating_mul(w).saturating_add(n);
        if count > self.expansion_limit - self.expanded {
            return Err("expansion limit exceeded".into());
        }
        self.expanded += count;
        Ok(())
    }

    // local k = stream.readInt()-1; route[i][j]=k; dst[i][k]=src[i][j]
    fn scatter(&mut self, b: &[Bind], body: &[Stmt]) -> Result<bool> {
        let [
            Stmt(k, Action::Assign(empty, eq, read, true)),
            Stmt(route, Action::Assign(ij, set, key, false)),
            Stmt(dst, Action::Assign(ik, put, from, false)),
        ] = body
        else {
            return Ok(false);
        };
        let [i, j] = b else { return Ok(false) };
        let Some((n, w)) = self.rectangle(b) else {
            return Ok(false);
        };
        let Some((reader, one)) = binary(read, "-") else {
            return Ok(false);
        };
        let Kind::Member(base, method, Some(args)) = &reader.1 else {
            return Ok(false);
        };
        let Some(stream) = variable(base) else {
            return Ok(false);
        };
        let Some(src) = cell(from, &i.0, &j.0) else {
            return Ok(false);
        };
        let names = [&i.0, &j.0, &k.s, &route.s, &dst.s, &from.0.s, &base.0.s];
        if names
            .iter()
            .enumerate()
            .any(|(p, s)| names[..p].contains(s))
            || !empty.is_empty()
            || eq != "="
            || set != "="
            || put != "="
            || !matches!(one.1, Kind::Number(1.))
            || method != "readInt"
            || !args.is_empty()
            || self.get(stream) != Some(Val::Reader)
            || variable(key) != Some(&k.s)
            || !indices(ij, &i.0, &j.0)
            || !indices(ik, &i.0, &k.s)
            || !self.fresh_matrix(&route.s, b)
            || !self.fresh_matrix(&dst.s, b)
        {
            return Ok(false);
        }
        let Some(source) = self.numeric_matrix(src, n, w) else {
            return Ok(false);
        };
        self.charge_matrix(n, w)?;
        let cursor = self.data;
        let mut order = self.read_numbers(n * w, true)?;
        let mut values = vec![f64::NAN; n * w];
        for (index, slot) in order.iter_mut().enumerate() {
            *slot -= 1.;
            let col = *slot as usize;
            if *slot < 0. || col >= w || !values[index / w * w + col].is_nan() {
                // Sparse / repeated keys have scalar last-write semantics.
                self.data = cursor;
                self.expanded -= n * w + n;
                return Ok(false);
            }
            values[index / w * w + col] = source[index];
        }
        for (name, v) in [(&route.s, order), (&dst.s, values)] {
            self.dense.insert(
                name.clone(),
                Dense::Numbers {
                    cells: Arc::new(v),
                    width: Some(w),
                    table: None,
                    rows: HashMap::new(),
                },
            );
        }
        Ok(true)
    }

    pub(in crate::hxm) fn matrix_loop(&mut self, b: &[Bind], body: &[Stmt]) -> Result<bool> {
        if b.len() != 2 {
            return Ok(false);
        }
        if self.phase == "input" {
            return self.scatter(b, body);
        }
        let [Stmt(label, Action::Root(expr))] = body else {
            return Ok(false);
        };
        if self.phase != "model" || label.s != "constraint" || b[0].0 == b[1].0 {
            return Ok(false);
        }
        let i = &b[0].0;
        let j = &b[1].0;
        let intervals = |key: &str| {
            if key == i || key == j || self.get(key).is_some() {
                return None;
            }
            let &Dense::Intervals {
                first,
                height,
                width,
            } = self.dense.get(key)?
            else {
                return None;
            };
            Some((first, height, width))
        };
        if let Some((lhs, rhs)) = binary(expr, "==")
            && let Kind::Call(f, a) = &lhs.1
            && f == "length"
            && !self.program.contains_key(f)
            && let [v] = a.as_slice()
            && let Some(key) = cell(v, i, j)
            && let Some((first, n, w)) = intervals(key)
            && self.rectangle(b) == Some((n, w))
            && let Some(name) = cell(rhs, i, j)
            && name != i
            && name != j
            && name != "nil"
            && let Some(values) = self.numeric_matrix(name, n, w)
        {
            self.charge_matrix(n, w)?;
            self.m.nodes.reserve(values.len() * 3);
            self.m.constraints.reserve(values.len());
            for (offset, &d) in values.iter().enumerate() {
                let (a, z) = self.m.intervals[first + offset];
                let diff = self.m.push(Op::Call(OpCode::Sub), vec![z, a]);
                let rhs = self.m.push(Op::Constant(d), vec![]);
                let c = self.m.push(Op::Call(OpCode::Eq), vec![diff, rhs]);
                self.m.constraints.push(c);
            }
            return Ok(true);
        }
        // A route can contain repetitions. Validate both sides of every
        // lookup, then emit exactly the scalar chain, in row order.
        let Some((x, y)) = binary(expr, "<") else {
            return Ok(false);
        };
        let Some((first, n, w)) = intervals(&x.0.s) else {
            return Ok(false);
        };
        let Bind(_, lo, inclusive, Some(hi), None) = &b[1] else {
            return Ok(false);
        };
        let Some((width, one)) = binary(hi, "-") else {
            return Ok(false);
        };
        if x.0.s != y.0.s
            || w < 2
            || self.extent(&b[0], None) != Some(n)
            || !matches!(lo.1, Kind::Number(0.))
            || *inclusive
            || !matches!(one.1, Kind::Number(1.))
            || self.invariant_integer(width, b) != Some(w as i64)
        {
            return Ok(false);
        }
        let (Kind::Name(left), Kind::Name(right)) = (&x.1, &y.1) else {
            return Ok(false);
        };
        let ([u, a], [v, z]) = (left.as_slice(), right.as_slice()) else {
            return Ok(false);
        };
        let Some(name) = cell(a, i, j) else {
            return Ok(false);
        };
        let Kind::Name(ix) = &z.1 else {
            return Ok(false);
        };
        let [r, inc] = ix.as_slice() else {
            return Ok(false);
        };
        let Some((k, one)) = binary(inc, "+") else {
            return Ok(false);
        };
        if name == i
            || name == j
            || name != z.0.s
            || !matches!(one.1, Kind::Number(1.))
            || variable(k) != Some(j)
            || [u, v, r].iter().any(|e| variable(e) != Some(i))
        {
            return Ok(false);
        }
        let Some(route) = self.numeric_matrix(name, n, w) else {
            return Ok(false);
        };
        if !route
            .iter()
            .all(|x| x.fract() == 0. && *x >= 0. && *x < w as f64)
        {
            return Ok(false);
        }
        self.charge_matrix(n, w - 1)?;
        self.m.nodes.reserve(n * (w - 1));
        self.m.constraints.reserve(n * (w - 1));
        for (row, keys) in route.chunks_exact(w).enumerate() {
            let start = first + row * w;
            for pair in keys.windows(2) {
                let z = self.m.intervals[start + pair[0] as usize].1;
                let a = self.m.intervals[start + pair[1] as usize].0;
                let id = self.m.push(Op::Call(OpCode::Le), vec![z, a]);
                self.m.constraints.push(id);
            }
        }
        Ok(true)
    }
}
