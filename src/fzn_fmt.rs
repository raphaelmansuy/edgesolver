//! Native MiniZinc FlatZinc (`.fzn`) File Format Parser & Exact CDCL+LCG Solver Bridge!
//!
//! Supports standard FlatZinc constructs directly from the CLI (`edgesolver model.fzn`):
//! - `var lo..hi: x;` and `array [1..N] of int: A = [...];` / `array [1..N] of var int: X = [...];`
//! - `constraint int_lin_le(as, bs, c);`, `int_lin_eq(as, bs, c);`, `int_le(a, b);`, `int_lt(a, b);`, `int_ne(a, b);`
//! - `constraint fzn_all_different_int(X);` / `alldifferent(X);`
//! - `constraint fzn_cumulative(S, D, R, B);` / `cumulative(S, D, R, B);`
//! - `solve satisfy;`, `solve minimize x;`, `solve maximize x;`
use crate::{
    Result,
    search::{
        Solution, Status,
        cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
    },
};
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

fn parse_int_list(s: &str) -> Result<Vec<i64>> {
    let inner = s
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|t| {
            t.trim()
                .parse::<i64>()
                .map_err(|_| format!("invalid integer '{t}' in .fzn array"))
        })
        .collect()
}

fn parse_ident_list(s: &str) -> Vec<String> {
    let inner = s
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
    if inner.is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .collect()
}

fn strip_annotations(s: &str) -> &str {
    s.split("::").next().unwrap_or(s).trim()
}

