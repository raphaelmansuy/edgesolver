//! HXM source interpreter and lowering to a reusable numeric graph.
mod dense;
mod expressions;
mod machine;
mod parser;
mod runtime;
mod sequence;
use crate::{
    Model, Options, Result, Solution,
    model::{Id, Op, OpCode, calc},
};
use parser::{Action, Bind, Expr, Kind, Program, Stmt};
use sequence::Sequence;
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Val {
    Num(f64),
    Ref(Id),
    Text(usize),
    Seq(usize),
    Map(usize),
    Lambda(usize),
    Nil,
    Reader,
    Writer,
    Io,
    Math,
    Json,
    Initial(usize),
    Set(usize),
    List(usize),
    Interval(Id, Id),
    Optional(Id, Id, Id),
    TwScan(usize),
    PrefixScan(usize, usize),
    DynList(usize, Id),
}
impl Val {
    fn number(self) -> Result<f64> {
        if let Self::Num(n) = self {
            Ok(n)
        } else {
            Err("expected constant number".into())
        }
    }
    fn int(self) -> Result<i64> {
        let n = self.number()?;
        if n.fract() != 0. || n.abs() > 9_007_199_254_740_991. {
            return Err("expected exactly representable integer".into());
        }
        Ok(n as i64)
    }
    fn truth(self) -> Result<bool> {
        match self.number()? {
            0. => Ok(false),
            1. => Ok(true),
            _ => Err("expected Boolean".into()),
        }
    }
    fn node(self, m: &mut Model) -> Result<Id> {
        match self {
            Self::Num(n) => Ok(m.push(Op::Constant(n), vec![])),
            Self::Ref(i) => Ok(i),
            _ => Err("expected a scalar model expression".into()),
        }
    }
}
#[derive(Debug, Copy, Clone, Default, PartialEq)]
enum Flow {
    #[default]
    Next,
    Return(Val),
    Break,
    Continue,
}

#[derive(Default)]
struct Compiler<'a> {
    m: Model,
    env: HashMap<String, Val>,
    dense: HashMap<String, dense::Dense>,
    dims: HashMap<String, usize>,
    data: Option<&'a str>,
    locals: Vec<HashMap<String, Val>>,
    sets: Vec<Vec<Val>>,
    lists: Vec<Vec<Val>>,
    lengths: Vec<Val>,
    list_read: Vec<bool>,
    found: HashMap<Id, usize>,
    texts: Vec<String>,
    sequences: Vec<Sequence>,
    maps: Vec<Vec<(String, Val)>>,
    lambdas: Vec<(Vec<String>, std::rc::Rc<Expr>)>,
    rng_state: u64,
    // Only immutable, solved collections are memoized.
    solved_collections: HashMap<(bool, usize), Val>,
    values: Vec<f64>,
    phase: &'static str,
    expanded: usize,
    expansion_limit: usize,
    program: std::rc::Rc<Program>,
    flow: Flow,
    depth: usize,
    file: Option<String>,
    writer_closed: bool,
    console: String,
    line: String,
    tables: HashMap<String, usize>,
    tw_scans: Vec<(usize, usize, usize, usize, usize)>,
}
/// A compiled script including its output phase and in-memory streams.
pub struct Script<'a> {
    c: Compiler<'a>,
    pub options: Options,
    single_vector: bool,
}
pub struct Output {
    pub file: Option<String>,
    pub console: String,
}
impl<'a> Script<'a> {
    pub fn model(&self) -> &Model {
        &self.c.m
    }
    /// Rebuild the graph before exposing expression values to the script.
    pub fn output(mut self, solution: &Solution) -> Result<Output> {
        let c = &mut self.c;
        let x =
            c.m.vars
                .iter()
                .map(|v| {
                    solution
                        .decisions
                        .get(&c.m.names[v.name.clone()])
                        .copied()
                        .ok_or_else(|| format!("missing {}", &c.m.names[v.name.clone()]))
                })
                .collect::<Result<Vec<_>>>()?;
        c.values = c.m.full(&x)?;
        if c.m.score(&c.values)?[0] != 0. {
            return Err("output requires feasible decisions".into());
        }
        self.render()
    }
    /// Solve, check and render in a single ownership chain. A caller-supplied
    /// solution must instead pass the independent checks in output().
    pub fn execute(self, options: &Options) -> Result<Execution> {
        self.solve(options)?.finish()
    }

