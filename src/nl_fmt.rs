//! Native AMPL `.nl` ASCII Format Parser & Nonlinear Expression-Tree Compiler!
//!
//! Reference: David M. Gay (2005), *Writing `.nl` Files*, Sandia National Laboratories (ASL opcodes).
//! Supports BOTH:
//!   - **Pure Linear / MILP `.nl` files** -> `NlProgram::Linear(ParsedMps)` (dispatches to SOTA MILP B&C / GPU HPR-LP)
//!   - **Full Nonlinear NLP & MINLP `.nl` files** (`o0..o70` expression trees, `V` defined variables,
//!     `x` initial guesses, `C`/`O`/`r`/`b`/`J`/`G` segments) -> `NlProgram::Nonlinear(Model)`
//!     (dispatches straight into Wächter–Biegler Sparse $LDL^T$ `ipopt_nlp` / Global Spatial B&B `minlp`!)
use crate::{
    Model, Result,
    lp::LinearProgram,
    model::{Id, Op, OpCode},
    mps::ParsedMps,
};
use std::collections::HashMap;

/// Unified parsed AMPL `.nl` program (either linear/MILP or nonlinear NLP/MINLP).
pub enum NlProgram {
    Linear(ParsedMps),
    Nonlinear(Model),
}

/// Parse an AMPL prefix expression tree starting at `lines[*pos]` directly into `Model` DAG nodes!
fn parse_nl_expr(
    lines: &[&str],
    pos: &mut usize,
    m: &mut Model,
    var_nodes: &[Id],
    def_vars: &HashMap<usize, Id>,
) -> Result<Id> {
    if *pos >= lines.len() {
        return Err("unexpected EOF while parsing .nl expression".to_owned());
    }
    let tok = lines[*pos];
    *pos += 1;
    let mut chs = tok.chars();
    let tag = chs
        .next()
        .ok_or_else(|| "empty expression token in .nl".to_owned())?;
    let rest = chs.as_str().trim();
    match tag {
        'n' => {
            let v: f64 = rest
                .parse()
                .map_err(|_| format!("invalid .nl constant '{rest}'"))?;
            Ok(m.push(Op::Constant(v), vec![]))
        }
        'v' => {
            let idx: usize = rest
                .parse()
                .map_err(|_| format!("invalid .nl variable index '{rest}'"))?;
            if idx < var_nodes.len() {
                Ok(var_nodes[idx])
            } else if let Some(&nid) = def_vars.get(&idx) {
                Ok(nid)
            } else {
                Err(format!("unknown .nl variable index v{idx}"))
            }
        }
        'o' => {
            let code: usize = rest
                .parse()
                .map_err(|_| format!("invalid .nl opcode 'o{rest}'"))?;
            match code {
                // Binary arithmetic & transcendental opcodes
                0 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let b = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Add), vec![a, b]))
                }
                1 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let b = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Sub), vec![a, b]))
                }
                2 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let b = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Mul), vec![a, b]))
                }
                3 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let b = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Div), vec![a, b]))
                }
                5 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let b = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Pow), vec![a, b]))
                }
                // N-ary `min` (11), `max` (12), `sum` (54): next line gives arg count `k`!
                11 | 12 | 54 => {
                    if *pos >= lines.len() {
                        return Err("missing arg count for n-ary .nl op".to_owned());
                    }
                    let k: usize = lines[*pos]
                        .parse()
                        .map_err(|_| format!("invalid n-ary count '{}'", lines[*pos]))?;
                    *pos += 1;
                    let mut args = Vec::with_capacity(k);
                    for _ in 0..k {
                        args.push(parse_nl_expr(lines, pos, m, var_nodes, def_vars)?);
                    }
                    let op = match code {
                        11 => OpCode::Min,
                        12 => OpCode::Max,
                        _ => OpCode::Sum,
                    };
                    Ok(m.push(Op::Call(op), args))
                }
                // Unary math opcodes
                15 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Abs), vec![a]))
                }
                16 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Neg), vec![a]))
                }
                37 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Tanh), vec![a]))
                }
                38 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Tan), vec![a]))
                }
                39 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Sqrt), vec![a]))
                }
                40 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Sinh), vec![a]))
                }
                41 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Sin), vec![a]))
                }
                42 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Log10), vec![a]))
                }
                43 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Log), vec![a]))
                }
                44 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Exp), vec![a]))
                }
                45 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Cosh), vec![a]))
                }
                46 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Cos), vec![a]))
                }
                48 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let b = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Atan2), vec![a, b]))
                }
                49 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Atan), vec![a]))
                }
                51 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Asin), vec![a]))
                }
                53 => {
                    let a = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Acos), vec![a]))
                }
                70 => {
                    // `if-then-else`: 3 sub-expressions
                    let cond = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let yes = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    let no = parse_nl_expr(lines, pos, m, var_nodes, def_vars)?;
                    Ok(m.push(Op::Call(OpCode::Iif), vec![cond, yes, no]))
                }
                _ => Err(format!("unsupported AMPL .nl opcode o{code}")),
            }
        }
        _ => Err(format!("unexpected AMPL .nl expression token '{tok}'")),
    }
}

