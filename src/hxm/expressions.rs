//! Dynamic selection, collection reductions and scalar graph construction.
use super::*;

impl Compiler<'_> {
    fn select(&mut self, index: Val, items: Vec<Val>) -> Result<Val> {
        if let Val::Num(_) = index {
            return items
                .get(index.int()? as usize)
                .copied()
                .ok_or("index out of range".into());
        }
        if items.is_empty() {
            return Err("empty selection".into());
        }
        if let Val::Set(first) = items[0] {
            let n = self.sets[first].len();
            let mut bits = vec![];
            for j in 0..n {
                let choices = items
                    .iter()
                    .map(|v| match v {
                        Val::Set(i) if self.sets[*i].len() == n => Ok(self.sets[*i][j]),
                        _ => Err("incompatible set selection".into()),
                    })
                    .collect::<Result<_>>()?;
                bits.push(self.select(index, choices)?)
            }
            self.sets.push(bits);
            return Ok(Val::Set(self.sets.len() - 1));
        }
        if matches!(items[0], Val::Interval(..)) {
            let mut starts = vec![];
            let mut ends = vec![];
            for item in items {
                let Val::Interval(a, b) = item else {
                    return Err("mixed intervals".into());
                };
                starts.push(Val::Ref(a));
                ends.push(Val::Ref(b));
            }
            let a = self.select(index, starts)?.node(&mut self.m)?;
            let z = self.select(index, ends)?.node(&mut self.m)?;
            return Ok(Val::Interval(a, z));
        }
        let n = items.len();
        let mut args = vec![index.node(&mut self.m)?];
        for v in items {
            args.push(v.node(&mut self.m)?)
        }
        Ok(Val::Ref(self.m.push(Op::At(n), args)))
    }
    fn index(items: &[Val], index: Val) -> Result<Val> {
        items
            .get(index.int()? as usize)
            .copied()
            .ok_or_else(|| "index out of range".into())
    }
    fn ensure_const_table(&mut self, key: &str, rank: usize, expect_n: usize) -> Option<usize> {
        if self.phase != "model" || self.get(key).is_some() {
            return None;
        }
        if let Some(dense::Dense::Numbers {
            cells,
            width,
            table,
            ..
        }) = self.dense.get_mut(key)
        {
            let expected_w = if rank == 1 { None } else { Some(expect_n) };
            let w = width.unwrap_or(1);
            if *width != expected_w || cells.len() != expect_n.saturating_mul(w) {
                return None;
            }
            let id = *table.get_or_insert_with(|| {
                self.m.tables.push((w, cells.clone()));
                self.m.tables.len() - 1
            });
            return Some(id);
        }
        if self.dense.contains_key(key) {
            return None;
        }
        let n = *self.dims.get(key)?;
        if n != expect_n {
            return None;
        }
        let cache_key = format!("{key}/{}", rank - 1);
        if let Some(&id) = self.tables.get(&cache_key) {
            return Some(id);
        }
        let width = if rank == 1 {
            1
        } else {
            let w = *self.dims.get(&format!("{key}[0]"))?;
            if w != expect_n {
                return None;
            }
            w
        };
        if n.saturating_mul(width) > 8_000_000 {
            return None;
        }
        let mut cells = Vec::with_capacity(n * width);
        for r in 0..n {
            let row = format!("{key}[{r}]");
            if rank == 2 && self.dims.get(&row) != Some(&width) {
                return None;
            }
            for c in 0..width {
                let v = if rank == 1 {
                    self.get(&row)
                } else {
                    self.get(&format!("{row}[{c}]"))
                };
                if let Some(Val::Num(x)) = v {
                    cells.push(x);
                } else {
                    return None;
                }
            }
        }
        let id = self.m.tables.len();
        self.tables.insert(cache_key, id);
        self.m.tables.push((width, cells.into()));
        Some(id)
    }
    fn list_args(&mut self, list_idx: usize) -> Result<Vec<Id>> {
        let len_val = self.list_length(list_idx);
        let len_id = len_val.node(&mut self.m)?;
        let slots = self.lists[list_idx].clone();
        let mut args = Vec::with_capacity(1 + slots.len());
        args.push(len_id);
        for v in slots {
            args.push(v.node(&mut self.m)?);
        }
        Ok(args)
    }
    /// Check if `e` represents `seq[offset_expr]` where `seq` resolves to `Val::List(list_idx)`.
    fn match_list_index<'a>(&self, e: &'a Expr, list_idx: usize) -> Option<&'a Expr> {
        let Kind::Name(ix) = &e.1 else {
            return None;
        };
        if ix.len() != 1 {
            return None;
        }
        if self.get(&e.0.s) == Some(Val::List(list_idx)) {
            Some(&ix[0])
        } else {
            None
        }
    }
    fn is_ident(e: &Expr, name: &str) -> bool {
        e.0.s == name && matches!(&e.1, Kind::Name(ix) if ix.is_empty())
    }
    fn is_ident_minus_one(e: &Expr, name: &str) -> bool {
        matches!(&e.1, Kind::Call(op, a) if op == "-" && a.len() == 2 && Self::is_ident(&a[0], name) && matches!(a[1].1, Kind::Number(x) if x == 1.0))
    }
    /// Match `table[seq[i]]` returning `table_name`.
    fn match_table_at_list(&self, e: &Expr, list_idx: usize, key: &str) -> Option<String> {
        let Kind::Name(ix) = &e.1 else {
            return None;
        };
        if ix.len() != 1 {
            return None;
        }
        let idx = self.match_list_index(&ix[0], list_idx)?;
        Self::is_ident(idx, key).then(|| e.0.s.clone())
    }
    /// Match `table[seq[0]]` OR multi-depot `table[depot_expr][seq[0]]`, returning the 1D table ID!
    fn resolve_depot_table_at_list_zero(
        &mut self,
        e: &Expr,
        list_idx: usize,
        expect_n: usize,
    ) -> Option<usize> {
        let Kind::Name(ix) = &e.1 else {
            return None;
        };
        if ix.len() == 1 {
            let idx = self.match_list_index(&ix[0], list_idx)?;
            if !matches!(idx.1, Kind::Number(x) if x == 0.0) {
                return None;
            }
            return self.ensure_const_table(&e.0.s, 1, expect_n);
        }
        if ix.len() == 2 {
            let idx = self.match_list_index(&ix[1], list_idx)?;
            if !matches!(idx.1, Kind::Number(x) if x == 0.0) {
                return None;
            }
            let row = self.eval(&ix[0]).ok()?.int().ok()?;
            if row < 0 {
                return None;
            }
            let row = row as usize;
            let key = e.0.s.as_str();
            if let Some(dense::Dense::Numbers {
                cells,
                width: Some(w),
                rows,
                ..
            }) = self.dense.get_mut(key)
            {
                if *w != expect_n || (row + 1).saturating_mul(*w) > cells.len() {
                    return None;
                }
                let id = *rows.entry(row).or_insert_with(|| {
                    self.m
                        .tables
                        .push((1, cells[row * *w..(row + 1) * *w].to_vec().into()));
                    self.m.tables.len() - 1
                });
                return Some(id);
            }
            let cache_key = format!("{key}[{row}]/0");
            if let Some(&id) = self.tables.get(&cache_key) {
                return Some(id);
            }
            let mut cells = Vec::with_capacity(expect_n);
            for c in 0..expect_n {
                let Some(Val::Num(v)) = self.get(&format!("{key}[{row}][{c}]")) else {
                    return None;
                };
                cells.push(v);
            }
            let id = self.m.tables.len();
            self.tables.insert(cache_key, id);
            self.m.tables.push((1, cells.into()));
            return Some(id);
        }
        None
    }
    /// Match `table[seq[i - 1]][seq[i]]` returning `table_name`.
    fn match_table_arc_at_list(&self, e: &Expr, list_idx: usize, key: &str) -> Option<String> {
        let Kind::Name(ix) = &e.1 else {
            return None;
        };
        if ix.len() != 2 {
            return None;
        }
        let i0 = self.match_list_index(&ix[0], list_idx)?;
        let i1 = self.match_list_index(&ix[1], list_idx)?;
        (Self::is_ident_minus_one(i0, key) && Self::is_ident(i1, key)).then(|| e.0.s.clone())
    }
    fn subscript(&mut self, v: Val, i: Val) -> Result<Val> {
        if let Val::TwScan(sid) = v {
            let (list_idx, ear_t, dep_t, arc_t, serv_t) = self.tw_scans[sid];
            let len_val = self.list_length(list_idx);
            // Match `endTime[k][c - 1]` -> compact single Op::ListTwEnd node!
            if let (Val::Ref(idx_id), Val::Ref(len_id)) = (i, len_val)
                && let Op::Call(op) = &self.m.nodes[idx_id].op
                && op == "-"
                && self.m.nodes[idx_id].args.len() == 2
                && self.m.nodes[idx_id].args[0] == len_id
                && matches!(self.m.nodes[self.m.nodes[idx_id].args[1]].op, Op::Constant(x) if x == 1.0)
            {
                let args = self.list_args(list_idx)?;
                return Ok(Val::Ref(
                    self.m
                        .push(Op::ListTwEnd(list_idx, ear_t, dep_t, arc_t, serv_t), args),
                ));
            }
            return Err("unsupported dynamic index into lifted time-window scan".into());
        }
        match v {
            Val::Seq(k) if matches!(i, Val::Num(_)) => self.sequences[k]
                .get(i.int()? as usize)
                .ok_or_else(|| "index out of range".into()),
            Val::Seq(k) => match &self.sequences[k] {
                Sequence::Items(items) => {
                    if let Val::Ref(idx_id) = i
                        && !items.is_empty()
                        && items.iter().all(|v| matches!(v, Val::List(_)))
                    {
                        return Ok(Val::DynList(k, idx_id));
                    }
                    self.select(i, items.clone())
                }
                Sequence::Runs(runs) => {
                    let id = i.node(&mut self.m)?;
                    Ok(Val::Ref(self.m.push(Op::Step(runs.clone()), vec![id])))
                }
            },
            Val::List(k) => {
                let len = self.list_length(k);
                let item = if matches!(i, Val::Num(_)) {
                    Self::index(&self.lists[k], i)?
                } else {
                    self.select(i, self.lists[k].clone())?
                };
                if matches!(len, Val::Num(_)) {
                    return Ok(item);
                }
                let active = self.call("<", vec![i, len])?;
                self.call("?", vec![active, item, Val::Num(f64::NAN)])
            }
            Val::Map(mid) => {
                let key = self.val_key(i)?;
                Ok(self.map_get(mid, &key).unwrap_or(Val::Nil))
            }
            _ => Err("expected indexed sequence".into()),
        }
    }
    pub(super) fn lookup(&mut self, key: &str, ix: &[Val]) -> Result<Val> {
        if let Some(v) = self.get(key) {
            return ix.iter().try_fold(v, |base, &i| self.subscript(base, i));
        }
        if self.dense.contains_key(key) {
            return self.dense_lookup(key, ix);
        }
        match ix.split_first() {
            None if self.dims.contains_key(key) => {
                let n = self.dims[key];
                if n > 2_000_000 {
                    return Err("array too large".into());
                }
                let items = (0..n)
                    .map(|j| self.lookup(&format!("{key}[{j}]"), &[]))
                    .collect::<Result<_>>()?;
                Ok(self.seq(items))
            }
            None => Err(format!("undefined name or index {key}")),
            Some((v @ Val::Num(_), rest)) => self.lookup(&format!("{key}[{}]", v.int()?), rest),
            Some((v, rest)) => {
                let n = *self
                    .dims
                    .get(key)
                    .ok_or_else(|| format!("unknown array {key}"))?;
                if n == 0 || n > 100_000 {
                    return Err("invalid array size".into());
                }
                // Store an immutable constant matrix once, regardless of how many
                // arcs in a tour look up a distance in it.
                if self.phase == "model" && rest.len() <= 1 {
                    let cache_key = format!("{key}/{}", rest.len());
                    if !self.tables.contains_key(&cache_key) {
                        let width = if rest.is_empty() {
                            1
                        } else {
                            *self.dims.get(&format!("{key}[0]")).unwrap_or(&0)
                        };
                        if width > 0 && n.saturating_mul(width) <= 8_000_000 {
                            let mut cells = Vec::new();
                            'rows: for r in 0..n {
                                let row = format!("{key}[{r}]");
                                if !rest.is_empty() && self.dims.get(&row) != Some(&width) {
                                    break;
                                }
                                for col in 0..width {
                                    let value = if rest.is_empty() {
                                        self.get(&row)
                                    } else {
                                        self.get(&format!("{row}[{col}]"))
                                    };
                                    if let Some(Val::Num(x)) = value {
                                        cells.push(x)
                                    } else {
                                        break 'rows;
                                    }
                                }
                            }
                            if cells.len() == n * width {
                                self.tables.insert(cache_key.clone(), self.m.tables.len());
                                self.m.tables.push((width, cells.into()))
                            }
                        }
                    }
                    if let Some(&id) = self.tables.get(&cache_key) {
                        let args = ix
                            .iter()
                            .map(|v| v.node(&mut self.m))
                            .collect::<Result<_>>()?;
                        return Ok(Val::Ref(self.m.push(Op::Table(id), args)));
                    }
                }
                let mut a = vec![];
                for j in 0..n {
                    a.push(self.lookup(&format!("{key}[{j}]"), rest)?)
                }
                if rest.is_empty()
                    && let Val::Ref(idx_id) = *v
                    && !a.is_empty()
                    && a.iter().all(|item| matches!(item, Val::List(_)))
                {
                    if let Val::Seq(seq_id) = self.seq(a) {
                        return Ok(Val::DynList(seq_id, idx_id));
                    }
                    unreachable!();
                }
                self.select(*v, a)
            }
        }
    }
    fn lookup_is_nil(&mut self, e: &Expr) -> Result<bool> {
        if let Kind::Name(ix) = &e.1 {
            if ix.is_empty() {
                return Ok(self.get(&e.0.s).is_none_or(|v| v == Val::Nil));
            }
            let ids = ix
                .iter()
                .map(|x| self.eval(x))
                .collect::<Result<Vec<_>>>()?;
            if ids.iter().all(|v| matches!(v, Val::Num(_))) {
                if let Some(mut v) = self.get(&e.0.s) {
                    for id in ids {
                        let k = id.int()?;
                        if k < 0 {
                            return Ok(true);
                        }
                        match v {
                            Val::Seq(s) => match self.sequences[s].get(k as usize) {
                                Some(next) => v = next,
                                None => return Ok(true),
                            },
                            _ => return Ok(true),
                        }
                    }
                    return Ok(v == Val::Nil);
                }
                let mut key = e.0.s.clone();
                for id in ids {
                    use std::fmt::Write;
                    write!(key, "[{}]", id.int()?).unwrap();
                }
                return Ok(self.get(&key).is_none_or(|v| v == Val::Nil));
            }
        }
        Ok(self.eval(e)? == Val::Nil)
    }
    /// Detect a dynamic list-length upper bound `c`, `count(seq)`, or `c - k` / `count(seq) - k`.
    /// Returns `(list_index, bound_ref_val, max_upper_exclusive_minus_incl)`.
    fn dynamic_list_bound(&mut self, hi: &Expr) -> Result<Option<(usize, Val, i64)>> {
        if Self::simple(hi)
            || matches!(&hi.1, Kind::Call(f, a) if f == "count" && a.iter().all(Self::simple))
        {
            if let Val::Ref(id) = self.eval(hi)?
                && let Some(i) = self.lengths.iter().position(|v| *v == Val::Ref(id))
            {
                return Ok(Some((i, Val::Ref(id), self.lists[i].len() as i64)));
            }
            return Ok(None);
        }
        if let Kind::Call(op, a) = &hi.1
            && op == "-"
            && a.len() == 2
            && (Self::simple(&a[0])
                || matches!(&a[0].1, Kind::Call(f, ca) if f == "count" && ca.iter().all(Self::simple)))
            && let Val::Ref(id) = self.eval(&a[0])?
            && let Some(i) = self.lengths.iter().position(|v| *v == Val::Ref(id))
            && let Ok(offset) = self.eval(&a[1]).and_then(Val::int)
            && offset >= 0
        {
            let bound = self.call("-", vec![Val::Ref(id), Val::Num(offset as f64)])?;
            let cap = (self.lists[i].len() as i64 - offset).max(0);
            return Ok(Some((i, bound, cap)));
        }
        Ok(None)
    }
    pub(super) fn eval(&mut self, Expr(t, k): &Expr) -> Result<Val> {
        match k {
            Kind::Text(s) => Ok(self.text(s.clone())),
            Kind::Number(x) => Ok(Val::Num(*x)),
            Kind::Name(ix) => {
                if ix.is_empty() {
                    match t.s.as_str() {
                        "inf" => return Ok(Val::Num(f64::INFINITY)),
                        "false" => return Ok(Val::Num(0.)),
                        "true" => return Ok(Val::Num(1.)),
                        "nil" => return Ok(Val::Nil),
                        "io" => return Ok(Val::Io),
                        "math" => return Ok(Val::Math),
                        "json" => return Ok(Val::Json),
                        "Infinity" => return Ok(Val::Num(f64::INFINITY)),
                        "NaN" => return Ok(Val::Num(f64::NAN)),
                        _ => (),
                    }
                }
                match ix.as_slice() {
                    [] => return self.lookup(&t.s, &[]),
                    [a] => {
                        let i = self.eval(a)?;
                        return self.lookup(&t.s, &[i]);
                    }
                    [a, b] => {
                        let i = self.eval(a)?;
                        let j = self.eval(b)?;
                        return self.lookup(&t.s, &[i, j]);
                    }
                    _ => (),
                }
                let ids = ix
                    .iter()
                    .map(|e| self.eval(e))
                    .collect::<Result<Vec<_>>>()?;
                self.lookup(&t.s, &ids)
            }
            Kind::Index(base, index) => {
                let v = self.eval(base)?;
                let i = self.eval(index)?;
                self.subscript(v, i)
            }
            Kind::Member(base, name, arguments) => {
                let v = self.eval(base)?;
                let args = arguments
                    .as_ref()
                    .map(|a| a.iter().map(|e| self.eval(e)).collect::<Result<Vec<_>>>())
                    .transpose()?;
                self.member(v, name, args.as_deref())
            }
            Kind::Scan(bind, prev, body, seed) => {
                let mut value = self.eval(seed)?;
                let mut items = Vec::new();
                if let Bind(key, lo, incl, Some(hi), None) = bind.as_ref()
                    && let Some((list_idx, _, cap)) = self.dynamic_list_bound(hi)?
                {
                    let first = self.eval(lo)?.int()?;
                    let n = self.lists[list_idx].len();
                    // Lift PDPTW cumulative load scan:
                    // array(0...c, (i, prev) => prev + demands[seq[i]], 0)
                    if first == 0
                        && !*incl
                        && cap == n as i64
                        && value == Val::Num(0.0)
                        && let Kind::Call(add_op, add_a) = &body.1
                        && add_op == "+"
                        && add_a.len() == 2
                        && let Some(dem_name) = if Self::is_ident(&add_a[0], prev) {
                            self.match_table_at_list(&add_a[1], list_idx, key)
                        } else if Self::is_ident(&add_a[1], prev) {
                            self.match_table_at_list(&add_a[0], list_idx, key)
                        } else {
                            None
                        }
                        && let Some(dem_t) = self.ensure_const_table(&dem_name, 1, n)
                    {
                        return Ok(Val::PrefixScan(list_idx, dem_t));
                    }
                    // Lift Solomon/GH VRPTW recursive scan:
                    // array(0...c, (i, prev) => max(ear[seq[i]], i==0 ? dep[seq[0]] : prev + arc[seq[i-1]][seq[i]]) + serv[seq[i]], 0)
                    if first == 0
                        && !*incl
                        && cap == n as i64
                        && value == Val::Num(0.0)
                        && let Kind::Call(add_op, add_a) = &body.1
                        && add_op == "+"
                        && add_a.len() == 2
                        && let Some(serv_name) = self.match_table_at_list(&add_a[1], list_idx, key)
                        && let Kind::Call(max_op, max_a) = &add_a[0].1
                        && max_op == "max"
                        && max_a.len() == 2
                        && let Some(ear_name) = self.match_table_at_list(&max_a[0], list_idx, key)
                        && let Kind::Call(q_op, q_a) = &max_a[1].1
                        && matches!(q_op.as_str(), "?" | "iif")
                        && q_a.len() == 3
                        && matches!(&q_a[0].1, Kind::Call(eq_op, ea) if eq_op == "==" && ea.len() == 2 && Self::is_ident(&ea[0], key) && matches!(ea[1].1, Kind::Number(x) if x == 0.0))
                        && let Kind::Call(p_op, p_a) = &q_a[2].1
                        && p_op == "+"
                        && p_a.len() == 2
                        && Self::is_ident(&p_a[0], prev)
                        && let Some(arc_name) = self.match_table_arc_at_list(&p_a[1], list_idx, key)
                        && let Some(dep_t) =
                            self.resolve_depot_table_at_list_zero(&q_a[1], list_idx, n)
                        && let (Some(ear_t), Some(arc_t), Some(serv_t)) = (
                            self.ensure_const_table(&ear_name, 1, n),
                            self.ensure_const_table(&arc_name, 2, n),
                            self.ensure_const_table(&serv_name, 1, n),
                        )
                    {
                        let sid = self.tw_scans.len();
                        self.tw_scans.push((list_idx, ear_t, dep_t, arc_t, serv_t));
                        return Ok(Val::TwScan(sid));
                    }
                    self.locals.push(HashMap::new());
                    for j in first..cap + i64::from(*incl) {
                        self.tick()?;
                        self.bind_local(key, Val::Num(j as f64));
                        self.bind_local(prev, value);
                        value = self.eval(body)?;
                        items.push(value);
                    }
                    self.locals.pop();
                } else {
                    self.expand(std::slice::from_ref(bind.as_ref()), &mut |c| {
                        c.bind_local(prev, value);
                        value = c.eval(body)?;
                        items.push(value);
                        Ok(())
                    })?;
                }
                Ok(self.seq(items))
            }
            Kind::Members(collection, key, body) => {
                let set = self.eval(collection)?;
                // Lift `sum(list, j => constTable[j])` into a single compact Op::ListSumTable node!
                if t.s == "sum"
                    && let Val::List(list_idx) = set
                    && let Kind::Name(ix) = &body.1
                    && ix.len() == 1
                    && Self::is_ident(&ix[0], key)
                    && let Some(tid) =
                        self.ensure_const_table(&body.0.s, 1, self.lists[list_idx].len())
                {
                    let args = self.list_args(list_idx)?;
                    return Ok(Val::Ref(self.m.push(Op::ListSumTable(list_idx, tid), args)));
                }
                let (items, masks) = match set {
                    Val::Set(i) => (
                        (0..self.sets[i].len())
                            .map(|j| Val::Num(j as f64))
                            .collect::<Vec<_>>(),
                        self.sets[i].clone(),
                    ),
                    Val::List(i) => {
                        let length = self.list_length(i);
                        let masks = (0..self.lists[i].len())
                            .map(|j| self.call("<", vec![Val::Num(j as f64), length]))
                            .collect::<Result<_>>()?;
                        (self.lists[i].clone(), masks)
                    }
                    Val::Seq(i) => (
                        self.sequences[i].iter().collect(),
                        vec![Val::Num(1.); self.sequences[i].len()],
                    ),
                    _ => return Err("expected collection".into()),
                };
                let mut terms = vec![];
                self.locals.push(HashMap::new());
                for (item, mask) in items.into_iter().zip(masks) {
                    self.bind_local(key, item);
                    let v = self.eval(body)?;
                    terms.push(self.mask(&t.s, mask, v)?)
                }
                self.locals.pop();
                self.call(&t.s, terms)
            }
            Kind::Reduce(b, e) => {
                if t.s == "sum"
                    && let Some(value) = self.dot(b, e)?
                {
                    return Ok(value);
                }
                let mut args = vec![];
                if let [Bind(key, lo, incl, Some(hi), None)] = b.as_slice()
                    && let Some((list_idx, bound, cap)) = self.dynamic_list_bound(hi)?
                {
                    let first = self.eval(lo)?.int()?;
                    let n = self.lists[list_idx].len();
                    // Lift `sum(1...c, i => dist[seq[i-1]][seq[i]])` into 1 Op::ListArcSum node!
                    if t.s == "sum"
                        && first == 1
                        && !*incl
                        && cap == n as i64
                        && let Some(arc_name) = self.match_table_arc_at_list(e, list_idx, key)
                        && let Some(tid) = self.ensure_const_table(&arc_name, 2, n)
                    {
                        let args = self.list_args(list_idx)?;
                        return Ok(Val::Ref(self.m.push(Op::ListArcSum(list_idx, tid), args)));
                    }
                    // Lift `and(0...c, i => routeQuantity[k][i] <= cap)` into 1 Op::ListMaxPrefixSum <= cap!
                    if t.s == "and"
                        && first == 0
                        && !*incl
                        && cap == n as i64
                        && let Kind::Call(cmp_op, cmp_a) = &e.1
                        && cmp_op == "<="
                        && cmp_a.len() == 2
                    {
                        let pscan = match &cmp_a[0].1 {
                            Kind::Name(ix)
                                if ix.len() >= 2 && Self::is_ident(ix.last().unwrap(), key) =>
                            {
                                let outer: Result<Vec<Val>> =
                                    ix[..ix.len() - 1].iter().map(|x| self.eval(x)).collect();
                                outer.ok().and_then(|o| self.lookup(&cmp_a[0].0.s, &o).ok())
                            }
                            Kind::Index(base, idx) if Self::is_ident(idx, key) => {
                                self.eval(base).ok()
                            }
                            _ => None,
                        };
                        if let Some(Val::PrefixScan(s_list, dem_t)) = pscan
                            && s_list == list_idx
                            && let Ok(cap_v) = self.eval(&cmp_a[1])
                        {
                            let args = self.list_args(list_idx)?;
                            let max_node =
                                Val::Ref(self.m.push(Op::ListMaxPrefixSum(list_idx, dem_t), args));
                            return self.call("<=", vec![max_node, cap_v]);
                        }
                    }
                    // Lift `sum(0...c, i => max(0, endTime[k][i] - latestEnd[seq[i]]))` into 1 Op::ListTwLate node!
                    if t.s == "sum"
                        && first == 0
                        && !*incl
                        && cap == n as i64
                        && let Kind::Call(mop, ma) = &e.1
                        && mop == "max"
                        && ma.len() == 2
                        && matches!(ma[0].1, Kind::Number(x) if x == 0.0)
                        && let Kind::Call(sop, sa) = &ma[1].1
                        && sop == "-"
                        && sa.len() == 2
                        && let Some(late_name) = self.match_table_at_list(&sa[1], list_idx, key)
                        && let Some(late_t) = self.ensure_const_table(&late_name, 1, n)
                    {
                        // Resolve `sa[0]` = `endTime[k][i]` (either Kind::Name([k, i]) or Kind::Index(endTime[k], i))
                        let tw_scan = match &sa[0].1 {
                            Kind::Name(ix)
                                if ix.len() >= 2 && Self::is_ident(ix.last().unwrap(), key) =>
                            {
                                let outer: Result<Vec<Val>> =
                                    ix[..ix.len() - 1].iter().map(|x| self.eval(x)).collect();
                                outer.ok().and_then(|o| self.lookup(&sa[0].0.s, &o).ok())
                            }
                            Kind::Index(base, idx) if Self::is_ident(idx, key) => {
                                self.eval(base).ok()
                            }
                            _ => None,
                        };
                        if let Some(Val::TwScan(sid)) = tw_scan {
                            let (s_list, ear_t, dep_t, arc_t, serv_t) = self.tw_scans[sid];
                            if s_list == list_idx {
                                let args = self.list_args(list_idx)?;
                                return Ok(Val::Ref(self.m.push(
                                    Op::ListTwLate(list_idx, ear_t, dep_t, arc_t, serv_t, late_t),
                                    args,
                                )));
                            }
                        }
                    }
                    self.locals.push(HashMap::new());
                    for j in first..cap + i64::from(*incl) {
                        self.tick()?;
                        self.bind_local(key, Val::Num(j as f64));
                        let term = self.eval(e)?;
                        let mask = self.call(
                            if *incl { "<=" } else { "<" },
                            vec![Val::Num(j as f64), bound],
                        )?;
                        args.push(self.mask(&t.s, mask, term)?);
                    }
                    self.locals.pop();
                } else {
                    self.expand(b, &mut |c| {
                        args.push(c.eval(e)?);
                        Ok(())
                    })?;
                }
                self.call(&t.s, args)
            }
            Kind::Call(op, a) => {
                if matches!(op.as_str(), "&&" | "||") && a.len() == 2 {
                    let first = self.eval(&a[0])?;
                    if first == Val::Num(if op == "&&" { 0. } else { 1. }) {
                        return Ok(first);
                    }
                    let second = self.eval(&a[1])?;
                    return self.call(op, vec![first, second]);
                }
                if matches!(op.as_str(), "==" | "!=")
                    && a.len() == 2
                    && a.iter().any(|e| e.0.s == "nil")
                {
                    let e = &a[usize::from(a[0].0.s == "nil")];
                    let nil = self.lookup_is_nil(e)?;
                    return Ok(Val::Num((nil == (op == "==")) as u8 as f64));
                }
                if matches!(op.as_str(), "?" | "iif") && a.len() == 3 {
                    let cond = self.eval(&a[0])?;
                    if let Val::Num(_) = cond {
                        return self.eval(&a[if cond.truth()? { 1 } else { 2 }]);
                    }
                    let yes = self.eval(&a[1])?;
                    let no = self.eval(&a[2])?;
                    return self.call("?", vec![cond, yes, no]);
                }
                if op == "at" && a.len() >= 2 && matches!(&a[0].1,Kind::Name(ix) if ix.is_empty()) {
                    let ix = a[1..]
                        .iter()
                        .map(|e| self.eval(e))
                        .collect::<Result<Vec<_>>>()?;
                    return self.lookup(&a[0].0.s, &ix);
                }
                if let [lhs, rhs] = a.as_slice()
                    && matches!(
                        op.as_str(),
                        "+" | "-" | "*" | "/" | "%" | "==" | "!=" | "<=" | ">=" | "<" | ">"
                    )
                {
                    let x = self.eval(lhs)?;
                    let y = self.eval(rhs)?;
                    if let (Val::Num(a), Val::Num(b)) = (x, y) {
                        let result = calc(op, [a, b].into_iter());
                        if !result.is_finite() {
                            return Err(format!("invalid constant arithmetic {op}"));
                        }
                        return Ok(Val::Num(result));
                    }
                    return self.call(op, vec![x, y]);
                }
                let args = a.iter().map(|e| self.eval(e)).collect::<Result<Vec<_>>>()?;
                if let Some(Val::Lambda(lid)) = self.get(op) {
                    return self.invoke_lambda(lid, args);
                }
                if self.program.contains_key(op) {
                    return self.invoke(op, args);
                }
                self.call(op, args)
            }
            Kind::Array(a) => {
                let vs = a.iter().map(|e| self.eval(e)).collect::<Result<_>>()?;
                Ok(self.seq(vs))
            }
            Kind::MapLit(pairs) => {
                let mut entries = Vec::with_capacity(pairs.len());
                for (ke, ve) in pairs {
                    let kv = self.eval(ke)?;
                    let k = self.val_key(kv)?;
                    let v = self.eval(ve)?;
                    entries.push((k, v));
                }
                Ok(self.new_map(entries))
            }
            Kind::Lambda(params, body) => {
                let lid = self.lambdas.len();
                self.lambdas.push((params.clone(), body.clone()));
                Ok(Val::Lambda(lid))
            }
        }
    }
    fn mask(&mut self, op: &str, mask: Val, value: Val) -> Result<Val> {
        let neutral = match op {
            "sum" | "or" | "xor" => 0.,
            "prod" | "and" => 1.,
            "min" => f64::INFINITY,
            "max" => f64::NEG_INFINITY,
            _ => return Err("unsupported masked aggregate".into()),
        };
        if let Val::Num(b) = mask {
            return Ok(if b == 1. { value } else { Val::Num(neutral) });
        }
        self.call("?", vec![mask, value, Val::Num(neutral)])
    }
    pub(super) fn call(&mut self, op: &str, args: Vec<Val>) -> Result<Val> {
        use Val::*;
        match (op, args.as_slice()) {
            ("+" | "==" | "!=", [a, b]) if matches!(a, Text(_)) || matches!(b, Text(_)) => {
                let (x, y) = (self.show(*a)?, self.show(*b)?);
                return Ok(if op == "+" {
                    self.text(x + &y)
                } else {
                    Num(((x == y) == (op == "==")) as u8 as f64)
                });
            }
            ("dist", [a, b]) => {
                let delta = self.call("-", vec![*a, *b])?;
                return self.call("abs", vec![delta]);
            }
            ("map", []) => return Ok(self.new_map(vec![])),
            ("map", _) => return Ok(self.seq(args)),
            ("in", [needle, Seq(i)]) => {
                let hit = self.sequences[*i].iter().any(|v| self.val_eq(v, *needle));
                return Ok(Num(usize::from(hit) as f64));
            }
            ("in", [needle, Map(mid)]) => {
                let ks = self.val_key(*needle)?;
                return Ok(Num(usize::from(self.map_get(*mid, &ks).is_some()) as f64));
            }
            ("in", [needle, List(i)]) => return self.call("contains", vec![List(*i), *needle]),
            ("in", [needle, Set(i)]) => return self.call("contains", vec![Set(*i), *needle]),
            ("sort", [Seq(i)]) => return self.member(Seq(*i), "sort", Some(&[])),
            ("sort", [Seq(i), f @ Lambda(_)]) => return self.member(Seq(*i), "sort", Some(&[*f])),
            ("distinct", _) => {
                let flat: Vec<Val> = if let [Seq(i)] = args.as_slice() {
                    self.sequences[*i].iter().collect()
                } else {
                    args
                };
                if flat.len() <= 1 {
                    return Ok(Num(1.0));
                }
                if flat.iter().all(|v| matches!(v, Num(_))) {
                    let mut nums: Vec<f64> = flat.iter().map(|v| v.number().unwrap()).collect();
                    nums.sort_unstable_by(f64::total_cmp);
                    let ok = nums.windows(2).all(|w| (w[1] - w[0]).abs() > 1e-9);
                    return Ok(Num(usize::from(ok) as f64));
                }
                let ids: Vec<Id> = flat
                    .into_iter()
                    .map(|v| v.node(&mut self.m))
                    .collect::<Result<_>>()?;
                return Ok(Ref(self.m.push(Op::AllDifferent, ids)));
            }
            ("constArray", [v @ Seq(i)]) => {
                for a in self.sequences[*i].iter() {
                    a.number()?;
                }
                return Ok(*v);
            }
            ("stepArray", [Seq(i), Seq(j)]) => {
                let (indices, values) = (&self.sequences[*i], &self.sequences[*j]);
                if indices.len() != values.len() || indices.len() == 0 {
                    return Err("stepArray length mismatch".into());
                }
                let mut runs = Vec::with_capacity(indices.len());
                let mut prev = 0;
                for (bound, v) in indices.iter().zip(values.iter()) {
                    let end = bound.int()? as usize;
                    if end <= prev || end > 2_000_000 {
                        return Err("invalid stepArray boundary".into());
                    }
                    runs.push((end, v.number()?));
                    prev = end;
                }
                self.sequences.push(Sequence::Runs(runs.into()));
                return Ok(Seq(self.sequences.len() - 1));
            }
            ("scalar", [Seq(i), Seq(j)]) => {
                if self.sequences[*i].len() != self.sequences[*j].len() {
                    return Err("scalar length mismatch".into());
                }
                let mut terms = vec![];
                for k in 0..self.sequences[*i].len() {
                    terms.push(self.call(
                        "*",
                        vec![
                            self.sequences[*i].get(k).unwrap(),
                            self.sequences[*j].get(k).unwrap(),
                        ],
                    )?)
                }
                return self.call("sum", terms);
            }
            ("piecewise", [Seq(i), Seq(j), z]) => {
                let constants = |idx: usize| {
                    self.sequences[idx]
                        .iter()
                        .map(|x| x.number())
                        .collect::<Result<Vec<_>>>()
                };
                let (xs, ys) = (constants(*i)?, constants(*j)?);
                if xs.len() < 2
                    || xs.len() != ys.len()
                    || xs.windows(2).any(|w| w[0] > w[1])
                    || xs.iter().chain(&ys).any(|x| !x.is_finite())
                {
                    return Err("invalid piecewise knots".into());
                }
                let node = z.node(&mut self.m)?;
                return Ok(Ref(self.m.push(Op::Piecewise(xs, ys), vec![node])));
            }
            ("at", [base, ix @ ..]) if !ix.is_empty() => {
                return ix.iter().try_fold(*base, |v, &i| self.subscript(v, i));
            }
            ("contains", [Seq(i), v]) => {
                let mut tests = vec![];
                for k in 0..self.sequences[*i].len() {
                    let a = self.sequences[*i].get(k).unwrap();
                    tests.push(self.call(
                        if matches!(a, Set(_) | List(_)) {
                            "contains"
                        } else {
                            "=="
                        },
                        vec![a, *v],
                    )?)
                }
                return self.call("or", tests);
            }
            ("presence", [Interval(..)]) => return Ok(Num(1.)),
            ("presence", [Optional(_, _, p)]) => return Ok(Ref(*p)),
            ("start" | "end" | "length" | "count", [Optional(a, z, p)]) => {
                let value = self.call(op, vec![Interval(*a, *z)])?;
                return self.call(
                    "?",
                    vec![
                        Ref(*p),
                        value,
                        Num(if op == "count" { 0. } else { f64::NAN }),
                    ],
                );
            }
            ("contains", [Interval(a, z), Interval(b, y)]) => {
                let left = self.call("<=", vec![Ref(*a), Ref(*b)])?;
                let right = self.call("<=", vec![Ref(*y), Ref(*z)])?;
                return self.call("and", vec![left, right]);
            }
            ("contains", [Interval(a, z), i]) => {
                let left = self.call("<=", vec![Ref(*a), *i])?;
                let right = self.call("<", vec![*i, Ref(*z)])?;
                return self.call("and", vec![left, right]);
            }
            ("hull" | "intersection", [Seq(i)]) => {
                return self.call(op, self.sequences[*i].iter().collect());
            }
            ("hull" | "intersection", [Interval(..), ..]) => {
                let (mut starts, mut ends) = (vec![], vec![]);
                for item in args {
                    let Interval(a, z) = item else {
                        return Err("expected mandatory intervals".into());
                    };
                    starts.push(Ref(a));
                    ends.push(Ref(z));
                }
                let hull = op == "hull";
                let a = self
                    .call(if hull { "min" } else { "max" }, starts)?
                    .node(&mut self.m)?;
                let z = self
                    .call(if hull { "max" } else { "min" }, ends)?
                    .node(&mut self.m)?;
                if hull {
                    return Ok(Interval(a, z));
                }
                let present = self.call("<", vec![Ref(a), Ref(z)])?.node(&mut self.m)?;
                return Ok(Optional(a, z, present));
            }
            ("array", _) => return Ok(self.seq(args)),
            ("find", [Seq(id), needle]) => {
                let j = needle.int()? as usize;
                let mut result = Num(-1.);
                for k in (0..self.sequences[*id].len()).rev() {
                    let s = self.sequences[*id].get(k).unwrap();
                    let bit = match s {
                        Set(i) => *self.sets[i].get(j).ok_or("invalid find index")?,
                        List(i) => self.call("contains", vec![List(i), *needle])?,
                        _ => return Err("find expects an array of sets or lists".into()),
                    };
                    result = self.call("?", vec![bit, Num(k as f64), result])?;
                }
                if let Ref(i) = result {
                    self.found.insert(i, j);
                }
                return Ok(result);
            }
            ("intersection" | "union", [Set(a), rhs]) => {
                let n = self.sets[*a].len();
                let other = match rhs {
                    Set(b) if self.sets[*b].len() == n => self.sets[*b].clone(),
                    Seq(b) => {
                        let mut bits = vec![Num(0.); n];
                        for item in self.sequences[*b].iter() {
                            let j = item.int()? as usize;
                            *bits.get_mut(j).ok_or("invalid set member")? = Num(1.);
                            if op == "intersection"
                                && let Ref(node) = self.sets[*a][j]
                                && matches!(self.m.nodes[node].op, Op::At(_))
                                && let Some(&owner) = self.found.get(&self.m.nodes[node].args[0])
                            {
                                self.m.conflicts.push((owner, j))
                            }
                        }
                        bits
                    }
                    _ => return Err("incompatible set operand".into()),
                };
                let mut bits = vec![];
                for (j, b) in other.into_iter().enumerate() {
                    let a = self.sets[*a][j];
                    bits.push(match (op, b) {
                        ("intersection", Num(0.)) => Num(0.),
                        ("intersection", Num(1.)) => a,
                        ("union", Num(1.)) => Num(1.),
                        ("union", Num(0.)) => a,
                        _ => self.call(if op == "union" { "||" } else { "&&" }, vec![a, b])?,
                    })
                }
                self.sets.push(bits);
                return Ok(Set(self.sets.len() - 1));
            }
            ("count", [Set(i)]) => return self.call("sum", self.sets[*i].clone()),
            ("count", [List(i)]) => return Ok(self.list_length(*i)),
            ("count", [Seq(i)]) => return Ok(Num(self.sequences[*i].len() as f64)),
            ("contains", [Set(i), j @ Num(_)]) => return Self::index(&self.sets[*i], *j),
            ("contains", [Set(i), j]) => return self.select(*j, self.sets[*i].clone()),
            ("contains", [List(i), j]) => {
                let len = self.list_length(*i);
                let len_node = len.node(&mut self.m)?;
                let needle = j.node(&mut self.m)?;
                let mut args = Vec::with_capacity(2 + self.lists[*i].len());
                args.push(len_node);
                args.push(needle);
                for &v in &self.lists[*i] {
                    args.push(v.node(&mut self.m)?);
                }
                return Ok(Ref(self.m.push(Op::ListContains(*i), args)));
            }
            ("indexOf", [List(i), j]) => {
                let len = self.list_length(*i);
                let len_node = len.node(&mut self.m)?;
                let needle = j.node(&mut self.m)?;
                let mut args = Vec::with_capacity(2 + self.lists[*i].len());
                args.push(len_node);
                args.push(needle);
                for &v in &self.lists[*i] {
                    args.push(v.node(&mut self.m)?);
                }
                return Ok(Ref(self.m.push(Op::ListIndexOf(*i), args)));
            }
            ("indexOf", [DynList(seq_id, idx_id), j]) => {
                let lists: Vec<Val> = self.sequences[*seq_id].iter().collect();
                let mut positions = Vec::with_capacity(lists.len());
                for lv in lists {
                    positions.push(self.call("indexOf", vec![lv, *j])?);
                }
                return self.select(Ref(*idx_id), positions);
            }
            ("partition" | "disjoint" | "cover", _) => return self.collections(op, args),
            ("start", [Interval(a, _)]) => return Ok(Ref(*a)),
            ("end", [Interval(_, z)]) => return Ok(Ref(*z)),
            ("length" | "count", [Interval(a, z)]) => {
                return self.call("-", vec![Ref(*z), Ref(*a)]);
            }
            (
                "<",
                [
                    Interval(_, z) | Optional(_, z, _),
                    Interval(a, _) | Optional(a, _, _),
                ],
            )
            | (
                ">",
                [
                    Interval(a, _) | Optional(a, _, _),
                    Interval(_, z) | Optional(_, z, _),
                ],
            ) => {
                return self.call("<=", vec![Ref(*z), Ref(*a)]);
            }
            _ => (),
        }
        let n = args.len();
        let Some(code) = OpCode::from_name(op) else {
            return Err(format!("unsupported operator or arity {op}/{n}"));
        };
        let valid = match code {
            OpCode::Sum | OpCode::Prod | OpCode::And | OpCode::Or | OpCode::Xor => true,
            OpCode::Min | OpCode::Max => n > 0,
            OpCode::Abs
            | OpCode::Sqrt
            | OpCode::Cbrt
            | OpCode::Neg
            | OpCode::Not
            | OpCode::Sin
            | OpCode::Cos
            | OpCode::Tan
            | OpCode::Asin
            | OpCode::Acos
            | OpCode::Atan
            | OpCode::Sinh
            | OpCode::Cosh
            | OpCode::Tanh
            | OpCode::Log
            | OpCode::Log10
            | OpCode::Log2
            | OpCode::Exp
            | OpCode::Floor
            | OpCode::Ceil
            | OpCode::Round
            | OpCode::Trunc
            | OpCode::Sign => n == 1,
            OpCode::Iif => n == 3,
            OpCode::Add
            | OpCode::Sub
            | OpCode::Mul
            | OpCode::Div
            | OpCode::Mod
            | OpCode::Pow
            | OpCode::Atan2
            | OpCode::Hypot
            | OpCode::Eq
            | OpCode::Ne
            | OpCode::Le
            | OpCode::Ge
            | OpCode::Lt
            | OpCode::Gt
            | OpCode::LogicAnd
            | OpCode::LogicOr => n == 2,
        };
        if !valid {
            return Err(format!("unsupported operator or arity {op}/{n}"));
        }
        if args.iter().all(|v| matches!(v, Val::Num(_))) {
            let v = crate::model::calc_op(code, args.iter().map(|&v| v.number().unwrap()));
            if !v.is_finite() {
                return Err(format!("invalid constant arithmetic {op}"));
            }
            Ok(Val::Num(v))
        } else {
            let ids = args
                .into_iter()
                .map(|v| v.node(&mut self.m))
                .collect::<Result<Vec<_>>>()?;
            Ok(Val::Ref(self.m.push(Op::Call(code), ids)))
        }
    }
    fn collections(&mut self, op: &str, args: Vec<Val>) -> Result<Val> {
        if matches!(args.first(), Some(Val::List(_))) {
            let ids = args
                .iter()
                .map(|v| {
                    if let Val::List(i) = v {
                        Ok(*i)
                    } else {
                        Err("mixed collections".into())
                    }
                })
                .collect::<Result<Vec<_>>>()?;
            let n = self.lists[ids[0]].len();
            if ids.iter().any(|&i| self.lists[i].len() != n) {
                return Err("collection list domains differ".into());
            }
            // Native `disjoint(list_0..list_{k-1})` & `cover(list_0..list_{k-1})` on list variables!
            if op == "disjoint" || op == "cover" {
                let k = ids.len();
                let mut flat_args = Vec::with_capacity(k * (1 + n));
                for &i in &ids {
                    flat_args.extend(self.list_args(i)?);
                }
                let node_op = if op == "disjoint" {
                    Op::ListDisjoint(n, k)
                } else {
                    Op::ListCover(n, k)
                };
                return Ok(Val::Ref(self.m.push(node_op, flat_args)));
            }
            if op != "partition" || self.phase != "partition" {
                return Err("expected partition on lists".into());
            }
            if ids.len() == 1 && !self.list_read[ids[0]] {
                self.list_read[ids[0]] = true;
                return Ok(Val::Num(1.));
            }
            let mut group = vec![];
            for i in ids {
                if self.list_read[i] {
                    return Err("invalid list partition".into());
                }
                let idx = self.m.vars.len();
                self.list_length(i);
                group.push((i, idx))
            }
            self.m.routes.push(group);
            return Ok(Val::Num(1.));
        }
        let mut sets = vec![];
        for v in args {
            let Val::Set(i) = v else {
                return Err("expected sets".into());
            };
            sets.push(self.sets[i].clone())
        }
        let n = sets.first().ok_or("empty collection constraint")?.len();
        if sets.iter().any(|s| s.len() != n) {
            return Err("partition domains differ".into());
        }
        let mut tests = vec![];
        for i in 0..n {
            let total = self.call("sum", sets.iter().map(|s| s[i]).collect())?;
            tests.push(self.call(
                match op {
                    "partition" => "==",
                    "disjoint" => "<=",
                    _ => ">=",
                },
                vec![total, Val::Num(1.)],
            )?);
        }
        self.call("and", tests)
    }
}
