use crate::Result;
pub(crate) type Id = usize;

#[derive(Clone, Debug)]
pub(crate) struct Var {
    pub name: std::ops::Range<usize>,
    pub node: Id,
    pub lo: f64,
    pub hi: f64,
    pub real: bool,
}
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpCode {
    Sum,
    Prod,
    And,
    Or,
    Xor,
    Min,
    Max,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Neg,
    Abs,
    Sqrt,
    Cbrt,
    Pow,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sinh,
    Cosh,
    Tanh,
    Hypot,
    Log,
    Log10,
    Log2,
    Exp,
    Round,
    Ceil,
    Floor,
    Trunc,
    Sign,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Not,
    LogicAnd,
    LogicOr,
    Iif,
}

impl OpCode {
    pub(crate) fn from_name(s: &str) -> Option<Self> {
        Some(match s {
            "sum" => Self::Sum,
            "prod" => Self::Prod,
            "and" => Self::And,
            "or" => Self::Or,
            "xor" => Self::Xor,
            "min" => Self::Min,
            "max" => Self::Max,
            "+" => Self::Add,
            "-" | "sub" => Self::Sub,
            "*" => Self::Mul,
            "/" | "div" => Self::Div,
            "%" | "mod" => Self::Mod,
            "neg" => Self::Neg,
            "abs" => Self::Abs,
            "sqrt" => Self::Sqrt,
            "cbrt" => Self::Cbrt,
            "pow" => Self::Pow,
            "sin" => Self::Sin,
            "cos" => Self::Cos,
            "tan" => Self::Tan,
            "asin" => Self::Asin,
            "acos" => Self::Acos,
            "atan" => Self::Atan,
            "atan2" => Self::Atan2,
            "sinh" => Self::Sinh,
            "cosh" => Self::Cosh,
            "tanh" => Self::Tanh,
            "hypot" => Self::Hypot,
            "log" => Self::Log,
            "log10" => Self::Log10,
            "log2" => Self::Log2,
            "exp" => Self::Exp,
            "round" => Self::Round,
            "ceil" => Self::Ceil,
            "floor" => Self::Floor,
            "trunc" => Self::Trunc,
            "sign" => Self::Sign,
            "==" | "eq" => Self::Eq,
            "!=" | "neq" => Self::Ne,
            "<" | "lt" => Self::Lt,
            ">" | "gt" => Self::Gt,
            "<=" | "leq" => Self::Le,
            ">=" | "geq" => Self::Ge,
            "!" | "not" => Self::Not,
            "&&" => Self::LogicAnd,
            "||" => Self::LogicOr,
            "?" | "iif" => Self::Iif,
            _ => return None,
        })
    }

    #[inline]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Prod => "prod",
            Self::And => "and",
            Self::Or => "or",
            Self::Xor => "xor",
            Self::Min => "min",
            Self::Max => "max",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Mod => "%",
            Self::Neg => "neg",
            Self::Abs => "abs",
            Self::Sqrt => "sqrt",
            Self::Cbrt => "cbrt",
            Self::Pow => "pow",
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Asin => "asin",
            Self::Acos => "acos",
            Self::Atan => "atan",
            Self::Atan2 => "atan2",
            Self::Sinh => "sinh",
            Self::Cosh => "cosh",
            Self::Tanh => "tanh",
            Self::Hypot => "hypot",
            Self::Log => "log",
            Self::Log10 => "log10",
            Self::Log2 => "log2",
            Self::Exp => "exp",
            Self::Round => "round",
            Self::Ceil => "ceil",
            Self::Floor => "floor",
            Self::Trunc => "trunc",
            Self::Sign => "sign",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::Not => "!",
            Self::LogicAnd => "&&",
            Self::LogicOr => "||",
            Self::Iif => "?",
        }
    }
}

impl PartialEq<str> for OpCode {
    #[inline]
    fn eq(&self, rhs: &str) -> bool {
        self.as_str() == rhs
    }
}
impl PartialEq<&str> for OpCode {
    #[inline]
    fn eq(&self, rhs: &&str) -> bool {
        self.as_str() == *rhs
    }
}

#[derive(Debug)]
pub(crate) enum Op {
    Constant(f64),
    Decision,
    /// Compact 1-byte bytecode operator (zero heap String allocation, jump-table dispatch!).
    Call(OpCode),
    Dot(std::sync::Arc<Vec<f64>>),
    Step(std::sync::Arc<Vec<(usize, f64)>>),
    At(usize),
    // Hard constraint only. Arguments are n permutation slots followed by
    // n (start, end) pairs. Keeping all dependencies preserves trial rollback.
    Machine(usize),
    // Hard constraint only for partial lists. Arguments are [len_node, n slots, 2n (start, end) pairs].
    PartialMachine(usize),
    // Hard cumulative resource constraint: (capacity, weights[0..n]), args = [s0, e0, ..., s_{n-1}, e_{n-1}].
    Cumulative(f64, std::sync::Arc<Vec<f64>>),
    /// Native AllDifferent (`distinct(...)`): returns exact duplicate collision count (0.0 iff all distinct).
    AllDifferent,
    /// Native `disjoint(list_0, ..., list_{k-1})` over domain `0..n`: returns duplicate item count.
    /// args = [len_0, slots_0[0..n], len_1, slots_1[0..n], ...].
    ListDisjoint(usize, usize),
    /// Native `cover(list_0, ..., list_{k-1})` over domain `0..n`: returns uncovered item count.
    ListCover(usize, usize),
    // Compact lifted partial-list operators (O(1) graph nodes instead of O(n) unrolling):
    // args = [len_node, slots[0..n]].
    ListSumTable(usize, usize),
    ListArcSum(usize, usize),
    /// (list_idx, ear_tid, dep_tid, arc_tid, serv_tid) -> returns endTime[len - 1] (or NaN if len == 0).
    ListTwEnd(usize, usize, usize, usize, usize),
    /// (list_idx, ear_tid, dep_tid, arc_tid, serv_tid, late_tid) -> returns sum_{i=0..len-1} max(0, endTime[i] - late[seq[i]]).
    ListTwLate(usize, usize, usize, usize, usize, usize),
    /// (list_idx, dem_tid) -> returns max_{0 <= i < len} sum_{t=0..=i} dem[seq[t]] (0.0 if len == 0).
    ListMaxPrefixSum(usize, usize),
    // Compact partial-list membership: args = [len_node, needle_node, n slots].
    ListContains(usize),
    // Compact partial-list position: args = [len_node, needle_node, n slots] -> 0..len-1 or -1.0.
    ListIndexOf(usize),
    Table(usize),
    Piecewise(Vec<f64>, Vec<f64>),
}
#[derive(Debug)]
pub(crate) struct Node {
    pub op: Op,
    pub args: Vec<Id>,
}