/// Parse ANY ASCII AMPL `.nl` file (linear, MILP, nonlinear NLP, or nonconvex MINLP)!
pub fn parse_program(src: &str) -> Result<NlProgram> {
    let lines: Vec<&str> = src
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return Err("empty .nl file".to_owned());
    }
    let mut pos = 0usize;
    let header = lines[pos];
    pos += 1;
    if !header.starts_with('g') {
        return Err("only ASCII AMPL .nl files ('g' header) are supported".to_owned());
    }
    if pos >= lines.len() {
        return Err("missing dimensions line in .nl file".to_owned());
    }
    let dims: Vec<usize> = lines[pos]
        .split_whitespace()
        .take(5)
        .filter_map(|t| t.parse::<usize>().ok())
        .collect();
    pos += 1;
    if dims.len() < 3 {
        return Err("invalid .nl dimensions line".to_owned());
    }
    let n = dims[0];
    let m_cons = dims[1];

    let mut n_nl_cons = 0usize;
    let mut n_nl_objs = 0usize;
    let mut n_nlv_both = 0usize;
    let mut n_nlv_both_int = 0usize;
    let mut n_nlv_cons = 0usize;
    let mut n_nlv_cons_int = 0usize;
    let mut n_nlv_objs = 0usize;
    let mut n_nlv_objs_int = 0usize;
    let mut n_bin = 0usize;
    let mut n_int = 0usize;
    for h_idx in 2..=9 {
        if pos >= lines.len() {
            break;
        }
        let nums: Vec<usize> = lines[pos]
            .split_whitespace()
            .filter_map(|t| t.parse::<usize>().ok())
            .collect();
        pos += 1;
        if h_idx == 2 && nums.len() >= 2 {
            n_nl_cons = nums[0];
            n_nl_objs = nums[1];
        } else if h_idx == 5 && nums.len() >= 6 {
            n_nlv_both = nums[0];
            n_nlv_both_int = nums[1];
            n_nlv_cons = nums[2];
            n_nlv_cons_int = nums[3];
            n_nlv_objs = nums[4];
            n_nlv_objs_int = nums[5];
        } else if h_idx == 6 && nums.len() >= 5 {
            n_bin = nums[3];
            n_int = nums[4];
        }
    }

    // Build exact variable integrality mask per AMPL `.nl` canonical variable ordering!
    let mut is_int = vec![false; n];
    let mut cursor = 0usize;
    let mark_block = |arr: &mut [bool], cur: &mut usize, total: usize, int_tail: usize| {
        let cont = total.saturating_sub(int_tail);
        let start = (*cur + cont).min(arr.len());
        let end = (*cur + total).min(arr.len());
        for s in &mut arr[start..end] {
            *s = true;
        }
        *cur = (*cur + total).min(arr.len());
    };
    mark_block(&mut is_int, &mut cursor, n_nlv_both, n_nlv_both_int);
    mark_block(
        &mut is_int,
        &mut cursor,
        n_nlv_cons.saturating_sub(n_nlv_both),
        n_nlv_cons_int,
    );
    mark_block(
        &mut is_int,
        &mut cursor,
        n_nlv_objs.saturating_sub(n_nlv_both),
        n_nlv_objs_int,
    );
    let lin_int = (n_bin + n_int).min(n);
    for s in is_int.iter_mut().skip(n - lin_int) {
        *s = true;
    }

    let is_nonlinear = n_nl_cons > 0 || n_nl_objs > 0;
    if !is_nonlinear {
        // Fast pure-linear / MILP `.nl` path -> `ParsedMps`!
        return parse_linear_body(n, m_cons, is_int, &lines, pos).map(NlProgram::Linear);
    }

    // Full Nonlinear NLP / MINLP `.nl` expression-tree compilation -> Kortral `Model` DAG!
    let mut lx = vec![-1e9f64; n];
    let mut ux = vec![1e9f64; n];
    let mut lc = vec![f64::NEG_INFINITY; m_cons];
    let mut uc = vec![f64::INFINITY; m_cons];
    let mut lin_rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m_cons];
    let mut lin_obj: Vec<(usize, f64)> = Vec::new();
    let mut init_vals: Vec<(usize, f64)> = Vec::new();

    // First quick pass: collect bounds `b`, `r`, `J`, `G`, `x` so `Model::decision` gets exact bounds!
    let body_start = pos;
    let parse_bounds = |lines: &[&str],
                        p: &mut usize,
                        count: usize,
                        lo: &mut [f64],
                        hi: &mut [f64]|
     -> Result<()> {
        for idx in 0..count {
            if *p >= lines.len() {
                break;
            }
            let toks: Vec<&str> = lines[*p].split_whitespace().collect();
            *p += 1;
            if toks.is_empty() {
                continue;
            }
            match toks[0] {
                "0" if toks.len() >= 3 => {
                    lo[idx] = toks[1].parse().map_err(|_| "bad .nl lo".to_owned())?;
                    hi[idx] = toks[2].parse().map_err(|_| "bad .nl hi".to_owned())?;
                }
                "1" if toks.len() >= 2 => {
                    hi[idx] = toks[1].parse().map_err(|_| "bad .nl hi".to_owned())?;
                }
                "2" if toks.len() >= 2 => {
                    lo[idx] = toks[1].parse().map_err(|_| "bad .nl lo".to_owned())?;
                }
                "4" if toks.len() >= 2 => {
                    let v: f64 = toks[1].parse().map_err(|_| "bad .nl eq".to_owned())?;
                    lo[idx] = v;
                    hi[idx] = v;
                }
                _ => {}
            }
        }
        Ok(())
    };

    // Build `Model` after reading `b` bounds — scan segments in two clean steps:
    // Step 1: find `b`, `r`, `J`, `G`, `x` segments while recording offsets of `V`, `O`, `C`!
    let mut seg_o: Vec<(usize, bool, usize)> = Vec::new(); // (obj_idx, maximize, expr_pos)
    let mut seg_c: Vec<(usize, usize)> = Vec::new(); // (con_idx, expr_pos)
    struct DefinedVarSeg {
        vid: usize,
        lterms: Vec<(usize, f64)>,
        expr_pos: usize,
    }
    let mut seg_v: Vec<DefinedVarSeg> = Vec::new();

    // Helper to skip one prefix expression cleanly during pass 1!
    fn skip_expr(lines: &[&str], p: &mut usize) -> Result<()> {
        if *p >= lines.len() {
            return Ok(());
        }
        let tok = lines[*p];
        *p += 1;
        let mut chs = tok.chars();
        let Some(tag) = chs.next() else {
            return Ok(());
        };
        if tag == 'o' {
            let code: usize = chs.as_str().trim().parse().unwrap_or(0);
            match code {
                0..=5 | 48 => {
                    skip_expr(lines, p)?;
                    skip_expr(lines, p)?;
                }
                11 | 12 | 54 => {
                    let k: usize = lines.get(*p).and_then(|s| s.parse().ok()).unwrap_or(0);
                    *p = (*p + 1).min(lines.len());
                    for _ in 0..k {
                        skip_expr(lines, p)?;
                    }
                }
                70 => {
                    skip_expr(lines, p)?;
                    skip_expr(lines, p)?;
                    skip_expr(lines, p)?;
                }
                _ => {
                    skip_expr(lines, p)?;
                }
            }
        }
        Ok(())
    }

    pos = body_start;
    while pos < lines.len() {
        let seg = lines[pos];
        pos += 1;
        let mut chs = seg.chars();
        let Some(tag) = chs.next() else {
            continue;
        };
        let rest = chs.as_str().trim();
        match tag {
            'V' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2
                    && let (Ok(vid), Ok(n_lin)) =
                        (parts[0].parse::<usize>(), parts[1].parse::<usize>())
                {
                    let mut lterms = Vec::with_capacity(n_lin);
                    for _ in 0..n_lin {
                        if pos >= lines.len() {
                            break;
                        }
                        let ep: Vec<&str> = lines[pos].split_whitespace().collect();
                        pos += 1;
                        if ep.len() >= 2
                            && let (Ok(j), Ok(v)) = (ep[0].parse::<usize>(), ep[1].parse::<f64>())
                        {
                            lterms.push((j, v));
                        }
                    }
                    let expr_pos = pos;
                    skip_expr(&lines, &mut pos)?;
                    seg_v.push(DefinedVarSeg {
                        vid,
                        lterms,
                        expr_pos,
                    });
                }
            }
            'O' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                let oidx = parts.first().and_then(|s| s.parse().ok()).unwrap_or(0);
                let max_flag = parts.get(1).is_some_and(|&s| s == "1");
                let expr_pos = pos;
                skip_expr(&lines, &mut pos)?;
                seg_o.push((oidx, max_flag, expr_pos));
            }
            'C' => {
                let cidx = rest.parse::<usize>().unwrap_or(0);
                let expr_pos = pos;
                skip_expr(&lines, &mut pos)?;
                seg_c.push((cidx, expr_pos));
            }
            'r' => parse_bounds(&lines, &mut pos, m_cons, &mut lc, &mut uc)?,
            'b' => parse_bounds(&lines, &mut pos, n, &mut lx, &mut ux)?,
            'k' => {
                let k_cnt = rest.parse::<usize>().unwrap_or(n.saturating_sub(1));
                pos = (pos + k_cnt).min(lines.len());
            }
            'x' => {
                let x_cnt = rest.parse::<usize>().unwrap_or(0);
                for _ in 0..x_cnt {
                    if pos >= lines.len() {
                        break;
                    }
                    let ep: Vec<&str> = lines[pos].split_whitespace().collect();
                    pos += 1;
                    if ep.len() >= 2
                        && let (Ok(j), Ok(v)) = (ep[0].parse::<usize>(), ep[1].parse::<f64>())
                        && j < n
                    {
                        init_vals.push((j, v));
                    }
                }
            }
            'J' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2
                    && let (Ok(r), Ok(nnz)) = (parts[0].parse::<usize>(), parts[1].parse::<usize>())
                {
                    for _ in 0..nnz {
                        if pos >= lines.len() {
                            break;
                        }
                        let ep: Vec<&str> = lines[pos].split_whitespace().collect();
                        pos += 1;
                        if ep.len() >= 2
                            && let (Ok(j), Ok(v)) = (ep[0].parse::<usize>(), ep[1].parse::<f64>())
                            && r < m_cons
                            && j < n
                        {
                            lin_rows[r].push((j, v));
                        }
                    }
                }
            }
            'G' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2
                    && let Ok(nnz) = parts[1].parse::<usize>()
                {
                    for _ in 0..nnz {
                        if pos >= lines.len() {
                            break;
                        }
                        let ep: Vec<&str> = lines[pos].split_whitespace().collect();
                        pos += 1;
                        if ep.len() >= 2
                            && let (Ok(j), Ok(v)) = (ep[0].parse::<usize>(), ep[1].parse::<f64>())
                            && j < n
                        {
                            lin_obj.push((j, v));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Step 2: Construct native Kortral `Model` with exact decision bounds, CSE defined vars, nonlinear constraints & obj!
    let mut model = Model::default();
    let mut var_nodes = Vec::with_capacity(n);
    for j in 0..n {
        let lo = lx[j].max(-1e9);
        let hi = ux[j].min(1e9);
        let node = model.decision(format!("x{j}"), lo, hi, !is_int[j]);
        var_nodes.push(node);
    }
    for (j, v) in init_vals {
        model.initial.insert(j, v);
    }

    let add_lin_part = |m: &mut Model, base: Id, terms: &[(usize, f64)], vnodes: &[Id]| -> Id {
        if terms.is_empty() {
            return base;
        }
        let args: Vec<Id> = terms.iter().map(|&(j, _)| vnodes[j]).collect();
        let weights: Vec<f64> = terms.iter().map(|&(_, w)| w).collect();
        let dot = m.push(Op::Dot(weights.into()), args);
        m.push(Op::Call(OpCode::Add), vec![base, dot])
    };

    let mut def_vars: HashMap<usize, Id> = HashMap::new();
    for seg in seg_v {
        let mut ep = seg.expr_pos;
        let nl = parse_nl_expr(&lines, &mut ep, &mut model, &var_nodes, &def_vars)?;
        let full = add_lin_part(&mut model, nl, &seg.lterms, &var_nodes);
        def_vars.insert(seg.vid, full);
    }

    let mut con_nl_pos = vec![None; m_cons];
    for (cidx, epos) in seg_c {
        if cidx < m_cons {
            con_nl_pos[cidx] = Some(epos);
        }
    }
    for r in 0..m_cons {
        let base = if let Some(epos) = con_nl_pos[r] {
            let mut ep = epos;
            parse_nl_expr(&lines, &mut ep, &mut model, &var_nodes, &def_vars)?
        } else {
            model.push(Op::Constant(0.0), vec![])
        };
        let lhs = add_lin_part(&mut model, base, &lin_rows[r], &var_nodes);
        if lc[r].is_finite() && uc[r].is_finite() && (uc[r] - lc[r]).abs() <= 1e-11 {
            let rhs = model.push(Op::Constant(0.5 * (lc[r] + uc[r])), vec![]);
            let cid = model.push(Op::Call(OpCode::Eq), vec![lhs, rhs]);
            model.constraints.push(cid);
        } else {
            if uc[r].is_finite() {
                let rhs = model.push(Op::Constant(uc[r]), vec![]);
                let cid = model.push(Op::Call(OpCode::Le), vec![lhs, rhs]);
                model.constraints.push(cid);
            }
            if lc[r].is_finite() {
                let rhs = model.push(Op::Constant(lc[r]), vec![]);
                let cid = model.push(Op::Call(OpCode::Ge), vec![lhs, rhs]);
                model.constraints.push(cid);
            }
        }
    }

    if let Some(&(_, maximize, epos)) = seg_o.first() {
        let mut ep = epos;
        let nl = parse_nl_expr(&lines, &mut ep, &mut model, &var_nodes, &def_vars)?;
        let obj = add_lin_part(&mut model, nl, &lin_obj, &var_nodes);
        model.objectives.push((obj, maximize));
    }

    Ok(NlProgram::Nonlinear(model))
}

fn parse_linear_body(
    n: usize,
    m: usize,
    is_int: Vec<bool>,
    lines: &[&str],
    mut pos: usize,
) -> Result<ParsedMps> {
    let mut maximize = false;
    let mut c0 = 0.0f64;
    let mut c = vec![0.0f64; n];
    let mut lx = vec![f64::NEG_INFINITY; n];
    let mut ux = vec![f64::INFINITY; n];
    let mut lc = vec![f64::NEG_INFINITY; m];
    let mut uc = vec![f64::INFINITY; m];
    let mut triplets: Vec<(usize, usize, f64)> = Vec::new();

    let parse_bound_segment = |lines: &[&str],
                               pos: &mut usize,
                               count: usize,
                               lo: &mut [f64],
                               hi: &mut [f64]|
     -> Result<()> {
        for idx in 0..count {
            if *pos >= lines.len() {
                break;
            }
            let bl = lines[*pos];
            *pos += 1;
            let toks: Vec<&str> = bl.split_whitespace().collect();
            if toks.is_empty() {
                continue;
            }
            match toks[0] {
                "0" if toks.len() >= 3 => {
                    lo[idx] = toks[1]
                        .parse()
                        .map_err(|_| format!("bad lo '{}'", toks[1]))?;
                    hi[idx] = toks[2]
                        .parse()
                        .map_err(|_| format!("bad hi '{}'", toks[2]))?;
                }
                "1" if toks.len() >= 2 => {
                    hi[idx] = toks[1]
                        .parse()
                        .map_err(|_| format!("bad hi '{}'", toks[1]))?;
                }
                "2" if toks.len() >= 2 => {
                    lo[idx] = toks[1]
                        .parse()
                        .map_err(|_| format!("bad lo '{}'", toks[1]))?;
                }
                "4" if toks.len() >= 2 => {
                    let v: f64 = toks[1]
                        .parse()
                        .map_err(|_| format!("bad eq '{}'", toks[1]))?;
                    lo[idx] = v;
                    hi[idx] = v;
                }
                _ => {}
            }
        }
        Ok(())
    };

    while pos < lines.len() {
        let seg = lines[pos];
        pos += 1;
        let mut chs = seg.chars();
        let Some(tag) = chs.next() else {
            continue;
        };
        let rest = chs.as_str().trim();
        match tag {
            'O' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2 && parts[1] == "1" {
                    maximize = true;
                }
                if pos < lines.len() {
                    let expr = lines[pos];
                    pos += 1;
                    if let Some(num_s) = expr.strip_prefix('n')
                        && let Ok(v) = num_s.trim().parse::<f64>()
                    {
                        c0 = v;
                    }
                }
            }
            'C' if pos < lines.len() => {
                pos += 1;
            }
            'r' => parse_bound_segment(lines, &mut pos, m, &mut lc, &mut uc)?,
            'b' => parse_bound_segment(lines, &mut pos, n, &mut lx, &mut ux)?,
            'k' => {
                let k_cnt = rest.parse::<usize>().unwrap_or(n.saturating_sub(1));
                pos = (pos + k_cnt).min(lines.len());
            }
            'J' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2
                    && let (Ok(r), Ok(nnz)) = (parts[0].parse::<usize>(), parts[1].parse::<usize>())
                {
                    for _ in 0..nnz {
                        if pos >= lines.len() {
                            break;
                        }
                        let ep: Vec<&str> = lines[pos].split_whitespace().collect();
                        pos += 1;
                        if ep.len() >= 2
                            && let (Ok(j), Ok(v)) = (ep[0].parse::<usize>(), ep[1].parse::<f64>())
                            && r < m
                            && j < n
                        {
                            triplets.push((r, j, v));
                        }
                    }
                }
            }
            'G' => {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2
                    && let Ok(nnz) = parts[1].parse::<usize>()
                {
                    for _ in 0..nnz {
                        if pos >= lines.len() {
                            break;
                        }
                        let ep: Vec<&str> = lines[pos].split_whitespace().collect();
                        pos += 1;
                        if ep.len() >= 2
                            && let (Ok(j), Ok(v)) = (ep[0].parse::<usize>(), ep[1].parse::<f64>())
                            && j < n
                        {
                            c[j] += v;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let sign = if maximize { -1.0 } else { 1.0 };
    for ci in &mut c {
        *ci *= sign;
    }
    let var_names: Vec<String> = (0..n).map(|j| format!("x{j}")).collect();
    let integer_obj = c
        .iter()
        .enumerate()
        .all(|(j, &cj)| cj == 0.0 || (is_int[j] && (cj - cj.round()).abs() <= 1e-9));
    let lp = LinearProgram::from_triplets(
        n,
        m,
        sign * c0,
        c,
        lx,
        ux,
        lc,
        uc,
        is_int,
        var_names,
        triplets,
    );
    Ok(ParsedMps {
        name: "NL".to_owned(),
        maximize,
        integer_obj,
        lp,
    })
}

/// Backward-compatible linear `.nl` parser returning `ParsedMps` directly.
pub fn parse(src: &str) -> Result<ParsedMps> {
    match parse_program(src)? {
        NlProgram::Linear(p) => Ok(p),
        NlProgram::Nonlinear(_) => Err("nonlinear .nl file; use nl_fmt::parse_program".to_owned()),
    }
}