    /// Retain the verified assignment until output is needed.
    pub fn solve(self, options: &Options) -> Result<Solved<'a>> {
        let verified = crate::search::solve_verified(&self.c.m, options)?;
        Ok(Solved {
            script: self,
            verified,
        })
    }
    fn render(&mut self) -> Result<Output> {
        let c = &mut self.c;
        c.phase = "output";
        if c.program.contains_key("output") {
            c.invoke("output", vec![])?;
        }
        Ok(Output {
            file: c.file.take(),
            console: std::mem::take(&mut c.console),
        })
    }
}

/// The assignment and the model it was checked against stay together.
/// Inspection is read-only until the script consumes its output phase.
pub struct Solved<'a> {
    script: Script<'a>,
    verified: crate::search::Verified,
}
impl Solved<'_> {
    /// Decision values follow declaration order.
    pub fn solution(&self) -> &Solution<Vec<f64>> {
        &self.verified.solution
    }

    pub fn finish(self) -> Result<Execution> {
        let Self {
            mut script,
            verified,
        } = self;
        script.c.values = verified.values;
        // Expose verified solution metadata to output() scripts!
        let st_txt = script.c.text(format!("{:?}", verified.solution.status));
        script.c.env.insert("hxSolutionStatus".into(), st_txt);
        script.c.env.insert(
            "hxSolutionViolation".into(),
            Val::Num(verified.solution.violation),
        );
        if let Some(lb) = verified.solution.lower_bound {
            script
                .c
                .env
                .insert("hxObjectiveBound".into(), Val::Num(lb as f64));
        }
        let output = if matches!(
            verified.solution.status,
            crate::Status::Feasible | crate::Status::Optimal
        ) {
            Some(script.render()?)
        } else {
            None
        };
        let m = script.c.m;
        let solution = verified.solution.map_decisions(|values| Decisions {
            contiguous: script.single_vector,
            labels: m.names,
            vars: m.vars,
            values,
        });
        Ok(Execution { solution, output })
    }
}

/// Complete report plus optional script output. Infeasible runs skip output().
pub struct Execution {
    pub solution: Solution<Decisions>,
    pub output: Option<Output>,
}

/// Dense assignment with names stored in one string. JSON retains the
/// lexicographic key order of the map returned by solve().
#[derive(Debug)]
pub struct Decisions {
    contiguous: bool,
    labels: String,
    vars: Vec<crate::model::Var>,
    values: Vec<f64>,
}
impl Decisions {
    /// Entries in model declaration order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, f64)> {
        self.vars
            .iter()
            .zip(&self.values)
            .map(|(v, &x)| (&self.labels[v.name.clone()], x))
    }
}
impl serde::Serialize for Decisions {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        // In "x[12]" the closing bracket sorts AFTER all decimal digits.
        // A postorder traversal gives BTreeMap order without sorting or keys.
        if self.contiguous {
            use serde::ser::SerializeMap;
            let n = self.vars.len();
            let mut map = s.serialize_map(Some(n))?;
            let mut k = 0;
            for _ in 0..n {
                map.serialize_entry(&self.labels[self.vars[k].name.clone()], &self.values[k])?;
                if k % 10 == 9 || k + 1 >= n {
                    k /= 10;
                } else {
                    k += 1;
                    while k * 10 < n {
                        k *= 10
                    }
                }
            }
            return map.end();
        }
        let mut entries: Vec<_> = self.iter().collect();
        entries.sort_unstable_by_key(|&(key, _)| key);
        s.collect_map(entries)
    }
}

/// The caller owns all paths. The interpreter reads only data supplied here
/// and writes to an in-memory buffer for the requested solution stream.
pub fn prepare<'a>(
    src: &str,
    globals: &BTreeMap<String, f64>,
    strings: &BTreeMap<String, String>,
    data: Option<&'a str>,
) -> Result<Script<'a>> {
    Template::parse(src)?.bind(globals, strings, data)
}