#[inline]
pub(crate) fn calc_op(op: OpCode, mut v: impl Iterator<Item = f64> + Clone) -> f64 {
    let mut it = v.clone();
    let x = it.next().unwrap_or(0.);
    let y = it.next().unwrap_or(0.);
    let bit = |b: bool| if b { 1. } else { 0. };
    match op {
        OpCode::Sum => v.sum(),
        OpCode::Prod => v.product(),
        OpCode::And => bit(v.all(|x| x == 1.)),
        OpCode::Or => bit(v.any(|x| x == 1.)),
        OpCode::Xor => bit(v.filter(|&x| x == 1.).count() % 2 == 1),
        OpCode::Sin => x.sin(),
        OpCode::Cos => x.cos(),
        OpCode::Tan => x.tan(),
        OpCode::Asin => x.asin(),
        OpCode::Acos => x.acos(),
        OpCode::Atan => x.atan(),
        OpCode::Atan2 => x.atan2(y),
        OpCode::Sinh => x.sinh(),
        OpCode::Cosh => x.cosh(),
        OpCode::Tanh => x.tanh(),
        OpCode::Hypot => x.hypot(y),
        OpCode::Log => x.ln(),
        OpCode::Log10 => x.log10(),
        OpCode::Log2 => x.log2(),
        OpCode::Exp => x.exp(),
        OpCode::Round => x.round(),
        OpCode::Ceil => x.ceil(),
        OpCode::Floor => x.floor(),
        OpCode::Trunc => x.trunc(),
        OpCode::Sign => {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        }
        OpCode::Min => v.fold(f64::INFINITY, f64::min),
        OpCode::Max => v.fold(f64::NEG_INFINITY, f64::max),
        OpCode::Add => x + y,
        OpCode::Sub => x - y,
        OpCode::Mul => x * y,
        OpCode::Div => x / y,
        OpCode::Mod => x % y,
        OpCode::Neg => -x,
        OpCode::Abs => x.abs(),
        OpCode::Sqrt => x.sqrt(),
        OpCode::Cbrt => x.cbrt(),
        OpCode::Pow => x.powf(y),
        OpCode::Eq => bit(x == y),
        OpCode::Ne => bit(x != y),
        OpCode::Lt => bit(x < y),
        OpCode::Gt => bit(x > y),
        OpCode::Le => bit(x <= y),
        OpCode::Ge => bit(x >= y),
        OpCode::Not => bit(x == 0.),
        OpCode::LogicAnd => bit(x == 1. && y == 1.),
        OpCode::LogicOr => bit(x == 1. || y == 1.),
        OpCode::Iif => {
            if x == 1. {
                y
            } else {
                it.next().unwrap()
            }
        }
    }
}

pub(crate) fn calc(op: &str, v: impl Iterator<Item = f64> + Clone) -> f64 {
    calc_op(
        OpCode::from_name(op).unwrap_or_else(|| unreachable!("validated operator {op}")),
        v,
    )
}