/// Parse a MiniZinc FlatZinc (`.fzn`) file into ZZ Solver's Lazy-Order-Literal `CpModel`!
pub fn parse(src: &str) -> Result<CpModel> {
    let mut names: Vec<String> = Vec::new();
    let mut lo: Vec<i64> = Vec::new();
    let mut hi: Vec<i64> = Vec::new();
    let mut var_map: HashMap<String, usize> = HashMap::new();
    let mut int_arrays: HashMap<String, Vec<i64>> = HashMap::new();
    let mut var_arrays: HashMap<String, Vec<usize>> = HashMap::new();
    let mut int_params: HashMap<String, i64> = HashMap::new();
    let mut constraints: Vec<CpConstraint> = Vec::new();
    let mut objective = None;

    // Strip `%` line comments and split by `;` statements!
    let mut cleaned = String::with_capacity(src.len());
    for line in src.lines() {
        let code = line.split('%').next().unwrap_or("");
        cleaned.push_str(code);
        cleaned.push(' ');
    }

    for raw_stmt in cleaned.split(';') {
        let stmt = raw_stmt.trim();
        if stmt.is_empty() {
            continue;
        }
        if objective.is_some() {
            return Err("statement after solve".into());
        }
        if let Some(rest) = stmt.strip_prefix("predicate ") {
            let _ = rest;
            continue;
        }
        if let Some(rest) = stmt.strip_prefix("int:") {
            if !rest.contains('=') {
                return Err("integer parameter needs a value".into());
            }
            if let Some((lhs, rhs)) = rest.split_once('=') {
                let name = strip_annotations(lhs).to_owned();
                let val = rhs
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| format!("invalid int param '{rhs}'"))?;
                int_params.insert(name, val);
            }
            continue;
        }
        if let Some(stripped) = stmt.strip_prefix("var ") {
            let after_var = stripped.trim();
            if !after_var.contains(':') || after_var.contains('=') {
                return Err(format!("unsupported variable declaration '{stmt}'"));
            }
            if let Some((dom_part, name_part)) = after_var.split_once(':') {
                let name_clean =
                    strip_annotations(name_part.split('=').next().unwrap_or(name_part));
                let dom = dom_part.trim();
                let (vlo, vhi) = if let Some((a, b)) = dom.split_once("..") {
                    (
                        a.trim()
                            .parse::<i64>()
                            .map_err(|_| format!("invalid lower bound '{a}'"))?,
                        b.trim()
                            .parse::<i64>()
                            .map_err(|_| format!("invalid upper bound '{b}'"))?,
                    )
                } else if dom == "bool" {
                    (0, 1)
                } else {
                    return Err(format!("unsupported FlatZinc domain {dom}"));
                };
                if name_clean.is_empty()
                    || name_clean.starts_with('$')
                    || var_map.contains_key(name_clean)
                    || vlo <= -(1_i64 << 53)
                    || vhi >= (1_i64 << 53)
                {
                    return Err(format!(
                        "invalid or duplicate variable '{name_clean}' or out-of-range domain"
                    ));
                }
                let id = names.len();
                var_map.insert(name_clean.to_owned(), id);
                names.push(name_clean.to_owned());
                lo.push(vlo);
                hi.push(vhi);
            }
            continue;
        }
        if stmt.starts_with("array ") {
            if !stmt.contains('=') {
                return Err(format!("unsupported array declaration '{stmt}'"));
            }
            if let Some((decl, rhs)) = stmt.split_once('=') {
                let (kind, lhs) = decl.split_once(':').ok_or("missing array name")?;
                let name = strip_annotations(lhs).to_owned();
                let width: usize = kind
                    .split_once("[1..")
                    .and_then(|(_, s)| s.split_once(']'))
                    .and_then(|(s, _)| s.parse().ok())
                    .ok_or("expected a one-based array")?;
                if parse_ident_list(rhs).len() != width {
                    return Err("array length mismatch".into());
                }
                if decl.contains("of var") {
                    let idents = parse_ident_list(rhs);
                    let mut ids = Vec::with_capacity(idents.len());
                    for id_s in idents {
                        let vid = *var_map.get(&id_s).ok_or_else(|| {
                            format!("unknown variable '{id_s}' in array '{name}'")
                        })?;
                        ids.push(vid);
                    }
                    var_arrays.insert(name, ids);
                } else if decl.contains("of int") {
                    int_arrays.insert(name, parse_int_list(rhs)?);
                } else {
                    return Err(format!("unsupported array type '{kind}'"));
                }
            }
            continue;
        }
        if let Some(rest) = stmt.strip_prefix("constraint ") {
            let body = strip_annotations(rest);
            let lparen = body.find('(').ok_or("missing constraint arguments")?;
            let rparen = body
                .strip_suffix(')')
                .ok_or("unterminated constraint")?
                .len();
            let cname = body[..lparen].trim();
            let args_str = &body[lparen + 1..rparen];
            // Split top-level comma-separated arguments (respecting `[...]`).
            let mut args: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut depth = 0i32;
            for ch in args_str.chars() {
                match ch {
                    '[' | '{' | '(' => {
                        depth += 1;
                        cur.push(ch);
                    }
                    ']' | '}' | ')' => {
                        depth -= 1;
                        cur.push(ch);
                    }
                    ',' if depth == 0 => {
                        args.push(cur.trim().to_owned());
                        cur.clear();
                    }
                    _ => cur.push(ch),
                }
            }
            if !cur.trim().is_empty() {
                args.push(cur.trim().to_owned());
            }

            // Scalar constants in comparisons have singleton domains.
            // Intern them before borrowing the symbol table in resolvers.
            if matches!(
                cname,
                "int_le"
                    | "int_lt"
                    | "int_ne"
                    | "int_le_reif"
                    | "int_eq_reif"
                    | "int_max"
                    | "int_min"
            ) {
                for arg in args.iter_mut().take(2) {
                    if let Some(v) = int_params
                        .get(arg)
                        .copied()
                        .or_else(|| arg.parse::<i64>().ok())
                    {
                        if v.unsigned_abs() >= 1_u64 << 53 {
                            return Err("constant outside supported range".into());
                        }
                        let key = format!("$constant{v}");
                        if !var_map.contains_key(&key) {
                            var_map.insert(key.clone(), names.len());
                            names.push(key.clone());
                            lo.push(v);
                            hi.push(v);
                        }
                        *arg = key;
                    }
                }
            }
            let resolve_ints = |a: &str| -> Result<Vec<i64>> {
                if a.starts_with('[') {
                    parse_int_list(a)
                } else {
                    int_arrays
                        .get(a)
                        .cloned()
                        .ok_or_else(|| format!("unknown int array '{a}'"))
                }
            };
            let resolve_vars = |a: &str| -> Result<Vec<usize>> {
                if a.starts_with('[') {
                    let mut out = Vec::new();
                    for id_s in parse_ident_list(a) {
                        let vid = *var_map
                            .get(&id_s)
                            .ok_or_else(|| format!("unknown variable '{id_s}'"))?;
                        out.push(vid);
                    }
                    Ok(out)
                } else {
                    var_arrays
                        .get(a)
                        .cloned()
                        .ok_or_else(|| format!("unknown var array '{a}'"))
                }
            };
            let resolve_int = |a: &str| -> Result<i64> {
                if let Some(&v) = int_params.get(a) {
                    Ok(v)
                } else {
                    a.parse::<i64>()
                        .map_err(|_| format!("invalid int '{a}' in '{cname}'"))
                }
            };

            // Use private Boolean selectors to express disjunctions. The CP
            // engine's ReifLinearLe is a one-way implication, not equivalence.
            let mut selector = || {
                let id = names.len();
                names.push(format!("$aux{id}"));
                lo.push(0);
                hi.push(1);
                id
            };
            if matches!(cname, "int_lin_le" | "int_lin_eq" | "int_lin_le_reif") && args.len() >= 3 {
                let cs = resolve_ints(&args[0])?;
                if cs.len() != resolve_vars(&args[1])?.len()
                    || cs.contains(&i64::MIN)
                    || resolve_int(&args[2])? == i64::MIN
                {
                    return Err("invalid linear constraint dimensions or integer range".into());
                }
            }
            match cname {
                "int_eq" | "bool_eq" if args.len() == 2 => {
                    let mut terms = Vec::new();
                    let mut rhs = 0_i64;
                    for (arg, sign) in args.iter().zip([1_i64, -1]) {
                        if let Some(&v) = var_map.get(arg) {
                            terms.push((v, sign));
                        } else {
                            let value = match arg.as_str() {
                                "true" => 1,
                                "false" => 0,
                                _ => resolve_int(arg)?,
                            };
                            rhs = rhs
                                .checked_sub(value.checked_mul(sign).ok_or("equality overflow")?)
                                .ok_or("equality overflow")?;
                        }
                    }
                    constraints.push(CpConstraint::LinearLe(terms.clone(), rhs));
                    constraints.push(CpConstraint::LinearLe(
                        terms.into_iter().map(|(v, a)| (v, -a)).collect(),
                        rhs.checked_neg().ok_or("equality overflow")?,
                    ));
                }
                "int_lin_le" if args.len() == 3 => {
                    let cs = resolve_ints(&args[0])?;
                    let vs = resolve_vars(&args[1])?;
                    let rhs = resolve_int(&args[2])?;
                    let terms: Vec<(usize, i64)> = vs.into_iter().zip(cs).collect();
                    constraints.push(CpConstraint::LinearLe(terms, rhs));
                }
                "int_lin_eq" if args.len() == 3 => {
                    let cs = resolve_ints(&args[0])?;
                    let vs = resolve_vars(&args[1])?;
                    let rhs = resolve_int(&args[2])?;
                    let terms_pos: Vec<(usize, i64)> =
                        vs.iter().copied().zip(cs.iter().copied()).collect();
                    let terms_neg: Vec<(usize, i64)> =
                        vs.into_iter().zip(cs.into_iter().map(|v| -v)).collect();
                    constraints.push(CpConstraint::LinearLe(terms_pos, rhs));
                    constraints.push(CpConstraint::LinearLe(terms_neg, -rhs));
                }
                "int_le" if args.len() == 2 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    constraints.push(CpConstraint::DiffLe(a, b, 0));
                }
                "int_lt" if args.len() == 2 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    constraints.push(CpConstraint::DiffLe(a, b, -1));
                }
                "int_ne" if args.len() == 2 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    constraints.push(CpConstraint::Ne(a, b));
                }
                "fzn_all_different_int" | "alldifferent" | "all_different" if args.len() == 1 => {
                    let vs = resolve_vars(&args[0])?;
                    constraints.push(CpConstraint::AllDifferent(vs));
                }
                "fzn_cumulative" | "cumulative" if args.len() == 4 => {
                    let starts = resolve_vars(&args[0])?;
                    let durs = resolve_ints(&args[1])?;
                    let dems = resolve_ints(&args[2])?;
                    let cap = resolve_int(&args[3])?;
                    if starts.len() != durs.len()
                        || starts.len() != dems.len()
                        || durs.iter().chain(&dems).any(|&v| v < 0)
                        || cap < 0
                    {
                        return Err("cumulative dimensions".into());
                    }
                    constraints.push(CpConstraint::Cumulative {
                        starts,
                        durs,
                        dems,
                        cap,
                    });
                }
                "fzn_disjunctive" | "disjunctive" | "fzn_disjunctive_strict" if args.len() == 2 => {
                    let starts = resolve_vars(&args[0])?;
                    let durs = resolve_ints(&args[1])?;
                    if starts.len() != durs.len()
                        || durs
                            .iter()
                            .any(|&v| v < 0 || (cname == "fzn_disjunctive_strict" && v == 0))
                    {
                        return Err("disjunctive dimensions".into());
                    }
                    constraints.push(CpConstraint::Disjunctive { starts, durs });
                }
                "fzn_circuit" | "circuit" if args.len() == 1 => {
                    let succ = resolve_vars(&args[0])?;
                    constraints.push(CpConstraint::Circuit(succ));
                }
                "bool_clause" if args.len() == 2 => {
                    let pos = resolve_vars(&args[0])?;
                    let neg = resolve_vars(&args[1])?;
                    constraints.push(CpConstraint::BoolClause(pos, neg));
                }
                "array_bool_or" if args.len() == 2 => {
                    let vs = resolve_vars(&args[0])?;
                    let r = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    // r => OR(vs)  and  each v => r
                    constraints.push(CpConstraint::BoolClause(vs.clone(), vec![r]));
                    for v in vs {
                        constraints.push(CpConstraint::BoolClause(vec![r], vec![v]));
                    }
                }
                "array_bool_and" if args.len() == 2 => {
                    let vs = resolve_vars(&args[0])?;
                    let r = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    // r => each v  and  AND(vs) => r
                    for &v in &vs {
                        constraints.push(CpConstraint::BoolClause(vec![v], vec![r]));
                    }
                    constraints.push(CpConstraint::BoolClause(vec![r], vs));
                }
                "int_lin_le_reif" if args.len() == 4 => {
                    let cs = resolve_ints(&args[0])?;
                    let vs = resolve_vars(&args[1])?;
                    let rhs = resolve_int(&args[2])?;
                    let b = *var_map
                        .get(&args[3])
                        .ok_or_else(|| format!("unknown reif var '{}'", args[3]))?;
                    let terms: Vec<(usize, i64)> = vs.into_iter().zip(cs).collect();
                    let off = selector();
                    constraints.push(CpConstraint::BoolClause(vec![b, off], vec![]));
                    constraints.push(CpConstraint::ReifLinearLe(
                        off,
                        terms.iter().map(|&(v, a)| (v, -a)).collect(),
                        !rhs,
                    ));
                    constraints.push(CpConstraint::ReifLinearLe(b, terms, rhs));
                }
                "int_le_reif" if args.len() == 3 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let c = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    let b = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown reif var '{}'", args[2]))?;
                    let off = selector();
                    constraints.push(CpConstraint::BoolClause(vec![b, off], vec![]));
                    constraints.push(CpConstraint::ReifLinearLe(off, vec![(c, 1), (a, -1)], -1));
                    constraints.push(CpConstraint::ReifLinearLe(b, vec![(a, 1), (c, -1)], 0));
                }
                "int_eq_reif" if args.len() == 3 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let c = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    let b = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown reif var '{}'", args[2]))?;
                    constraints.push(CpConstraint::ReifLinearLe(b, vec![(a, 1), (c, -1)], 0));
                    constraints.push(CpConstraint::ReifLinearLe(b, vec![(c, 1), (a, -1)], 0));
                    let lt = selector();
                    let gt = selector();
                    constraints.push(CpConstraint::BoolClause(vec![b, lt, gt], vec![]));
                    constraints.push(CpConstraint::ReifLinearLe(lt, vec![(a, 1), (c, -1)], -1));
                    constraints.push(CpConstraint::ReifLinearLe(gt, vec![(c, 1), (a, -1)], -1));
                }
                "array_int_element" if args.len() == 3 => {
                    let idx_v = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown idx var '{}'", args[0]))?;
                    let tbl = resolve_ints(&args[1])?;
                    let res_v = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown res var '{}'", args[2]))?;
                    constraints.push(CpConstraint::Element(idx_v, tbl, res_v));
                }
                "array_var_int_element" if args.len() == 3 => {
                    let idx_v = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown idx var '{}'", args[0]))?;
                    let arr = resolve_vars(&args[1])?;
                    let res_v = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown res var '{}'", args[2]))?;
                    constraints.push(CpConstraint::VarElement(idx_v, arr, res_v));
                }
                "fzn_table_int" | "table_int" if args.len() == 2 => {
                    let vs = resolve_vars(&args[0])?;
                    let flat = resolve_ints(&args[1])?;
                    let k = vs.len();
                    if k == 0 || !flat.len().is_multiple_of(k) {
                        return Err("malformed FlatZinc table".into());
                    }
                    let tuples: Vec<Vec<i64>> = flat.chunks(k).map(|c| c.to_vec()).collect();
                    constraints.push(CpConstraint::Table(vs, tuples));
                }
                "int_times" if args.len() == 3 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    let res = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown var '{}'", args[2]))?;
                    constraints.push(CpConstraint::IntTimes(a, b, res));
                }
                "bool2int" if args.len() == 2 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    constraints.push(CpConstraint::DiffLe(a, b, 0));
                    constraints.push(CpConstraint::DiffLe(b, a, 0));
                }
                "int_max" | "int_min" if args.len() == 3 => {
                    let &c = var_map.get(&args[2]).ok_or("unknown extremum result")?;
                    let mut chosen = Vec::new();
                    for arg in &args[..2] {
                        let &v = var_map.get(arg).ok_or("unknown extremum operand")?;
                        let (u, w) = if cname == "int_max" { (v, c) } else { (c, v) };
                        constraints.push(CpConstraint::DiffLe(u, w, 0));
                        let pick = selector();
                        chosen.push(pick);
                        constraints.push(CpConstraint::ReifLinearLe(
                            pick,
                            vec![(w, 1), (u, -1)],
                            0,
                        ));
                    }
                    constraints.push(CpConstraint::BoolClause(chosen, vec![]));
                }
                "set_in" if args.len() == 2 => {
                    let v = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let set_str = args[1].trim().trim_start_matches('{').trim_end_matches('}');
                    let allowed = if let Some((a, b)) = set_str.split_once("..") {
                        let lo_s: i64 =
                            a.trim().parse().map_err(|_| format!("bad set lo '{a}'"))?;
                        let hi_s: i64 =
                            b.trim().parse().map_err(|_| format!("bad set hi '{b}'"))?;
                        // Keep interval membership compact, even on huge domains.
                        lo[v] = lo[v].max(lo_s);
                        hi[v] = hi[v].min(hi_s);
                        continue;
                    } else {
                        parse_int_list(&format!("[{set_str}]"))?
                    };
                    constraints.push(CpConstraint::SetIn(v, allowed));
                }
                "fzn_diffn" | "diffn" if args.len() == 4 => {
                    let x = resolve_vars(&args[0])?;
                    let y = resolve_vars(&args[1])?;
                    let dx = resolve_ints(&args[2])?;
                    let dy = resolve_ints(&args[3])?;
                    if x.len() != y.len() || x.len() != dx.len() || x.len() != dy.len() {
                        return Err("diffn dimensions".into());
                    }
                    constraints.push(CpConstraint::Diffn { x, y, dx, dy });
                }
                "fzn_lex_lesseq_int" | "lex_lesseq_int" if args.len() == 2 => {
                    let xs = resolve_vars(&args[0])?;
                    let ys = resolve_vars(&args[1])?;
                    constraints.push(CpConstraint::LexLessEq(xs, ys));
                }
                "fzn_count_eq" | "count_eq" if args.len() == 3 => {
                    let xs = resolve_vars(&args[0])?;
                    let target = resolve_int(&args[1])?;
                    let res_v = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown var '{}'", args[2]))?;
                    constraints.push(CpConstraint::CountEq(xs, target, res_v));
                }
                "fzn_regular" | "regular" if args.len() == 6 => {
                    let vars = resolve_vars(&args[0])?;
                    let states = resolve_int(&args[1])? as usize;
                    let symbols = resolve_int(&args[2])? as usize;
                    let trans: Vec<usize> = resolve_ints(&args[3])?
                        .into_iter()
                        .map(|v| v as usize)
                        .collect();
                    let init = resolve_int(&args[4])? as usize;
                    let acc_str = args[5].trim().trim_start_matches('{').trim_end_matches('}');
                    let accept: Vec<usize> = if let Some((a, b)) = acc_str.split_once("..") {
                        let lo_s: usize =
                            a.trim().parse().map_err(|_| format!("bad acc lo '{a}'"))?;
                        let hi_s: usize =
                            b.trim().parse().map_err(|_| format!("bad acc hi '{b}'"))?;
                        if hi_s > states || states > trans.len() || lo_s == 0 {
                            return Err("invalid accepting state".into());
                        }
                        (lo_s..=hi_s).collect()
                    } else {
                        parse_int_list(&format!("[{acc_str}]"))?
                            .into_iter()
                            .map(|v| v as usize)
                            .collect()
                    };
                    if states == 0
                        || symbols == 0
                        || states.checked_mul(symbols) != Some(trans.len())
                        || !(1..=states).contains(&init)
                        || accept.contains(&0)
                        || trans.iter().chain(&accept).any(|&v| v > states)
                    {
                        return Err("invalid automaton dimensions or state".into());
                    }
                    constraints.push(CpConstraint::Regular {
                        vars,
                        states,
                        symbols,
                        transitions: trans,
                        init,
                        accept,
                    });
                }
                _ => {
                    return Err(format!(
                        "unsupported FlatZinc constraint {cname}/{}",
                        args.len()
                    ));
                }
            }
            continue;
        }
        if let Some(rest) = stmt.strip_prefix("solve ") {
            let toks: Vec<_> = rest.split_whitespace().collect();
            objective = Some(match toks.as_slice() {
                ["satisfy"] => CpObjective::Satisfy,
                ["minimize", name] => CpObjective::MinimizeVar(
                    *var_map.get(*name).ok_or("unknown minimization variable")?,
                ),
                ["maximize", name] => CpObjective::MaximizeVar(
                    *var_map.get(*name).ok_or("unknown maximization variable")?,
                ),
                _ => return Err(format!("unsupported solve directive '{rest}'")),
            });
            continue;
        }
        return Err(format!("unsupported FlatZinc statement '{stmt}'"));
    }
    let objective = objective.ok_or("missing FlatZinc solve directive")?;
    Ok(CpModel {
        names,
        lo,
        hi,
        constraints,
        objective,
    })
}

/// Solve a parsed FlatZinc `.fzn` model and return standard ZZ Solver `Solution` JSON!
pub fn solve(model: &CpModel, time_limit: Option<Duration>) -> Solution {
    let sol = solve_cp_portfolio(model, time_limit, 0);
    let mut decisions = BTreeMap::new();
    for (name, &val) in model.names.iter().zip(&sol.values) {
        if !name.starts_with('$') {
            decisions.insert(name.clone(), val as f64);
        }
    }
    let objectives = sol.objective.map_or_else(Vec::new, |v| vec![v as f64]);
    Solution {
        status: sol.status,
        objectives,
        violation: if matches!(sol.status, Status::Optimal | Status::Feasible) {
            0.0
        } else {
            1.0
        },
        decisions,
        method: "fzn-cp-lcg",
        probes: sol.conflicts.max(1),
        incremental_nodes: sol.sat_vars_allocated as u64,
        lower_bound: None,
        proof_nodes: Some(sol.conflicts),
        learned_conflicts: Some(sol.conflicts),
        repairs: None,
        starts: 1,
        seed: 0,
    }
}
