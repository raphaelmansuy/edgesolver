//! Fuse a complete adjacent-interval conjunction before dynamic indexing
//! expands every position into a copy of every alternative. Only pure index
//! expressions may be inspected speculatively. Other forms use normal eval.
use super::*;

impl Compiler<'_> {
    fn fixed_integer(&self, e: &Expr, shadow: &str) -> Option<i64> {
        match &e.1 {
            Kind::Number(n) => Val::Num(*n).int().ok(),
            Kind::Name(ix)
                if ix.is_empty()
                    && e.0.s != shadow
                    && !matches!(e.0.s.as_str(), "true" | "false" | "inf" | "nil" | "io") =>
            {
                self.get(&e.0.s)?.int().ok()
            }
            Kind::Call(op, a)
                if op == "count" && a.len() == 1 && !self.program.contains_key(op) =>
            {
                let Kind::Name(ix) = &a[0].1 else { return None };
                let mut name = a[0].0.s.clone();
                if name == shadow || self.dense.contains_key(&name) {
                    return None;
                }
                for part in ix {
                    use std::fmt::Write;
                    if self.get(&name).is_some() {
                        return None;
                    }
                    write!(name, "[{}]", self.fixed_integer(part, shadow)?).ok()?;
                }
                let Val::List(id) = self.get(&name)? else {
                    return None;
                };
                (self.list_read[id] && self.m.lengths[id].is_none())
                    .then_some(self.lists[id].len() as i64)
            }
            Kind::Call(op, a) if op == "-" && a.len() == 2 && !self.program.contains_key(op) => {
                let x = self.fixed_integer(&a[0], shadow)?;
                let y = self.fixed_integer(&a[1], shadow)?;
                Val::Num(x as f64 - y as f64).int().ok()
            }
            _ => None,
        }
    }

    fn partial_list_end(&self, e: &Expr, shadow: &str, incl: bool) -> Option<(usize, Id)> {
        let Kind::Call(op, a) = &e.1 else {
            return None;
        };
        if op != "-" || a.len() != 2 || self.program.contains_key(op) {
            return None;
        }
        let sub = self.fixed_integer(&a[1], shadow)?;
        if sub != 1 + i64::from(incl) {
            return None;
        }
        let Kind::Call(cop, ca) = &a[0].1 else {
            return None;
        };
        if cop != "count" || ca.len() != 1 || self.program.contains_key(cop) {
            return None;
        }
        let Kind::Name(ix) = &ca[0].1 else {
            return None;
        };
        let mut name = ca[0].0.s.clone();
        if name == shadow || self.dense.contains_key(&name) {
            return None;
        }
        for part in ix {
            use std::fmt::Write;
            if self.get(&name).is_some() {
                return None;
            }
            write!(name, "[{}]", self.fixed_integer(part, shadow)?).ok()?;
        }
        let Val::List(id) = self.get(&name)? else {
            return None;
        };
        if let Val::Ref(len_node) = self.lengths[id] {
            Some((id, len_node))
        } else {
            None
        }
    }

    // Return the permutation id, optional partial length node, and interval endpoints in list-value order.
    fn machine_operands(
        &self,
        binds: &[Bind],
        body: &Expr,
    ) -> Option<(usize, Option<Id>, Vec<Id>)> {
        let [Bind(key, lo, incl, Some(hi), None)] = binds else {
            return None;
        };
        let Kind::Call(op, terms) = &body.1 else {
            return None;
        };
        if op != "<"
            || self.program.contains_key(op)
            || self.fixed_integer(lo, "")? != 0
            || terms.len() != 2
            || matches!(key.as_str(), "true" | "false" | "inf" | "nil" | "io")
        {
            return None;
        }
        let partial = self.partial_list_end(hi, "", *incl);
        let end = if partial.is_none() {
            Some(self.fixed_integer(hi, "")?.checked_add(i64::from(*incl))?)
        } else {
            None
        };
        let var = |x: &Expr| x.0.s == *key && matches!(&x.1,Kind::Name(ix) if ix.is_empty());
        let mut identity = None;
        for (side, term) in terms.iter().enumerate() {
            let Kind::Name(indices) = &term.1 else {
                return None;
            };
            if term.0.s == *key
                || self.get(&term.0.s).is_some()
                || self.dense.contains_key(&term.0.s)
                    && !matches!(
                        self.dense.get(&term.0.s),
                        Some(dense::Dense::Intervals { .. })
                    )
            {
                return None;
            }
            let mut base = term.0.s.clone();
            let mut suffix = String::new();
            let mut machine = None;
            for index in indices {
                if let Some(x) = self.fixed_integer(index, key) {
                    use std::fmt::Write;
                    if machine.is_some() {
                        write!(suffix, "[{x}]").ok()?
                    } else {
                        write!(base, "[{x}]").ok()?;
                        if self.get(&base).is_some() {
                            return None;
                        }
                    }
                    continue;
                }
                let Kind::Name(parts) = &index.1 else {
                    return None;
                };
                let (pos, outer) = parts.split_last()?;
                if machine.is_some() || index.0.s == *key || self.dense.contains_key(&index.0.s) {
                    return None;
                }
                if side == 0 {
                    if !var(pos) {
                        return None;
                    }
                } else if !matches!(&pos.1,Kind::Call(f,a) if f=="+" && a.len()==2 &&
                    var(&a[0]) && self.fixed_integer(&a[1],key)==Some(1) && !self.program.contains_key(f))
                {
                    return None;
                }
                let mut name = index.0.s.clone();
                for x in outer {
                    use std::fmt::Write;
                    if self.get(&name).is_some() {
                        return None;
                    }
                    write!(name, "[{}]", self.fixed_integer(x, key)?).ok()?;
                }
                let Val::List(id) = self.get(&name)? else {
                    return None;
                };
                if let Some((pid, _)) = partial {
                    if id != pid {
                        return None;
                    }
                } else if !self.list_read[id] || self.m.lengths[id].is_some() {
                    return None;
                }
                machine = Some(id);
            }
            let shape = (machine?, base, suffix);
            if identity.as_ref().is_some_and(|first| first != &shape) {
                return None;
            }
            identity = Some(shape);
        }
        let (machine, base, suffix) = identity?;
        let n = self.lists[machine].len();
        if n < 2 {
            return None;
        }
        if let Some(e) = end
            && e != n as i64 - 1
        {
            return None;
        }
        let len_node = partial.map(|(_, l)| l);
        let mut args = Vec::with_capacity(3 * n + usize::from(len_node.is_some()));
        if let Some(l) = len_node {
            args.push(l);
        }
        for &v in &self.m.lists[machine] {
            args.push(self.m.vars[v].node)
        }
        if let Some(&dense::Dense::Intervals {
            first,
            height,
            width,
        }) = self.dense.get(&base)
        {
            let col: usize = if suffix.is_empty() && width == 1 {
                0
            } else {
                suffix.strip_prefix('[')?.strip_suffix(']')?.parse().ok()?
            };
            if height != n || col >= width {
                return None;
            }
            for j in 0..n {
                let (a, z) = self.m.intervals[first + j * width + col];
                args.extend([a, z]);
            }
            return Some((machine, len_node, args));
        }
        if self.dims.get(&base) != Some(&n) {
            return None;
        }
        for j in 0..n {
            let row = format!("{base}[{j}]");
            // Never bypass an intermediate array binding with a flat lookup.
            let mut name = row;
            for part in suffix.split_inclusive(']').filter(|s| !s.is_empty()) {
                if self.get(&name).is_some() {
                    return None;
                }
                name.push_str(part);
            }
            let Val::Interval(a, z) = self.get(&name)? else {
                return None;
            };
            if !matches!(self.m.nodes[a].op, Op::Decision)
                || !matches!(self.m.nodes[z].op, Op::Decision)
            {
                return None;
            }
            args.extend([a, z]);
        }
        Some((machine, len_node, args))
    }
    pub(super) fn cumulative_constraint<'a>(
        &mut self,
        binds: &[Bind],
        body: &'a Expr,
    ) -> Result<bool> {
        // Recognize: and(0...<horizon/makespan>, t => sum[...](w * contains(task, t)) <= cap)
        let [Bind(t_key, lo, _incl, Some(_hi), None)] = binds else {
            return Ok(false);
        };
        if self.fixed_integer(lo, "") != Some(0) {
            return Ok(false);
        }
        let Kind::Call(op, cmp_args) = &body.1 else {
            return Ok(false);
        };
        if op != "<=" || cmp_args.len() != 2 || self.program.contains_key(op) {
            return Ok(false);
        }
        let Ok(cap) = self.eval(&cmp_args[1]).and_then(Val::number) else {
            return Ok(false);
        };
        if !cap.is_finite() || cap < 0.0 {
            return Ok(false);
        }
        let Expr(sum_tok, Kind::Reduce(inner_binds, term)) = &cmp_args[0] else {
            return Ok(false);
        };
        if sum_tok.s != "sum" {
            return Ok(false);
        }
        let is_t = |e: &Expr| e.0.s == *t_key && matches!(&e.1, Kind::Name(ix) if ix.is_empty());
        let extract_contains = |e: &'a Expr| -> Option<&'a Expr> {
            let Kind::Call(f, a) = &e.1 else {
                return None;
            };
            if f == "contains" && a.len() == 2 && is_t(&a[1]) {
                Some(&a[0])
            } else {
                None
            }
        };
        let (w_expr, iv_expr) = if let Kind::Call(mul, margs) = &term.1
            && mul == "*"
            && margs.len() == 2
        {
            if let Some(iv) = extract_contains(&margs[1]) {
                (Some(&margs[0]), iv)
            } else if let Some(iv) = extract_contains(&margs[0]) {
                (Some(&margs[1]), iv)
            } else {
                return Ok(false);
            }
        } else if let Some(iv) = extract_contains(term) {
            (None, iv)
        } else {
            return Ok(false);
        };

        let mut weights = Vec::new();
        let mut args = Vec::new();
        let mut ok = true;
        self.expand(inner_binds, &mut |c| {
            let w = if let Some(we) = w_expr {
                match c.eval(we).and_then(Val::number) {
                    Ok(v) if v.is_finite() && v >= 0.0 => v,
                    _ => {
                        ok = false;
                        return Ok(());
                    }
                }
            } else {
                1.0
            };
            match c.eval(iv_expr) {
                Ok(Val::Interval(a, z)) => {
                    weights.push(w);
                    args.push(a);
                    args.push(z);
                }
                _ => ok = false,
            }
            Ok(())
        })?;
        if !ok || weights.is_empty() {
            return Ok(false);
        }
        let id = self.m.push(Op::Cumulative(cap, weights.into()), args);
        self.m.constraints.push(id);
        Ok(true)
    }

    pub(super) fn machine_constraint(&mut self, binds: &[Bind], body: &Expr) -> Result<bool> {
        if let Some((machine, len_node, args)) = self.machine_operands(binds, body) {
            let n = self.m.lists[machine].len();
            if n - 1 > self.expansion_limit - self.expanded {
                return Err("expansion limit exceeded".into());
            }
            self.expanded += n - 1;
            let op = if len_node.is_some() {
                Op::PartialMachine(machine)
            } else {
                Op::Machine(machine)
            };
            let id = self.m.push(op, args);
            self.m.constraints.push(id);
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::State;

    fn compile_order(n: usize, body: &str) -> Model {
        let text = format!(
            r#"function model(){{
            n={n};
            a[j in 0...n]<-interval(0,10000);
            s<-list(n);
            {body}
            minimize max[j in 0...n](end(a[j]));
        }}"#
        );
        compile(&text, &Default::default(), None).unwrap().0
    }
    fn machines(m: &Model) -> usize {
        m.nodes
            .iter()
            .filter(|node| matches!(node.op, Op::Machine(_)))
            .count()
    }
    const FULL: &str = "constraint count(s)==n; constraint and[i in 0...n-1](a[s[i]]<a[s[i+1]]);";

    #[test]
    fn machine_loss_matches_unfused_swaps_and_endpoint_edits() {
        for n in [2, 3, 33, 65] {
            let m = compile_order(n, FULL);
            let reference = compile_order(n, &FULL.replace("s[i]", "s[i+0]"));
            assert_eq!((machines(&m), machines(&reference)), (1, 0));
            let mut x = vec![0.; 3 * n];
            for i in 0..n {
                x[2 * i] = (i * 3) as f64;
                x[2 * i + 1] = x[2 * i] + 3.;
                x[m.lists[0][i]] = i as f64;
            }
            let mut state = State::new(&m, &x).unwrap();
            for k in 0..96 {
                let a = m.lists[0][k % n];
                let b = m.lists[0][(k + 1) % n];
                let z = 2 * ((k * 5) % n) + k % 2;
                let edits = [(a, x[b]), (b, x[a]), (z, (k * 7 % 31) as f64)];
                let mut y = x.clone();
                for (i, v) in edits {
                    y[i] = v
                }
                let expected = reference.score(&reference.full(&y).unwrap()).unwrap();
                assert_eq!(m.score(&m.full(&y).unwrap()).unwrap(), expected);
                assert_eq!(state.trial(&edits).unwrap(), expected);
                state.finish(k % 3 == 0);
                if k % 3 == 0 {
                    x = y
                }
                assert_eq!(
                    state.trial(&[]).unwrap(),
                    reference.score(&reference.full(&x).unwrap()).unwrap()
                );
                state.finish(false);
            }
        }
    }

    #[test]
    fn only_complete_pure_adjacencies_are_fused() {
        for body in [
            FULL.replace("n-1", "count(s)-1"),
            FULL.replace("0...n-1", "0..n-2"),
            "constraint count(s)==n; for[i in 0...n-1] constraint a[s[i]]<a[s[i+1]];".into(),
        ] {
            assert_eq!(machines(&compile_order(8, &body)), 1, "{body}");
        }
        for body in [
            FULL.replace("n-1", "n-2"),
            FULL.replace("s[i+1]", "s[i]"),
            FULL.replace("a[s[i]]<a[s[i+1]]", "a[s[i+1]]<a[s[i]]"),
            FULL.replace("constraint count(s)==n;", ""),
            FULL.replace("constraint and", "minimize and"),
            FULL.replace("a[s[i+1]]", "a[1]"),
        ] {
            assert_eq!(machines(&compile_order(8, &body)), 0, "{body}");
        }
    }
    #[test]
    fn native_chain_stores_linear_operands() {
        for n in [33, 64, 65, 257, 4096] {
            let m = compile_order(n, FULL);
            assert_eq!(machines(&m), 1);
            let mut total = 0;
            for node in &m.nodes {
                total += node.args.len();
                assert!(!matches!(node.op, Op::At(_)));
                if matches!(node.op, Op::Machine(_)) {
                    assert_eq!(node.args.len(), 3 * n)
                }
            }
            assert!(total <= 7 * n + 10);
        }
    }
}