impl Node {
    fn eval(&self, v: &[f64], m: &Model) -> Result<f64> {
        let x = match &self.op {
            Op::Constant(x) => *x,
            Op::Decision => unreachable!(),
            Op::Dot(weights) => self
                .args
                .iter()
                .zip(weights.iter())
                .map(|(&i, &w)| {
                    let p = v[i] * w;
                    if p.is_infinite() { f64::NAN } else { p }
                })
                .sum(),
            Op::Call(op) => {
                // Fast-path jump-table dispatch for hottest binary/unary ops (zero iterator overhead!).
                let op = *op;
                if op != OpCode::Iif {
                    if self.args.iter().any(|&i| v[i].is_nan()) {
                        return Ok(f64::NAN);
                    }
                    match op {
                        OpCode::Add => v[self.args[0]] + v[self.args[1]],
                        OpCode::Sub => v[self.args[0]] - v[self.args[1]],
                        OpCode::Mul => v[self.args[0]] * v[self.args[1]],
                        OpCode::Div => v[self.args[0]] / v[self.args[1]],
                        OpCode::Neg => -v[self.args[0]],
                        OpCode::Sum => self.args.iter().map(|&i| v[i]).sum(),
                        OpCode::Le => {
                            if v[self.args[0]] <= v[self.args[1]] {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        OpCode::Ge => {
                            if v[self.args[0]] >= v[self.args[1]] {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        OpCode::Eq => {
                            if v[self.args[0]] == v[self.args[1]] {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        _ => calc_op(op, self.args.iter().map(|&i| v[i])),
                    }
                } else {
                    let cond = v[self.args[0]];
                    if cond.is_nan() {
                        return Ok(f64::NAN);
                    }
                    if cond == 1.0 {
                        v[self.args[1]]
                    } else {
                        v[self.args[2]]
                    }
                }
            }
            Op::AllDifferent => {
                let mut vals: Vec<f64> = Vec::with_capacity(self.args.len());
                for &a in &self.args {
                    let x = v[a];
                    if !x.is_finite() {
                        return Ok(f64::NAN);
                    }
                    vals.push(x);
                }
                vals.sort_unstable_by(f64::total_cmp);
                let mut dups = 0usize;
                for w in vals.windows(2) {
                    if (w[1] - w[0]).abs() <= 1e-9 {
                        dups += 1;
                    }
                }
                dups as f64
            }
            Op::ListDisjoint(n, k) | Op::ListCover(n, k) => {
                let n = *n;
                let k = *k;
                let stride = 1 + n;
                let mut counts = vec![0u32; n];
                for r in 0..k {
                    let base = r * stride;
                    let len = v[self.args[base]];
                    if len.fract() != 0. || len < 0. || len > n as f64 {
                        return Ok(f64::NAN);
                    }
                    for &slot in &self.args[base + 1..base + 1 + len as usize] {
                        let c = v[slot];
                        if c.fract() != 0. || c < 0. || c >= n as f64 {
                            return Ok(f64::NAN);
                        }
                        counts[c as usize] += 1;
                    }
                }
                if matches!(self.op, Op::ListDisjoint(..)) {
                    counts.iter().map(|&c| c.saturating_sub(1) as f64).sum()
                } else {
                    counts.iter().filter(|&&c| c == 0).count() as f64
                }
            }
            Op::Piecewise(xs, ys) => {
                let z = v[self.args[0]];
                let k = xs.partition_point(|&x| x <= z);
                if k == 0 || z > xs[xs.len() - 1] {
                    return Ok(f64::NAN);
                }
                if xs[k - 1] == z {
                    ys[k - 1]
                } else {
                    let t = (z - xs[k - 1]) / (xs[k] - xs[k - 1]);
                    ys[k - 1] + t * (ys[k] - ys[k - 1])
                }
            }
            Op::Step(runs) => {
                let i = v[self.args[0]];
                if i < 0. || i.fract() != 0. {
                    return Ok(f64::NAN);
                }
                runs.get(runs.partition_point(|&(end, _)| end <= i as usize))
                    .map_or(f64::NAN, |&(_, x)| x)
            }
            Op::Table(id) => {
                let (width, cells) = &m.tables[*id];
                let r = v[self.args[0]];
                let c = self.args.get(1).map_or(0., |&i| v[i]);
                if r.fract() != 0.
                    || c.fract() != 0.
                    || r < 0.
                    || c < 0.
                    || c >= *width as f64
                    || r >= (cells.len() / width) as f64
                {
                    return Ok(f64::NAN);
                }
                cells[r as usize * width + c as usize]
            }
            Op::Machine(list) | Op::PartialMachine(list) => {
                let n = m.lists[*list].len();
                let (limit, rest) = if matches!(self.op, Op::PartialMachine(_)) {
                    let len = v[self.args[0]];
                    if len.fract() != 0. || len < 0. || len > n as f64 {
                        return Ok(f64::NAN);
                    }
                    (len as usize, &self.args[1..])
                } else {
                    (n, self.args.as_slice())
                };
                let (order, tasks) = rest.split_at(n);
                let mut loss = 0.;
                let mut last = None;
                for &slot in &order[..limit] {
                    let k = v[slot];
                    if k.fract() != 0. || k < 0. || k >= n as f64 {
                        return Ok(f64::NAN);
                    }
                    let k = k as usize * 2;
                    if let Some(end) = last {
                        let start = v[tasks[k]];
                        loss += if f64::is_finite(end) && start.is_finite() {
                            (end - start).max(0.)
                        } else {
                            1.
                        };
                    }
                    last = Some(v[tasks[k + 1]]);
                }
                loss
            }
            Op::Cumulative(cap, weights) => {
                let n = weights.len();
                let mut events: Vec<(f64, f64)> = Vec::with_capacity(2 * n);
                for (i, &w) in weights.iter().enumerate() {
                    let s = v[self.args[2 * i]];
                    let e = v[self.args[2 * i + 1]];
                    if !s.is_finite() || !e.is_finite() {
                        return Ok(f64::NAN);
                    }
                    if w > 0.0 && e > s {
                        events.push((s, w));
                        events.push((e, -w));
                    }
                }
                events.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                let mut load = 0.0f64;
                let mut loss = 0.0f64;
                let mut idx = 0;
                while idx < events.len() {
                    let t = events[idx].0;
                    while idx < events.len() && events[idx].0 == t {
                        load += events[idx].1;
                        idx += 1;
                    }
                    if idx < events.len() && load > *cap + 1e-9 {
                        loss += (load - *cap) * (events[idx].0 - t);
                    }
                }
                loss
            }
            Op::ListSumTable(list, tid) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                if len.fract() != 0. || len < 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let (_, cells) = &m.tables[*tid];
                let mut acc = 0.0;
                for &slot in &self.args[1..1 + len as usize] {
                    let c = v[slot];
                    if c.fract() != 0. || c < 0. || c >= cells.len() as f64 {
                        return Ok(f64::NAN);
                    }
                    acc += cells[c as usize];
                }
                acc
            }
            Op::ListArcSum(list, tid) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                if len.fract() != 0. || len < 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let k = len as usize;
                if k < 2 {
                    return Ok(0.0);
                }
                let (width, cells) = &m.tables[*tid];
                let mut acc = 0.0;
                let mut prev = v[self.args[1]];
                if prev.fract() != 0. || prev < 0. || prev >= *width as f64 {
                    return Ok(f64::NAN);
                }
                for &slot in &self.args[2..1 + k] {
                    let cur = v[slot];
                    if cur.fract() != 0. || cur < 0. || cur >= *width as f64 {
                        return Ok(f64::NAN);
                    }
                    acc += cells[prev as usize * width + cur as usize];
                    prev = cur;
                }
                acc
            }
            Op::ListTwEnd(list, ear_t, dep_t, arc_t, serv_t) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                if len.fract() != 0. || len <= 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let k = len as usize;
                let ear = &m.tables[*ear_t].1;
                let dep = &m.tables[*dep_t].1;
                let (width, arcs) = &m.tables[*arc_t];
                let serv = &m.tables[*serv_t].1;
                let mut prev_end = 0.0;
                let mut prev_c = 0usize;
                for (pos, &slot) in self.args[1..1 + k].iter().enumerate() {
                    let cf = v[slot];
                    if cf.fract() != 0. || cf < 0. || cf >= *width as f64 {
                        return Ok(f64::NAN);
                    }
                    let c = cf as usize;
                    let arr = if pos == 0 {
                        dep[c]
                    } else {
                        prev_end + arcs[prev_c * width + c]
                    };
                    prev_end = ear[c].max(arr) + serv[c];
                    prev_c = c;
                }
                prev_end
            }
            Op::ListTwLate(list, ear_t, dep_t, arc_t, serv_t, late_t) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                if len.fract() != 0. || len < 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let k = len as usize;
                if k == 0 {
                    return Ok(0.0);
                }
                let ear = &m.tables[*ear_t].1;
                let dep = &m.tables[*dep_t].1;
                let (width, arcs) = &m.tables[*arc_t];
                let serv = &m.tables[*serv_t].1;
                let late = &m.tables[*late_t].1;
                let mut prev_end = 0.0;
                let mut prev_c = 0usize;
                let mut total_late = 0.0;
                for (pos, &slot) in self.args[1..1 + k].iter().enumerate() {
                    let cf = v[slot];
                    if cf.fract() != 0. || cf < 0. || cf >= *width as f64 {
                        return Ok(f64::NAN);
                    }
                    let c = cf as usize;
                    let arr = if pos == 0 {
                        dep[c]
                    } else {
                        prev_end + arcs[prev_c * width + c]
                    };
                    prev_end = ear[c].max(arr) + serv[c];
                    total_late += (prev_end - late[c]).max(0.0);
                    prev_c = c;
                }
                total_late
            }
            Op::ListMaxPrefixSum(list, tid) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                if len.fract() != 0. || len < 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let (_, cells) = &m.tables[*tid];
                let mut acc = 0.0;
                let mut max_acc = 0.0f64;
                for &slot in &self.args[1..1 + len as usize] {
                    let c = v[slot];
                    if c.fract() != 0. || c < 0. || c >= cells.len() as f64 {
                        return Ok(f64::NAN);
                    }
                    acc += cells[c as usize];
                    if acc > max_acc {
                        max_acc = acc;
                    }
                }
                max_acc
            }
            Op::ListContains(list) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                let needle = v[self.args[1]];
                if !needle.is_finite() || len.fract() != 0. || len < 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let hit = self.args[2..2 + len as usize]
                    .iter()
                    .any(|&slot| v[slot] == needle);
                if hit { 1. } else { 0. }
            }
            Op::ListIndexOf(list) => {
                let n = m.lists[*list].len();
                let len = v[self.args[0]];
                let needle = v[self.args[1]];
                if !needle.is_finite() || len.fract() != 0. || len < 0. || len > n as f64 {
                    return Ok(f64::NAN);
                }
                let mut pos = -1.0;
                for (k, &slot) in self.args[2..2 + len as usize].iter().enumerate() {
                    if v[slot] == needle {
                        pos = k as f64;
                    }
                }
                pos
            }
            Op::At(len) => {
                let i = v[self.args[0]];
                if i.fract() != 0. || i < 0. || i >= *len as f64 {
                    return Ok(f64::NAN);
                }
                v[self.args[1 + i as usize]]
            }
        };
        // An inactive conditional branch can have an undefined value. Carry
        // that marker through ordinary operators, checking only selected roots.
        if x.is_infinite()
            && matches!(
                self.op,
                Op::Call(op) if !matches!(op, OpCode::Iif | OpCode::Min | OpCode::Max | OpCode::Sum)
            )
        {
            Ok(f64::NAN)
        } else {
            Ok(x)
        }
    }
}