/// Default cumulative loop-visit budget for all phases of an HXM script.
pub const DEFAULT_EXPANSION_LIMIT: usize = 2_000_000;

/// Parsed HXM for repeated, independent data bindings on the current thread.
/// Only syntax is shared. No inputs, solutions or mutable globals are retained.
#[derive(Clone)]
pub struct Template(std::rc::Rc<Program>);
impl Template {
    pub fn parse(src: &str) -> Result<Self> {
        Ok(Self(std::rc::Rc::new(parser::parse(src)?)))
    }
    pub fn bind<'a>(
        &self,
        globals: &BTreeMap<String, f64>,
        strings: &BTreeMap<String, String>,
        data: Option<&'a str>,
    ) -> Result<Script<'a>> {
        self.bind_with_limit(globals, strings, data, DEFAULT_EXPANSION_LIMIT)
    }
    /// Set a per-binding visit budget for trusted large inputs. This does
    /// not relax individual collection bounds or allocate the budget up front.
    pub fn bind_with_limit<'a>(
        &self,
        globals: &BTreeMap<String, f64>,
        strings: &BTreeMap<String, String>,
        data: Option<&'a str>,
        expansion_limit: usize,
    ) -> Result<Script<'a>> {
        let mut c = Compiler {
            expansion_limit,
            program: self.0.clone(),
            data,
            rng_state: 0x9e3779b97f4a7c15,
            ..Default::default()
        };
        c.env.insert("math".into(), Val::Math);
        c.env.insert("json".into(), Val::Json);
        for (key, &v) in globals {
            if key.starts_with("hx")
                && !matches!(
                    key.as_str(),
                    "hxNbThreads"
                        | "hxTimeLimit"
                        | "hxIterationLimit"
                        | "hxSeed"
                        | "hxObjectiveThreshold"
                )
            {
                return Err(format!("unsupported parameter {key}"));
            }
            if !v.is_finite() {
                return Err(format!("invalid global {key}"));
            }
            c.env.insert(key.clone(), Val::Num(v));
        }
        for (key, s) in strings {
            let v = c.text(s.clone());
            c.env.insert(key.clone(), v);
        }
        if c.data.is_some() && !c.env.contains_key("inFileName") {
            let v = c.text("<input>".into());
            c.env.insert("inFileName".into(), v);
        }
        for phase in ["input", "model", "param"] {
            c.phase = phase;
            if c.program.contains_key(phase) {
                c.invoke(phase, vec![])?;
            }
        }
        for i in 0..c.lists.len() {
            c.list_length(i);
        }
        if let Some(v) = c.get("hxObjectiveThreshold") {
            if c.m.objectives.len() != 1 {
                return Err("1:1: threshold needs one objective".into());
            }
            c.m.threshold = Some(v.number()?);
        }
        // Consecutive elements of a single Boolean declaration are unique by construction.
        let single_vector = c
            .dense
            .values()
            .any(|array| matches!(array,dense::Dense::Bits{len,..} if *len==c.m.vars.len()));
        if !single_vector {
            let mut names = std::collections::HashSet::with_capacity(c.m.vars.len());
            for v in &c.m.vars {
                let label = &c.m.names[v.name.clone()];
                if !names.insert(label) {
                    return Err(format!("1:1: duplicate decision {label}"));
                }
            }
        }
        for (k, hint) in &c.m.hints {
            let i = c.m.lists.iter().position(|l| l[0] == *k).unwrap();
            let list = &c.m.lists[i];
            if let Some(v) = c.m.lengths[i] {
                if !c.m.routes.is_empty() {
                    return Err("1:1: route warm starts unsupported".into());
                }
                c.m.initial.insert(v, list.len() as f64);
            }
            if hint.len() != list.len() {
                return Err("1:1: provide a full permutation as a warm start".into());
            }
        }
        let mut opts = Options::default();
        for name in ["hxSeed", "hxIterationLimit", "hxNbThreads", "hxTimeLimit"] {
            let Some(&v) = c.env.get(name) else { continue };
            let n = v
                .int()
                .ok()
                .and_then(|n| u64::try_from(n).ok())
                .ok_or_else(|| format!("1:1: invalid {name}"))?;
            match name {
                "hxSeed" => opts.seed = n,
                "hxNbThreads" => {
                    opts.threads = usize::try_from(n).map_err(|_| "invalid thread count")?
                }
                "hxTimeLimit" => opts.time_limit = Some(Duration::from_secs(n)),
                _ => opts.iterations = n,
            }
        }
        // A timed job shop can exhaust the generic probe default in a few
        // milliseconds, before the first repair or proof phase. Preserve
        // explicit work caps and fixed-work reproducibility.
        if globals.contains_key("hxTimeLimit")
            && !c.env.contains_key("hxIterationLimit")
            && !c.m.intervals.is_empty()
            && !c.m.lists.is_empty()
            && c.m.routes.is_empty()
        {
            opts.iterations = opts
                .time_limit
                .map_or(0, |t| t.as_secs())
                .saturating_mul(5_000_000)
                .max(opts.iterations);
        }
        Ok(Script {
            c,
            options: opts,
            single_vector,
        })
    }
}
pub fn compile(
    src: &str,
    globals: &BTreeMap<String, f64>,
    data: Option<&str>,
) -> Result<(Model, Options)> {
    let s = prepare(src, globals, &BTreeMap::new(), data)?;
    Ok((s.c.m, s.options))
}
impl Compiler<'_> {
    fn initial(&mut self, node: Id, x: f64) -> Result<()> {
        let i = self
            .m
            .vars
            .binary_search_by_key(&node, |v| v.node)
            .map_err(|_| "expected decision")?;
        let v = &self.m.vars[i];
        if !x.is_finite() || x < v.lo || x > v.hi || (!v.real && x.fract() != 0.) {
            return Err("initial value outside domain".into());
        }
        self.m.initial.insert(i, x);
        Ok(())
    }
    fn simple(e: &Expr) -> bool {
        matches!(e.1, Kind::Number(_)) || matches!(&e.1,Kind::Name(ix) if ix.is_empty())
    }
    fn list_length(&mut self, i: usize) -> Val {
        if !self.list_read[i] {
            self.list_read[i] = true;
            let key = self.m.names[self.m.vars[self.m.lists[i][0]].name.clone()]
                .strip_suffix("[0]")
                .unwrap()
                .to_owned();
            self.m.lengths[i] = Some(self.m.vars.len());
            self.lengths[i] = Val::Ref(self.m.decision(
                format!("count({key})"),
                0.,
                self.lists[i].len() as f64,
                false,
            ));
        }
        self.lengths[i]
    }
    fn tick(&mut self) -> Result<()> {
        if self.expanded >= self.expansion_limit {
            return Err("expansion limit exceeded".into());
        }
        self.expanded += 1;
        Ok(())
    }
    fn get(&self, k: &str) -> Option<Val> {
        self.locals
            .iter()
            .rev()
            .find_map(|scope| scope.get(k).copied())
            .or_else(|| self.env.get(k).copied())
    }
    fn bind_local(&mut self, key: &str, v: Val) {
        let scope = self.locals.last_mut().unwrap();
        if let Some(slot) = scope.get_mut(key) {
            *slot = v
        } else {
            scope.insert(key.into(), v);
        }
    }
    fn put(&mut self, key: String, v: Val, local: bool) {
        if local {
            self.locals.last_mut().unwrap().insert(key, v);
        } else if let Some(slot) = self.locals.iter_mut().rev().find_map(|s| s.get_mut(&key)) {
            *slot = v
        } else {
            self.env.insert(key, v);
        }
    }
    fn invoke(&mut self, name: &str, vs: Vec<Val>) -> Result<Val> {
        let f = self
            .program
            .get(name)
            .ok_or_else(|| format!("unknown function {name}"))?
            .clone();
        if f.params.len() != vs.len() || self.depth >= 48 {
            return Err(format!("invalid arity or recursion limit for {name}"));
        }
        self.depth += 1;
        let parent = std::mem::take(&mut self.locals);
        self.locals.push(f.params.iter().cloned().zip(vs).collect());
        self.run(&f.body)?;
        self.locals = parent;
        self.depth -= 1;
        match std::mem::take(&mut self.flow) {
            Flow::Next => Ok(Val::Nil),
            Flow::Return(v) => Ok(v),
            _ => Err("loop control outside loop".into()),
        }
    }
    fn run(&mut self, body: &[Stmt]) -> Result<()> {
        self.locals.push(HashMap::new());
        for s in body {
            if self.flow != Flow::Next {
                break;
            }
            self.statement(s)
                .map_err(|e| format!("{}: {}: {e}", s.0.at, s.0.s))?
        }
        self.locals.pop();
        Ok(())
    }
    fn statement(&mut self, Stmt(t, a): &Stmt) -> Result<()> {
        let name = &t.s;
        match a {
            Action::If(e, yes, no) => {
                let b = self.eval(e)?.truth()?;
                self.run(if b { yes } else { no })?
            }
            Action::Switch(target, cases, default_body) => {
                let tv = self.eval(target)?;
                let mut matched = false;
                for (ce, stmts) in cases {
                    let cv = self.eval(ce)?;
                    if self.val_eq(tv, cv) {
                        matched = true;
                        self.run(stmts)?;
                        if self.flow == Flow::Break {
                            self.flow = Flow::Next;
                        }
                        break;
                    }
                }
                if !matched && !default_body.is_empty() {
                    self.run(default_body)?;
                    if self.flow == Flow::Break {
                        self.flow = Flow::Next;
                    }
                }
            }
            Action::TryCatch(try_body, err_var, catch_body) => {
                if let Err(msg) = self.run(try_body) {
                    self.flow = Flow::Next;
                    let ev = self.text(msg);
                    self.locals.push(if err_var.is_empty() {
                        HashMap::new()
                    } else {
                        HashMap::from([(err_var.clone(), ev)])
                    });
                    let res = self.run(catch_body);
                    self.locals.pop();
                    res?;
                }
            }
            Action::SetField(field, e) => {
                let val = self.eval(e)?;
                let mid = match self.get(name) {
                    Some(Val::Map(id)) => id,
                    None | Some(Val::Nil) => {
                        let id = self.maps.len();
                        self.maps.push(Vec::new());
                        self.put(name.clone(), Val::Map(id), false);
                        id
                    }
                    _ => return Err(format!("cannot set field .{field} on non-map {name}")),
                };
                self.map_set(mid, field.clone(), val);
            }
            Action::With(key, value, body) => {
                let stream = match value {
                    Some(e) => self.eval(e)?,
                    None => self.get(key).ok_or("unknown resource")?,
                };
                if !matches!(stream, Val::Reader | Val::Writer) {
                    return Err("expected stream".into());
                }
                self.locals.push(HashMap::from([(key.clone(), stream)]));
                let result = self.run(body);
                self.locals.pop();
                self.member(stream, "close", Some(&[]))?;
                result?;
            }
            Action::Initial(ix, e) => {
                if self.phase != "param" {
                    return Err("initial values require param()".into());
                }
                let ids = ix
                    .iter()
                    .map(|v| self.eval(v))
                    .collect::<Result<Vec<_>>>()?;
                let decision = self.lookup(name, &ids)?;
                let value = self.eval(e)?;
                match (decision, value) {
                    (Val::Ref(node), Val::Num(x)) => self.initial(node, x)?,
                    (Val::List(k), Val::Seq(i)) => {
                        self.member(Val::Initial(k), "clear", Some(&[]))?;
                        for j in 0..self.sequences[i].len() {
                            let item = self.sequences[i].get(j).unwrap();
                            self.member(Val::Initial(k), "add", Some(&[item]))?;
                        }
                    }
                    (Val::Set(k), Val::Seq(i)) => {
                        let mut bits = vec![0.; self.sets[k].len()];
                        for item in self.sequences[i].iter() {
                            *bits
                                .get_mut(item.int()? as usize)
                                .ok_or("invalid set hint")? = 1.;
                        }
                        for (bit, x) in self.sets[k].clone().into_iter().zip(bits) {
                            let Val::Ref(node) = bit else {
                                return Err("expected set decision".into());
                            };
                            self.initial(node, x)?;
                        }
                    }
                    _ => return Err("invalid initial value".into()),
                }
            }
            Action::Declare => self.put(name.clone(), Val::Nil, true),
            Action::While(e, body, post) => {
                let mut first = *post;
                while first || self.eval(e)?.truth()? {
                    first = false;
                    self.tick()?;
                    self.run(body)?;
                    match self.flow {
                        Flow::Break => {
                            self.flow = Flow::Next;
                            break;
                        }
                        Flow::Return(_) => break,
                        _ => self.flow = Flow::Next,
                    }
                }
            }
            Action::For(b, body) => {
                if self.matrix_loop(b, body)? {
                    return Ok(());
                }
                if self.phase == "model"
                    && let [Stmt(token, Action::Root(expr))] = body.as_slice()
                    && token.s == "constraint"
                    && matches!(&expr.1,Kind::Call(op,_) if op=="<")
                    && !b.is_empty()
                {
                    let (outer, inner) = b.split_at(b.len() - 1);
                    return self.expand(outer, &mut |c| {
                        if !c.machine_constraint(inner, expr)? {
                            c.expand(inner, &mut |c| c.run(body))?
                        }
                        Ok(())
                    });
                }
                if self.print_selected(b, body)? || self.bulk(b, body)? {
                    return Ok(());
                }
                self.expand(b, &mut |c| {
                    c.run(body)?;
                    if c.flow == Flow::Continue {
                        c.flow = Flow::Next
                    }
                    Ok(())
                })?;
                if self.flow == Flow::Break {
                    self.flow = Flow::Next
                }
            }
            Action::Break => self.flow = Flow::Break,
            Action::Continue => self.flow = Flow::Continue,
            Action::Eval(e) => {
                self.eval(e)?;
            }
            Action::Return(v) => {
                self.flow = Flow::Return(if let Some(e) = v {
                    self.eval(e)?
                } else {
                    Val::Nil
                })
            }
            Action::Throw(e) => {
                let v = self.eval(e)?;
                return Err(self.show(v)?);
            }
            Action::Print(dst, line, binds, items) => {
                let mut s = std::mem::take(&mut self.line);
                s.clear();
                self.expand(binds, &mut |c| {
                    for e in items {
                        c.print_item(e, &mut s)?
                    }
                    Ok(())
                })?;
                if *line {
                    s.push('\n')
                }
                if let Some(k) = dst {
                    if self.writer_closed || self.get(k) != Some(Val::Writer) {
                        return Err("expected output stream".into());
                    }
                    self.file.as_mut().ok_or("closed output")?.push_str(&s)
                } else {
                    self.console.push_str(&s)
                }
                self.line = s;
            }
            Action::Root(e) => {
                if self.phase != "model" {
                    return Err("model statement outside model()".into());
                }
                if name == "constraint"
                    && e.0.s == "and"
                    && let Kind::Reduce(binds, body) = &e.1
                    && (self.machine_constraint(binds, body)?
                        || self.cumulative_constraint(binds, body)?)
                {
                    return Ok(());
                }
                // Only a top-level hard partition may define a structural domain.
                if name == "constraint" && e.0.s == "partition" {
                    self.phase = "partition";
                }
                if name == "constraint"
                    && let Kind::Call(op, args) = &e.1
                    && op == "=="
                    && args.len() == 2
                {
                    for (lhs, rhs) in [(0, 1), (1, 0)] {
                        if let Kind::Call(fun, a) = &args[lhs].1
                            && fun == "count"
                            && a.len() == 1
                            && matches!(&a[0].1,Kind::Name(ix) if ix.iter().all(Self::simple))
                            && Self::simple(&args[rhs])
                            && let Val::List(id) = self.eval(&a[0])?
                            && !self.list_read[id]
                            && self.eval(&args[rhs])? == Val::Num(self.lists[id].len() as f64)
                        {
                            self.list_read[id] = true;
                        }
                    }
                }
                let i = self.eval(e)?.node(&mut self.m)?;
                self.phase = "model";
                if name == "constraint" {
                    if matches!(&self.m.nodes[i].op,Op::Call(op) if op=="and") {
                        self.m.constraints.extend_from_slice(&self.m.nodes[i].args)
                    } else {
                        self.m.constraints.push(i)
                    }
                } else {
                    self.m.objectives.push((i, name == "maximize"))
                }
            }
            Action::Assign(ix, op, e, local) => {
                let link = op == "<-";
                // Support Map indexed assignment: `m[k] = val` (and compound `+=`, etc.)!
                if !ix.is_empty()
                    && !*local
                    && !link
                    && let Some(Val::Map(mid)) = self.get(name)
                {
                    let mut cur_mid = mid;
                    for sub in &ix[..ix.len() - 1] {
                        let kv = self.eval(sub)?;
                        let k = self.val_key(kv)?;
                        if let Some(Val::Map(next)) = self.map_get(cur_mid, &k) {
                            cur_mid = next;
                        } else {
                            let next = self.maps.len();
                            self.maps.push(Vec::new());
                            self.map_set(cur_mid, k, Val::Map(next));
                            cur_mid = next;
                        }
                    }
                    let last_kv = self.eval(ix.last().unwrap())?;
                    let k = self.val_key(last_kv)?;
                    let rhs = self.eval(e)?;
                    let val = if op == "=" {
                        rhs
                    } else {
                        let prev = self.map_get(cur_mid, &k).unwrap_or(Val::Num(0.0));
                        self.call(&op[..1], vec![prev, rhs])?
                    };
                    self.map_set(cur_mid, k, val);
                    return Ok(());
                }
                if self.phase == "param"
                    && !*local
                    && (!matches!(
                        name.as_str(),
                        "hxSeed"
                            | "hxIterationLimit"
                            | "hxNbThreads"
                            | "hxTimeLimit"
                            | "hxObjectiveThreshold"
                    ) || !ix.is_empty()
                        || matches!(e.1, Kind::Array(_)))
                {
                    return Err("unsupported parameter or array".into());
                }
                if link && self.phase != "model" {
                    return Err("link outside model()".into());
                }
                self.spill(name);
                if (!ix.is_empty() || matches!(e.1, Kind::Array(_))) && !self.tables.is_empty() {
                    self.tables
                        .retain(|k, _| k.split(['[', '/']).next() != Some(name));
                }
                use std::fmt::Write;
                let mut key = String::with_capacity(name.len() + ix.len() * 8);
                key.push_str(name);
                for x in ix {
                    let i = self.eval(x)?.int()?;
                    if i >= 0 {
                        let n = if let Some(n) = self.dims.get_mut(&key) {
                            n
                        } else {
                            self.dims.entry(key.clone()).or_default()
                        };
                        *n = (*n).max(i as usize + 1)
                    }
                    write!(&mut key, "[{i}]").unwrap()
                }
                if op.len() == 2 && !link {
                    let v = self.get(&key).ok_or("undefined assignment target")?;
                    let rhs = self.eval(e)?;
                    let value = self.call(&op[..1], vec![v, rhs])?;
                    self.put(key, value, *local)
                } else {
                    self.assign(&key, link, e, *local)?
                }
            }
        }
        Ok(())
    }
    fn assign(&mut self, key: &str, link: bool, e: &Expr, local: bool) -> Result<()> {
        if let Kind::Array(a) = &e.1 {
            if link {
                return Err("use = for literal arrays".into());
            }
            self.dims.insert(key.into(), a.len());
            for (i, v) in a.iter().enumerate() {
                self.assign(&format!("{key}[{i}]"), false, v, local)?
            }
            return Ok(());
        }
        let val = match &e.1 {
            Kind::Call(op, args)
                if matches!(
                    op.as_str(),
                    "bool" | "int" | "float" | "list" | "set" | "interval" | "optionalInterval"
                ) =>
            {
                if !link {
                    return Err("decision requires <-".into());
                }
                if self.get(key).is_some() {
                    return Err(format!("duplicate decision {key}"));
                }
                let (lo, hi) = match (op.as_str(), args.as_slice()) {
                    ("bool", []) => (0., 1.),
                    ("int" | "interval" | "optionalInterval", [a, b]) => {
                        (self.eval(a)?.int()? as f64, self.eval(b)?.int()? as f64)
                    }
                    ("float", [a, b]) => (self.eval(a)?.number()?, self.eval(b)?.number()?),
                    ("set" | "list", [a]) => {
                        let n = self.eval(a)?.int()?;
                        if !(1..=100_000).contains(&n) {
                            return Err("collection size outside 1..100000".into());
                        }
                        let is_set = op == "set";
                        let first = self.m.vars.len();
                        let mut values = Vec::with_capacity(n as usize);
                        self.m.nodes.reserve(n as usize);
                        self.m.vars.reserve(n as usize);
                        for i in 0..n {
                            let id = if is_set {
                                self.m.named_decision(
                                    format_args!("contains({key},{i})"),
                                    0.,
                                    1.,
                                    false,
                                )
                            } else {
                                self.m.named_decision(
                                    format_args!("{key}[{i}]"),
                                    0.,
                                    (n - 1) as f64,
                                    false,
                                )
                            };
                            values.push(Val::Ref(id));
                        }
                        let v = if is_set {
                            self.sets.push(values);
                            Val::Set(self.sets.len() - 1)
                        } else {
                            self.m.lists.push((first..self.m.vars.len()).collect());
                            self.lists.push(values);
                            self.lengths.push(Val::Num(n as f64));
                            self.m.lengths.push(None);
                            self.list_read.push(false);
                            Val::List(self.lists.len() - 1)
                        };
                        self.put(key.into(), v, local);
                        return Ok(());
                    }
                    _ => return Err(format!("invalid {op} arguments")),
                };
                if lo > hi || !(hi - lo).is_finite() {
                    return Err("invalid bounds".into());
                }
                if matches!(op.as_str(), "interval" | "optionalInterval") {
                    let a = self.m.decision(format!("start({key})"), lo, hi, false);
                    let z = self.m.decision(format!("end({key})"), lo, hi, false);
                    let order = self.m.push(Op::Call(OpCode::Le), vec![a, z]);
                    self.m.constraints.push(order);
                    self.m.intervals.push((a, z));
                    if op == "optionalInterval" {
                        let present = self.m.decision(format!("presence({key})"), 0., 1., false);
                        Val::Optional(a, z, present)
                    } else {
                        Val::Interval(a, z)
                    }
                } else {
                    Val::Ref(self.m.decision(key.into(), lo, hi, op == "float"))
                }
            }
            _ => self.eval(e)?,
        };
        if !link
            && matches!(
                val,
                Val::Ref(_) | Val::Set(_) | Val::List(_) | Val::Interval(..) | Val::Optional(..)
            )
        {
            return Err("model expressions require <-".into());
        }
        self.put(key.into(), val, local);
        Ok(())
    }
    fn expand(&mut self, b: &[Bind], f: &mut impl FnMut(&mut Self) -> Result<()>) -> Result<()> {
        let Some((Bind(k, a, incl, z, filter), rest)) = b.split_first() else {
            return f(self);
        };
        let first = self.eval(a)?;
        if z.is_none()
            && let Val::Map(mid) = first
        {
            let keys: Vec<String> = self.maps[mid].iter().map(|(mk, _)| mk.clone()).collect();
            self.locals.push(HashMap::from([(k.clone(), Val::Nil)]));
            for mk in keys {
                if self.flow != Flow::Next {
                    break;
                }
                self.tick()?;
                let kv = self.text(mk);
                *self.locals.last_mut().unwrap().get_mut(k).unwrap() = kv;
                if let Some(e) = filter
                    && !self.eval(e)?.truth()?
                {
                    continue;
                }
                self.expand(rest, f)?;
            }
            self.locals.pop();
            return Ok(());
        }
        let (lo, end, sequence) = if let Some(z) = z {
            (first.int()?, self.eval(z)?.int()? + i64::from(*incl), None)
        } else if let Val::Seq(id) = first {
            (0, self.sequences[id].len() as i64, Some(id))
        } else {
            return Err("expected iterable".into());
        };
        self.locals.push(HashMap::from([(k.clone(), Val::Nil)]));
        for i in lo..end {
            let v = sequence.map_or(Val::Num(i as f64), |id| {
                self.sequences[id].get(i as usize).unwrap()
            });
            if self.flow != Flow::Next {
                break;
            }
            self.tick()?;
            *self.locals.last_mut().unwrap().get_mut(k).unwrap() = v;
            if let Some(e) = filter
                && !self.eval(e)?.truth()?
            {
                continue;
            }
            self.expand(rest, f)?;
        }
        self.locals.pop();
        Ok(())
    }
}
