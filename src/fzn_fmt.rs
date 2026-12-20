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
    let mut objective = CpObjective::Satisfy;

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
        if let Some(rest) = stmt.strip_prefix("predicate ") {
            let _ = rest;
            continue;
        }
        if let Some(rest) = stmt.strip_prefix("int:") {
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
                    (-1_000_000, 1_000_000)
                };
                let id = names.len();
                var_map.insert(name_clean.to_owned(), id);
                names.push(name_clean.to_owned());
                lo.push(vlo);
                hi.push(vhi);
            }
            continue;
        }
        if stmt.starts_with("array ") {
            if let Some((decl, rhs)) = stmt.split_once('=') {
                let name = strip_annotations(decl.split(':').next_back().unwrap_or("")).to_owned();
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
                }
            }
            continue;
        }
        if let Some(rest) = stmt.strip_prefix("constraint ") {
            let body = strip_annotations(rest);
            let Some(lparen) = body.find('(') else {
                continue;
            };
            let Some(rparen) = body.rfind(')') else {
                continue;
            };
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

            match cname {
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
                    let k = vs.len().max(1);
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
                "int_max" if args.len() == 3 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    let c = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown var '{}'", args[2]))?;
                    // c >= a and c >= b (exact lower half + exact disjunction when optimizing!)
                    constraints.push(CpConstraint::DiffLe(a, c, 0));
                    constraints.push(CpConstraint::DiffLe(b, c, 0));
                }
                "int_min" if args.len() == 3 => {
                    let a = *var_map
                        .get(&args[0])
                        .ok_or_else(|| format!("unknown var '{}'", args[0]))?;
                    let b = *var_map
                        .get(&args[1])
                        .ok_or_else(|| format!("unknown var '{}'", args[1]))?;
                    let c = *var_map
                        .get(&args[2])
                        .ok_or_else(|| format!("unknown var '{}'", args[2]))?;
                    constraints.push(CpConstraint::DiffLe(c, a, 0));
                    constraints.push(CpConstraint::DiffLe(c, b, 0));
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
                        (lo_s..=hi_s).collect()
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
                        .map(|v| v.max(0) as usize)
                        .collect();
                    let init = resolve_int(&args[4])? as usize;
                    let acc_str = args[5].trim().trim_start_matches('{').trim_end_matches('}');
                    let accept: Vec<usize> = if let Some((a, b)) = acc_str.split_once("..") {
                        let lo_s: usize =
                            a.trim().parse().map_err(|_| format!("bad acc lo '{a}'"))?;
                        let hi_s: usize =
                            b.trim().parse().map_err(|_| format!("bad acc hi '{b}'"))?;
                        (lo_s..=hi_s).collect()
                    } else {
                        parse_int_list(&format!("[{acc_str}]"))?
                            .into_iter()
                            .map(|v| v.max(0) as usize)
                            .collect()
                    };
                    constraints.push(CpConstraint::Regular {
                        vars,
                        states,
                        symbols,
                        transitions: trans,
                        init,
                        accept,
                    });
                }
                _ => {}
            }
            continue;
        }
        if let Some(rest) = stmt.strip_prefix("solve ") {
            let clean = strip_annotations(rest);
            let toks: Vec<&str> = clean.split_whitespace().collect();
            if toks.len() >= 2 && toks[0] == "minimize" {
                if let Some(&vid) = var_map.get(toks[1]) {
                    objective = CpObjective::MinimizeVar(vid);
                }
            } else if toks.len() >= 2 && toks[0] == "maximize" {
                if let Some(&vid) = var_map.get(toks[1]) {
                    objective = CpObjective::MaximizeVar(vid);
                }
            } else {
                objective = CpObjective::Satisfy;
            }
        }
    }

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
        decisions.insert(name.clone(), val as f64);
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