/// A compiled, reusable HXM model. Search state is kept separately.
#[derive(Default, Debug)]
pub struct Model {
    pub(crate) nodes: Vec<Node>,
    pub(crate) vars: Vec<Var>,
    pub(crate) constraints: Vec<Id>,
    pub(crate) objectives: Vec<(Id, bool)>,
    pub(crate) lists: Vec<Vec<usize>>,
    pub(crate) tables: Vec<(usize, std::sync::Arc<Vec<f64>>)>,
    pub(crate) threshold: Option<f64>,
    pub(crate) initial: std::collections::BTreeMap<usize, f64>,
    pub(crate) hints: std::collections::BTreeMap<usize, Vec<usize>>,
    pub(crate) conflicts: Vec<(usize, usize)>,
    pub(crate) intervals: Vec<(Id, Id)>,
    pub(crate) lengths: Vec<Option<usize>>,
    pub(crate) routes: Vec<Vec<(usize, usize)>>,
    pub(crate) names: String,
    users: std::sync::OnceLock<Users>,
}
impl Model {
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn decision_count(&self) -> usize {
        self.vars.len()
    }
    pub(crate) fn push(&mut self, op: Op, args: Vec<Id>) -> Id {
        let i = self.nodes.len();
        self.users.take();
        self.nodes.push(Node { op, args });
        i
    }
    pub(crate) fn decision(&mut self, name: String, lo: f64, hi: f64, real: bool) -> Id {
        self.named_decision(format_args!("{name}"), lo, hi, real)
    }
    pub(crate) fn named_decision(
        &mut self,
        label: std::fmt::Arguments<'_>,
        lo: f64,
        hi: f64,
        real: bool,
    ) -> Id {
        use std::fmt::Write;
        let start = self.names.len();
        self.names.write_fmt(label).unwrap();
        let node = self.push(Op::Decision, vec![]);
        self.vars.push(Var {
            name: start..self.names.len(),
            node,
            lo,
            hi,
            real,
        });
        node
    }
    pub(crate) fn score(&self, v: &[f64]) -> Result<Vec<f64>> {
        // Only active roots determine validity. An undefined objective or
        // predicate makes this assignment infeasible, not the whole search.
        let mut violation = self
            .objectives
            .iter()
            .filter(|&&(i, _)| !v[i].is_finite())
            .count() as f64;
        for &i in &self.constraints {
            if !v[i].is_finite() {
                violation += 1.;
                continue;
            }
            let n = &self.nodes[i];
            violation += match &n.op {
                Op::Machine(_)
                | Op::PartialMachine(_)
                | Op::Cumulative(..)
                | Op::AllDifferent
                | Op::ListDisjoint(..)
                | Op::ListCover(..) => v[i],
                Op::Call(OpCode::Eq) => (v[n.args[0]] - v[n.args[1]]).abs(),
                Op::Call(OpCode::Le) => (v[n.args[0]] - v[n.args[1]]).max(0.),
                Op::Call(OpCode::Ge) => (v[n.args[1]] - v[n.args[0]]).max(0.),
                _ => {
                    if v[i] == 1. {
                        0.
                    } else {
                        1.
                    }
                }
            };
        }
        let mut s = vec![violation];
        s.extend(
            self.objectives
                .iter()
                .map(|&(i, max)| if max { -v[i] } else { v[i] }),
        );
        if violation > 0. && violation.is_finite() && s[1..].iter().any(|a| !a.is_finite()) {
            s[1..].fill(f64::MAX);
        }
        if s.iter().all(|x| x.is_finite()) {
            Ok(s)
        } else {
            Err("non-finite score (invalid index or arithmetic)".into())
        }
    }
    /// Expressions formed during output may refer to validated decisions.
    /// Only append values for nodes created after the original full pass.
    pub(crate) fn extend_values(&self, values: &mut Vec<f64>) -> Result<()> {
        for n in &self.nodes[values.len()..] {
            if matches!(n.op, Op::Decision) {
                return Err("decision created during output".into());
            }
            values.push(n.eval(values, self)?);
        }
        Ok(())
    }
    pub(crate) fn full(&self, x: &[f64]) -> Result<Vec<f64>> {
        if x.len() != self.vars.len() {
            return Err("invalid decision vector".into());
        }
        let mut seen = Vec::new();
        for list in &self.lists {
            seen.clear();
            seen.resize(list.len(), false);
            for &i in list {
                let j = x[i] as usize;
                if j >= list.len() || seen[j] {
                    return Err("invalid permutation".into());
                }
                seen[j] = true;
            }
        }
        for group in &self.routes {
            let n = self.lists[group[0].0].len();
            seen.clear();
            seen.resize(n, false);
            for &(l, c) in group {
                let len = x[c] as usize;
                if len > n {
                    return Err("invalid route length".into());
                }
                for &p in &self.lists[l][..len] {
                    let j = x[p] as usize;
                    if j >= n || seen[j] {
                        return Err("invalid route partition".into());
                    }
                    seen[j] = true;
                }
            }
            if !seen.iter().all(|&b| b) {
                return Err("unserved route customer".into());
            }
        }
        let mut v = vec![0.; self.nodes.len()];
        for (var, &a) in self.vars.iter().zip(x) {
            if !a.is_finite() || a < var.lo || a > var.hi || (!var.real && a.fract() != 0.) {
                return Err(format!(
                    "invalid decision {}",
                    &self.names[var.name.clone()]
                ));
            }
            v[var.node] = a
        }
        for (i, n) in self.nodes.iter().enumerate() {
            if !matches!(n.op, Op::Decision) {
                v[i] = n.eval(&v, self)?
            }
        }
        Ok(v)
    }
    pub(crate) fn eval_node(&self, id: Id, v: &[f64]) -> Result<f64> {
        self.nodes[id].eval(v, self)
    }
    /// Zero-allocation forward evaluation for pure scalar models (`lists` & `routes` empty).
    pub(crate) fn eval_into_scalar(&self, x: &[f64], v: &mut [f64]) -> Result<()> {
        for (var, &a) in self.vars.iter().zip(x) {
            v[var.node] = a;
        }
        for (i, n) in self.nodes.iter().enumerate() {
            if !matches!(n.op, Op::Decision) {
                v[i] = n.eval(v, self)?;
            }
        }
        Ok(())
    }
}

// Sparse transpose + O(1) abelian consumer edges. Only incremental search
// needs reverse edges. Prefix sums are end offsets, then cursors while filling.
#[derive(Clone, Debug)]
struct SumConsumer {
    node: Id,
    weight: i128,
    abs_weight: i128,
    mult: u32,
}

#[derive(Debug)]
struct Users {
    offsets: Vec<usize>,
    edges: Vec<Id>,
    // For nodes that are integer-weighted n-ary sums/dots (args.len() >= 4),
    // store their slot in State's O(1) exact integer accumulator arrays.
    sum_slot: Vec<u32>,
    sum_count: usize,
    // Reverse edges specifically to O(1)-tracked sum/dot consumers, with
    // multiplicities already merged per (arg, consumer).
    sum_offsets: Vec<usize>,
    sum_edges: Vec<SumConsumer>,
    // Constraint index per node (u32::MAX if not a constraint root).
    constraint_slot: Vec<u32>,
    // Nodes that are also constraints (handles duplicate constraint entries safely).
    has_dup_constraints: bool,
}

const NO_SLOT: u32 = u32::MAX;
const EXACT_INT_LIMIT: f64 = 1e14;
const EXACT_SUM_LIMIT: i128 = 1i128 << 52;

#[inline]
fn exact_i128(x: f64) -> Option<i128> {
    if x.is_finite() && x.fract() == 0. && x.abs() <= EXACT_INT_LIMIT {
        Some(x as i128)
    } else {
        None
    }
}

impl Users {
    fn build(model: &Model) -> Self {
        let nodes = &model.nodes;
        let n = nodes.len();
        let mut offsets = vec![0; n + 1];
        for node in nodes {
            for &i in &node.args {
                offsets[i] += 1;
            }
        }
        let mut size = 0;
        for x in &mut offsets {
            size += *x;
            *x = size;
        }
        let mut edges = vec![0; size];
        for (id, node) in nodes.iter().enumerate().rev() {
            for &i in &node.args {
                offsets[i] -= 1;
                edges[offsets[i]] = id;
            }
        }

        // Identify O(1) exact-integer sum/dot nodes (len >= 4).
        let mut sum_slot = vec![NO_SLOT; n];
        let mut sum_count = 0usize;
        let mut sum_offsets = vec![0usize; n + 1];
        let mut raw_pairs: Vec<(Id, SumConsumer)> = Vec::new();
        for (id, node) in nodes.iter().enumerate() {
            if node.args.len() < 4 {
                continue;
            }
            let eligible = match &node.op {
                Op::Call(OpCode::Sum) => true,
                Op::Dot(w) => w.iter().all(|&x| exact_i128(x).is_some()),
                _ => false,
            };
            if !eligible {
                continue;
            }
            sum_slot[id] = sum_count as u32;
            sum_count += 1;
            // Merge duplicate args to the same consumer so each (arg, consumer)
            // edge carries the exact net integer weight.
            let mut local: Vec<(Id, i128)> = Vec::with_capacity(node.args.len());
            match &node.op {
                Op::Call(_) => {
                    for &arg in &node.args {
                        local.push((arg, 1));
                    }
                }
                Op::Dot(weights) => {
                    for (&arg, &w) in node.args.iter().zip(weights.iter()) {
                        local.push((arg, w as i128));
                    }
                }
                _ => unreachable!(),
            }
            local.sort_unstable_by_key(|&(a, _)| a);
            let mut k = 0;
            while k < local.len() {
                let arg = local[k].0;
                let mut w = 0i128;
                let mut aw = 0i128;
                let mut mult = 0u32;
                while k < local.len() && local[k].0 == arg {
                    w = w.saturating_add(local[k].1);
                    aw = aw.saturating_add(local[k].1.abs());
                    mult += 1;
                    k += 1;
                }
                sum_offsets[arg] += 1;
                raw_pairs.push((
                    arg,
                    SumConsumer {
                        node: id,
                        weight: w,
                        abs_weight: aw,
                        mult,
                    },
                ));
            }
        }
        let mut ssize = 0;
        for x in &mut sum_offsets {
            ssize += *x;
            *x = ssize;
        }
        let mut sum_edges = vec![
            SumConsumer {
                node: 0,
                weight: 0,
                abs_weight: 0,
                mult: 0,
            };
            ssize
        ];
        for (arg, consumer) in raw_pairs.into_iter().rev() {
            sum_offsets[arg] -= 1;
            sum_edges[sum_offsets[arg]] = consumer;
        }

        let mut constraint_slot = vec![NO_SLOT; n];
        let mut has_dup_constraints = false;
        for (ci, &cid) in model.constraints.iter().enumerate() {
            if constraint_slot[cid] != NO_SLOT {
                has_dup_constraints = true;
            } else {
                constraint_slot[cid] = ci as u32;
            }
        }

        Self {
            offsets,
            edges,
            sum_slot,
            sum_count,
            sum_offsets,
            sum_edges,
            constraint_slot,
            has_dup_constraints,
        }
    }
    #[inline]
    fn successors(&self, i: Id) -> &[Id] {
        &self.edges[self.offsets[i]..self.offsets[i + 1]]
    }
    #[inline]
    fn sum_consumers(&self, i: Id) -> &[SumConsumer] {
        &self.sum_edges[self.sum_offsets[i]..self.sum_offsets[i + 1]]
    }
}

/// 2-level hierarchical bitset queue for topological Id order (O(1) push/pop, zero heap).
struct DirtyQueue {
    bits: Vec<u64>,
    top: Vec<u64>,
    cursor: usize,
}
impl DirtyQueue {
    fn new(n: usize) -> Self {
        let words = n.div_ceil(64);
        let top_words = words.div_ceil(64);
        Self {
            bits: vec![0; words],
            top: vec![0; top_words],
            cursor: usize::MAX,
        }
    }
    #[inline]
    fn push(&mut self, id: Id) {
        let w = id >> 6;
        let mask = 1u64 << (id & 63);
        if (self.bits[w] & mask) == 0 {
            self.bits[w] |= mask;
            self.top[w >> 6] |= 1u64 << (w & 63);
            let t = w >> 6;
            if t < self.cursor {
                self.cursor = t;
            }
        }
    }
    #[inline]
    fn pop(&mut self) -> Option<Id> {
        let mut t = self.cursor;
        let len = self.top.len();
        while t < len {
            let tw = self.top[t];
            if tw != 0 {
                let tz = tw.trailing_zeros() as usize;
                let w = (t << 6) + tz;
                let bw = self.bits[w];
                let bz = bw.trailing_zeros() as usize;
                let next_bw = bw & (bw - 1);
                self.bits[w] = next_bw;
                if next_bw == 0 {
                    self.top[t] = tw & (tw - 1);
                }
                self.cursor = t;
                return Some((w << 6) + bz);
            }
            t += 1;
        }
        self.cursor = usize::MAX;
        None
    }
}

#[derive(Clone, Copy)]
struct SumState {
    acc: i128,
    abs_acc: i128,
    non_exact: u32,
}

/// Transactional forward propagation. Edits are always in decision coordinates.
pub(crate) struct State<'a> {
    model: &'a Model,
    users: &'a Users,
    pub values: Vec<f64>,
    pending: DirtyQueue,
    journal: Vec<(Id, f64)>,
    sums: Vec<SumState>,
    sum_journal: Vec<(u32, SumState)>,
    sum_touched: Vec<bool>,
    // Per-constraint cached violations (updated incrementally on pop).
    c_viol: Vec<f64>,
    c_journal: Vec<(u32, f64)>,
    c_touched: Vec<bool>,
    exact_viol: i128,
    exact_viol_nonexact: u32,
    saved_exact_viol: (i128, u32),
    pub visits: u64,
}

impl Model {
    #[inline]
    fn constraint_violation(&self, cid: Id, v: &[f64]) -> f64 {
        if !v[cid].is_finite() {
            return 1.;
        }
        let n = &self.nodes[cid];
        match &n.op {
            Op::Machine(_)
            | Op::PartialMachine(_)
            | Op::Cumulative(..)
            | Op::AllDifferent
            | Op::ListDisjoint(..)
            | Op::ListCover(..) => v[cid],
            Op::Call(OpCode::Eq) => (v[n.args[0]] - v[n.args[1]]).abs(),
            Op::Call(OpCode::Le) => (v[n.args[0]] - v[n.args[1]]).max(0.),
            Op::Call(OpCode::Ge) => (v[n.args[1]] - v[n.args[0]]).max(0.),
            _ => {
                if v[cid] == 1. {
                    0.
                } else {
                    1.
                }
            }
        }
    }
}

impl<'a> State<'a> {
    pub fn new(model: &'a Model, x: &[f64]) -> Result<Self> {
        let users = model.users.get_or_init(|| Users::build(model));
        let values = model.full(x)?;
        let mut sums = vec![
            SumState {
                acc: 0,
                abs_acc: 0,
                non_exact: 0,
            };
            users.sum_count
        ];
        for (id, &slot) in users.sum_slot.iter().enumerate() {
            if slot == NO_SLOT {
                continue;
            }
            let st = &mut sums[slot as usize];
            let node = &model.nodes[id];
            match &node.op {
                Op::Call(_) => {
                    for &arg in &node.args {
                        if let Some(a) = exact_i128(values[arg]) {
                            st.acc = st.acc.saturating_add(a);
                            st.abs_acc = st.abs_acc.saturating_add(a.abs());
                        } else {
                            st.non_exact += 1;
                        }
                    }
                }
                Op::Dot(weights) => {
                    for (&arg, &w) in node.args.iter().zip(weights.iter()) {
                        let wi = w as i128;
                        if let Some(a) = exact_i128(values[arg]) {
                            let p = a.saturating_mul(wi);
                            st.acc = st.acc.saturating_add(p);
                            st.abs_acc = st.abs_acc.saturating_add(p.abs());
                        } else {
                            st.non_exact += 1;
                        }
                    }
                }
                _ => unreachable!(),
            }
        }
        let mut c_viol = Vec::with_capacity(model.constraints.len());
        let mut exact_viol = 0i128;
        let mut exact_viol_nonexact = 0u32;
        for &cid in &model.constraints {
            let cv = model.constraint_violation(cid, &values);
            c_viol.push(cv);
            if let Some(iv) = exact_i128(cv) {
                exact_viol = exact_viol.saturating_add(iv);
            } else {
                exact_viol_nonexact += 1;
            }
        }
        Ok(Self {
            model,
            users,
            values,
            pending: DirtyQueue::new(model.nodes.len()),
            journal: vec![],
            sums,
            sum_journal: vec![],
            sum_touched: vec![false; users.sum_count],
            c_viol,
            c_journal: vec![],
            c_touched: vec![false; model.constraints.len()],
            exact_viol,
            exact_viol_nonexact,
            saved_exact_viol: (exact_viol, exact_viol_nonexact),
            visits: 0,
        })
    }
    #[inline]
    fn write(&mut self, i: Id, x: f64) {
        let old = self.values[i];
        if old.to_bits() == x.to_bits() {
            return;
        }
        self.journal.push((i, old));
        self.values[i] = x;

        // O(1) incremental delta propagation to integer-exact sum/dot consumers.
        let sum_consumers = self.users.sum_consumers(i);
        if !sum_consumers.is_empty() {
            let old_int = exact_i128(old);
            let new_int = exact_i128(x);
            for c in sum_consumers {
                let slot = self.users.sum_slot[c.node];
                let idx = slot as usize;
                if !self.sum_touched[idx] {
                    self.sum_touched[idx] = true;
                    self.sum_journal.push((slot, self.sums[idx]));
                }
                let st = &mut self.sums[idx];
                match (old_int, new_int) {
                    (Some(a), Some(b)) => {
                        let old_p = a.saturating_mul(c.weight);
                        let new_p = b.saturating_mul(c.weight);
                        let old_ap = a.abs().saturating_mul(c.abs_weight);
                        let new_ap = b.abs().saturating_mul(c.abs_weight);
                        st.acc = st.acc.saturating_add(new_p.saturating_sub(old_p));
                        st.abs_acc = st.abs_acc.saturating_add(new_ap.saturating_sub(old_ap));
                    }
                    (Some(a), None) => {
                        let old_p = a.saturating_mul(c.weight);
                        let old_ap = a.abs().saturating_mul(c.abs_weight);
                        st.acc = st.acc.saturating_sub(old_p);
                        st.abs_acc = st.abs_acc.saturating_sub(old_ap);
                        st.non_exact += c.mult;
                    }
                    (None, Some(b)) => {
                        let new_p = b.saturating_mul(c.weight);
                        let new_ap = b.abs().saturating_mul(c.abs_weight);
                        st.acc = st.acc.saturating_add(new_p);
                        st.abs_acc = st.abs_acc.saturating_add(new_ap);
                        st.non_exact -= c.mult;
                    }
                    (None, None) => {}
                }
            }
        }

        for &u in self.users.successors(i) {
            self.pending.push(u);
        }
    }
    #[inline]
    fn update_constraint(&mut self, cid: Id) {
        if self.users.has_dup_constraints {
            return;
        }
        let slot = self.users.constraint_slot[cid];
        if slot == NO_SLOT {
            return;
        }
        let idx = slot as usize;
        let old = self.c_viol[idx];
        let new = self.model.constraint_violation(cid, &self.values);
        if old.to_bits() == new.to_bits() {
            return;
        }
        if !self.c_touched[idx] {
            self.c_touched[idx] = true;
            self.c_journal.push((slot, old));
        }
        self.c_viol[idx] = new;
        match (exact_i128(old), exact_i128(new)) {
            (Some(a), Some(b)) => {
                self.exact_viol = self.exact_viol.saturating_add(b - a);
            }
            (Some(a), None) => {
                self.exact_viol = self.exact_viol.saturating_sub(a);
                self.exact_viol_nonexact += 1;
            }
            (None, Some(b)) => {
                self.exact_viol = self.exact_viol.saturating_add(b);
                self.exact_viol_nonexact -= 1;
            }
            (None, None) => {}
        }
    }
    fn fast_score(&self) -> Result<Vec<f64>> {
        if self.users.has_dup_constraints
            || self.exact_viol_nonexact > 0
            || self.exact_viol > EXACT_SUM_LIMIT
        {
            return self.model.score(&self.values);
        }
        let mut violation = self
            .model
            .objectives
            .iter()
            .filter(|&&(i, _)| !self.values[i].is_finite())
            .count() as f64;
        violation += self.exact_viol as f64;
        let mut s = Vec::with_capacity(1 + self.model.objectives.len());
        s.push(violation);
        s.extend(
            self.model
                .objectives
                .iter()
                .map(|&(i, max)| if max { -self.values[i] } else { self.values[i] }),
        );
        if violation > 0. && violation.is_finite() && s[1..].iter().any(|a| !a.is_finite()) {
            s[1..].fill(f64::MAX);
        }
        if s.iter().all(|x| x.is_finite()) {
            Ok(s)
        } else {
            Err("non-finite score (invalid index or arithmetic)".into())
        }
    }
    pub fn trial(&mut self, edits: &[(usize, f64)]) -> Result<Vec<f64>> {
        self.saved_exact_viol = (self.exact_viol, self.exact_viol_nonexact);
        for &(k, x) in edits {
            let node = self.model.vars[k].node;
            self.write(node, x);
            self.update_constraint(node);
        }
        while let Some(i) = self.pending.pop() {
            self.visits += 1;
            let slot = self.users.sum_slot[i];
            let next = if slot != NO_SLOT {
                let st = self.sums[slot as usize];
                if st.non_exact == 0 && st.abs_acc <= EXACT_SUM_LIMIT {
                    st.acc as f64
                } else {
                    self.model.nodes[i].eval(&self.values, self.model)?
                }
            } else {
                self.model.nodes[i].eval(&self.values, self.model)?
            };
            self.write(i, next);
            self.update_constraint(i);
        }
        self.fast_score()
    }
    pub fn finish(&mut self, accept: bool) {
        if !accept {
            for &(i, a) in self.journal.iter().rev() {
                self.values[i] = a
            }
            for &(slot, st) in &self.sum_journal {
                self.sums[slot as usize] = st;
            }
            for &(slot, cv) in &self.c_journal {
                self.c_viol[slot as usize] = cv;
            }
            (self.exact_viol, self.exact_viol_nonexact) = self.saved_exact_viol;
        }
        for &(slot, _) in &self.sum_journal {
            self.sum_touched[slot as usize] = false;
        }
        for &(slot, _) in &self.c_journal {
            self.c_touched[slot as usize] = false;
        }
        self.journal.clear();
        self.sum_journal.clear();
        self.c_journal.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rng, hxm};

    #[test]
    fn cached_trials_and_rollbacks_match_fresh_pass() {
        let src = "function model(){
            x[i in 0...8] <- bool();
            y <- sum(x[0],x[1],x[1],x[2]);
            z <- sum[i in 3..7](x[i]);
            d = {{2,3},{4,1}};
            constraint y<=2; constraint z>=2;
            minimize max(y,z) + (x[0] ? pow(y,2) : z) + d[x[2]][x[7]];
        }";
        let (m, _) = hxm::compile(src, &Default::default(), None).unwrap();
        let mut x = vec![0.; 8];
        let mut state = State::new(&m, &x).unwrap();
        let mut rng = Rng(79);
        for _ in 0..2000 {
            let mut trial = x.clone();
            let mut edits = vec![];
            for _ in 0..1 + rng.index(4) {
                let i = rng.index(8);
                trial[i] = 1. - trial[i];
                edits.push((i, trial[i]))
            }
            let score = state.trial(&edits).unwrap();
            let fresh = m.full(&trial).unwrap();
            assert_eq!(state.values, fresh);
            assert_eq!(score, m.score(&fresh).unwrap());
            let accept = rng.index(2) == 1;
            state.finish(accept);
            if accept {
                x = trial
            }
            assert_eq!(state.values, m.full(&x).unwrap());
        }
        assert!(state.visits < 2000 * m.nodes.len() as u64);
    }
}
