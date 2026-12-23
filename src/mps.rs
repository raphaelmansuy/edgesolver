//! Standard free-format MPS parser for LP and MILP benchmarks.
//! Supports NAME, OBJSENSE, ROWS (N/E/L/G), COLUMNS (with INTORG/INTEND markers),
//! RHS, RANGES, BOUNDS (LO/UP/FX/FR/MI/PL/BV/LI/UI), INDICATORS (IF), and ENDATA.
use crate::{
    Result,
    search::{
        Status,
        lp::{LinearProgram, make_deadline},
        mip::{default_method, solve_profiled},
    },
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowKind {
    Obj,
    Eq,
    Le,
    Ge,
}

#[derive(Debug, Serialize)]
pub struct MpsSolution {
    pub name: String,
    pub status: Status,
    pub objective: Option<f64>,
    pub dual_bound: Option<f64>,
    pub gap: Option<f64>,
    pub violation: f64,
    pub method: &'static str,
    pub vars: usize,
    pub constraints: usize,
    pub nodes: u64,
    pub lp_iters: u64,
    pub fj_moves: u64,
    /// Sparse recession direction, paired with a feasible point in decisions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbounded_ray: Option<BTreeMap<String, f64>>,
    pub decisions: BTreeMap<String, f64>,
}

pub struct ParsedMps {
    pub name: String,
    pub maximize: bool,
    pub integer_obj: bool,
    pub lp: LinearProgram,
}

fn objective_sense(value: &str, line: usize) -> Result<bool> {
    match value.to_ascii_uppercase().as_str() {
        "MAX" | "MAXIMIZE" => Ok(true),
        "MIN" | "MINIMIZE" => Ok(false),
        _ => Err(format!("MPS line {line}: invalid objective sense {value}")),
    }
}

/// Parse an MPS file into a `LinearProgram` (internal minimization sense).
pub fn parse(src: &str) -> Result<ParsedMps> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Sec {
        None,
        ObjSense,
        Rows,
        Columns,
        Rhs,
        Ranges,
        Bounds,
        Indicators,
    }

    let mut name = String::from("unnamed");
    let mut sense = None;
    let mut sec = Sec::None;

    let mut obj_rhs = 0.0;
    let mut obj_row: Option<String> = None;
    let mut row_map: HashMap<&str, usize> = HashMap::new();
    let mut row_kind: Vec<RowKind> = Vec::new();

    let mut col_map: HashMap<&str, usize> = HashMap::new();
    let mut col_names: Vec<String> = Vec::new();
    let mut col_int: Vec<bool> = Vec::new();
    let mut col_obj: Vec<f64> = Vec::new();
    let mut triplets: Vec<(usize, usize, f64)> = Vec::new();

    let mut rhs_name: Option<String> = None;
    let mut rhs: Vec<f64> = Vec::new();

    let mut range_name: Option<String> = None;
    let mut ranges: Vec<Option<f64>> = Vec::new();

    let mut bound_name: Option<String> = None;
    let mut lx: Vec<f64> = Vec::new();
    let mut ux: Vec<f64> = Vec::new();
    let mut bound_set: Vec<bool> = Vec::new();
    // Indicator constraints: `(row_idx, bin_col_idx, trigger_val: bool, line_no)`.
    let mut indicators: Vec<(usize, usize, bool, usize)> = Vec::new();

    let mut in_int_block = false;
    // Borrow symbol keys from the source. Reuse card storage across records,
    // allowing long free-format cards as well as conventional two-pair ones.
    let mut tokens = Vec::with_capacity(5);
    let mut last_column: Option<(&str, usize)> = None;
    let ascii = src.is_ascii() && !src.as_bytes().contains(&0x0b);

    for (line_no, raw) in src.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('*') {
            continue;
        }
        if sec == Sec::ObjSense {
            sense = Some(objective_sense(line.trim(), line_no + 1)?);
            sec = Sec::None;
            continue;
        }
        // Section header starts in column 0 without leading whitespace.
        if !line.starts_with(' ') && !line.starts_with('\t') {
            let mut parts = line.split_whitespace();
            let head = parts.next().unwrap_or("");
            match head {
                "NAME" => {
                    if let Some(n) = parts.next() {
                        name = n.to_string();
                    }
                    sec = Sec::None;
                }
                "OBJSENSE" => {
                    if sense.is_some() || !matches!(sec, Sec::None) {
                        return Err(format!(
                            "MPS line {}: duplicate or misplaced OBJSENSE",
                            line_no + 1
                        ));
                    }
                    let value = line[head.len()..].trim();
                    if value.is_empty() {
                        sec = Sec::ObjSense;
                    } else {
                        sense = Some(objective_sense(value, line_no + 1)?);
                    }
                }
                "ROWS" => sec = Sec::Rows,
                "COLUMNS" => {
                    sec = Sec::Columns;
                    rhs.resize(row_kind.len(), 0.0);
                    ranges.resize(row_kind.len(), None);
                }
                "RHS" => sec = Sec::Rhs,
                "RANGES" => sec = Sec::Ranges,
                "BOUNDS" => {
                    sec = Sec::Bounds;
                    lx.resize(col_names.len(), 0.0);
                    ux.resize(col_names.len(), f64::INFINITY);
                    bound_set.resize(col_names.len(), false);
                }
                "INDICATORS" => sec = Sec::Indicators,
                "ENDATA" => break,
                _ => return Err(format!("MPS line {}: unknown section {head}", line_no + 1)),
            }
            continue;
        }

        tokens.clear();
        if ascii {
            tokens.extend(line.split_ascii_whitespace());
        } else {
            tokens.extend(line.split_whitespace());
        }
        if tokens.is_empty() {
            continue;
        }
        match sec {
            Sec::ObjSense => unreachable!("handled before section headers"),
            Sec::Rows => {
                if tokens.len() < 2 {
                    return Err(format!("MPS line {}: invalid ROW", line_no + 1));
                }
                let kind = match tokens[0] {
                    "N" => RowKind::Obj,
                    "E" => RowKind::Eq,
                    "L" => RowKind::Le,
                    "G" => RowKind::Ge,
                    other => {
                        return Err(format!(
                            "MPS line {}: unknown row type {other}",
                            line_no + 1
                        ));
                    }
                };
                if kind == RowKind::Obj {
                    if obj_row.is_none() {
                        obj_row = Some(tokens[1].to_string());
                    }
                } else {
                    let id = row_kind.len();
                    row_map.insert(tokens[1], id);
                    row_kind.push(kind);
                }
            }
            Sec::Columns => {
                if tokens.len() >= 3 && tokens[1] == "'MARKER'" {
                    if tokens[2] == "'INTORG'" {
                        in_int_block = true;
                    } else if tokens[2] == "'INTEND'" {
                        in_int_block = false;
                    }
                    continue;
                }
                if tokens.len() < 3 || tokens.len().is_multiple_of(2) {
                    return Err(format!("MPS line {}: invalid COLUMNS entry", line_no + 1));
                }
                let col_name = tokens[0];
                let j = if let Some((_, id)) = last_column.filter(|&(key, _)| key == col_name) {
                    id
                } else if let Some(&id) = col_map.get(col_name) {
                    id
                } else {
                    let id = col_names.len();
                    col_map.insert(col_name, id);
                    col_names.push(col_name.to_string());
                    col_int.push(false);
                    col_obj.push(0.0);
                    id
                };
                last_column = Some((col_name, j));
                col_int[j] |= in_int_block;
                let mut k = 1;
                while k + 1 < tokens.len() {
                    let rname = tokens[k];
                    let val: f64 = tokens[k + 1].parse().map_err(|_| {
                        format!("MPS line {}: invalid float {}", line_no + 1, tokens[k + 1])
                    })?;
                    if !val.is_finite() {
                        return Err(format!("MPS line {}: nonfinite coefficient", line_no + 1));
                    }
                    if obj_row.as_deref() == Some(rname) {
                        col_obj[j] += val;
                    } else if let Some(&r) = row_map.get(rname) {
                        triplets.push((r, j, val));
                    }
                    k += 2;
                }
            }
            Sec::Rhs => {
                if tokens.len() < 2 {
                    continue;
                }
                // Handle both named RHS (`RHS1 ROW VAL`) and unnamed RHS (`ROW VAL`).
                let start = if tokens.len().is_multiple_of(2) {
                    0
                } else {
                    let rname = tokens[0];
                    if let Some(ref first) = rhs_name {
                        if first != rname {
                            continue;
                        }
                    } else {
                        rhs_name = Some(rname.to_string());
                    }
                    1
                };
                let mut k = start;
                while k + 1 < tokens.len() {
                    let rname = tokens[k];
                    let val: f64 = tokens[k + 1].parse().map_err(|_| {
                        format!("MPS line {}: invalid RHS {}", line_no + 1, tokens[k + 1])
                    })?;
                    if !val.is_finite() {
                        return Err(format!("MPS line {}: nonfinite coefficient", line_no + 1));
                    }
                    if obj_row.as_deref() == Some(rname) {
                        obj_rhs = val;
                    } else if let Some(&r) = row_map.get(rname) {
                        rhs[r] = val;
                    }
                    k += 2;
                }
            }
            Sec::Ranges => {
                if tokens.len() < 2 {
                    continue;
                }
                let start = if tokens.len().is_multiple_of(2) {
                    0
                } else {
                    let rname = tokens[0];
                    if let Some(ref first) = range_name {
                        if first != rname {
                            continue;
                        }
                    } else {
                        range_name = Some(rname.to_string());
                    }
                    1
                };
                let mut k = start;
                while k + 1 < tokens.len() {
                    let rname = tokens[k];
                    let val: f64 = tokens[k + 1].parse().map_err(|_| {
                        format!("MPS line {}: invalid RANGE {}", line_no + 1, tokens[k + 1])
                    })?;
                    if !val.is_finite() {
                        return Err(format!("MPS line {}: nonfinite coefficient", line_no + 1));
                    }
                    if let Some(&r) = row_map.get(rname) {
                        ranges[r] = Some(val);
                    }
                    k += 2;
                }
            }
            Sec::Bounds => {
                // The optional set and a variable may have the same name.
                // Distinguish them by record arity, never by symbol lookup.
                let btype = tokens[0];
                let valued = match btype {
                    "LO" | "UP" | "FX" | "LI" | "UI" => true,
                    "FR" | "MI" | "PL" | "BV" => false,
                    _ => {
                        return Err(format!(
                            "MPS line {}: unknown bound type {btype}",
                            line_no + 1
                        ));
                    }
                };
                let (set, col) = match (valued, &tokens[1..]) {
                    (true, [col, _]) | (false, [col]) => ("", *col),
                    (true, [set, col, _]) | (false, [set, col]) => (*set, *col),
                    // Some fixed-field writers pad bound cards with a
                    // numeric field. Accept only unambiguous canonical
                    // placeholders, preserving the short named-set form.
                    (false, [set, col, v])
                        if matches!(
                            (btype, v.parse::<f64>()),
                            ("FR" | "PL" | "MI", Ok(0.)) | ("BV", Ok(1.))
                        ) =>
                    {
                        (*set, *col)
                    }
                    _ => return Err(format!("MPS line {}: invalid {btype} bound", line_no + 1)),
                };
                if bound_name.get_or_insert_with(|| set.to_owned()) != set {
                    continue;
                }
                let &j = col_map.get(col).ok_or_else(|| {
                    format!("MPS line {}: unknown bound column {col}", line_no + 1)
                })?;
                let value = || {
                    tokens[tokens.len() - 1]
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("MPS line {}: invalid bound value", line_no + 1))
                };
                match btype {
                    "LO" | "LI" => lx[j] = value()?,
                    "UP" | "UI" => {
                        ux[j] = value()?;
                        if !bound_set[j] && ux[j] < 0. && btype == "UP" {
                            lx[j] = f64::NEG_INFINITY;
                        }
                    }
                    "FX" => {
                        lx[j] = value()?;
                        ux[j] = lx[j];
                    }
                    "FR" => {
                        lx[j] = f64::NEG_INFINITY;
                        ux[j] = f64::INFINITY;
                    }
                    "MI" => lx[j] = f64::NEG_INFINITY,
                    "PL" => ux[j] = f64::INFINITY,
                    "BV" => {
                        lx[j] = 0.0;
                        ux[j] = 1.0;
                    }
                    _ => unreachable!("bound type validated above"),
                }
                col_int[j] |= matches!(btype, "BV" | "LI" | "UI");
                bound_set[j] = true;
            }
            Sec::Indicators => {
                // Standard MPS INDICATORS record: `IF <row_name> <bin_col_name> <0|1>`
                if tokens.len() != 4 || tokens[0] != "IF" {
                    return Err(format!(
                        "MPS line {}: invalid INDICATORS entry (expected `IF ROW COL 0|1`)",
                        line_no + 1
                    ));
                }
                let &r = row_map.get(tokens[1]).ok_or_else(|| {
                    format!(
                        "MPS line {}: unknown indicator row {}",
                        line_no + 1,
                        tokens[1]
                    )
                })?;
                let &j = col_map.get(tokens[2]).ok_or_else(|| {
                    format!(
                        "MPS line {}: unknown indicator column {}",
                        line_no + 1,
                        tokens[2]
                    )
                })?;
                let trig = match tokens[3] {
                    "0" => false,
                    "1" => true,
                    other => {
                        return Err(format!(
                            "MPS line {}: invalid indicator trigger {other} (expected 0 or 1)",
                            line_no + 1
                        ));
                    }
                };
                indicators.push((r, j, trig, line_no + 1));
            }
            Sec::None => {}
        }
    }

    if sec == Sec::ObjSense {
        return Err("MPS: missing objective sense".into());
    }
    let maximize = sense.unwrap_or(false);
    let n = col_names.len();
    let m = row_kind.len();
    if lx.is_empty() {
        lx = vec![0.0; n];
        ux = vec![f64::INFINITY; n];
    }
    // Standard MPS convention: INTORG columns without explicit upper bound default to [0, 1] unless bounded.
    for j in 0..n {
        if col_int[j] && !bound_set.get(j).copied().unwrap_or(false) && ux[j].is_infinite() {
            ux[j] = 1.0;
        }
    }

    let mut lc = vec![f64::NEG_INFINITY; m];
    let mut uc = vec![f64::INFINITY; m];
    for i in 0..m {
        let b = rhs.get(i).copied().unwrap_or(0.0);
        let rng = ranges.get(i).copied().flatten();
        match row_kind[i] {
            RowKind::Eq => {
                if let Some(r) = rng {
                    if r >= 0.0 {
                        lc[i] = b;
                        uc[i] = b + r;
                    } else {
                        lc[i] = b + r;
                        uc[i] = b;
                    }
                } else {
                    lc[i] = b;
                    uc[i] = b;
                }
            }
            RowKind::Le => {
                uc[i] = b;
                if let Some(r) = rng {
                    lc[i] = b - r.abs();
                }
            }
            RowKind::Ge => {
                lc[i] = b;
                if let Some(r) = rng {
                    uc[i] = b + r.abs();
                }
            }
            RowKind::Obj => {}
        }
    }

    let mut m_final = m;
    if !indicators.is_empty() {
        // Exact finite-activity Big-M indicator linearization (`IF row y trig`):
        // Rejects non-binary indicators, duplicate indicators on the same row, or rows with
        // infinite inactive worst-case activity rather than silently dropping constraints!
        let mut seen_ind_row = vec![false; m];
        for &(r, yj, _trig, ln) in &indicators {
            if seen_ind_row[r] {
                return Err(format!(
                    "MPS line {ln}: multiple indicators attached to row {r} are unsupported"
                ));
            }
            seen_ind_row[r] = true;
            if !col_int[yj] || lx[yj] < -1e-9 || ux[yj] > 1.0 + 1e-9 {
                return Err(format!(
                    "MPS line {ln}: indicator column {} must be binary in [0, 1]",
                    col_names[yj]
                ));
            }
        }
        // Build merged per-row term lists ONLY for indicator rows (`O(nnz)` single scan!).
        let mut row_terms: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        for &(r, j, v) in &triplets {
            if seen_ind_row[r] {
                row_terms[r].push((j, v));
            }
        }
        for terms in &mut row_terms {
            if terms.len() > 1 {
                terms.sort_unstable_by_key(|&(j, _)| j);
                let mut merged: Vec<(usize, f64)> = Vec::with_capacity(terms.len());
                for &(j, v) in terms.iter() {
                    if let Some(last) = merged.last_mut()
                        && last.0 == j
                    {
                        last.1 += v;
                    } else {
                        merged.push((j, v));
                    }
                }
                *terms = merged;
            }
        }

        for &(r, yj, trig, ln) in &indicators {
            let inactive_y = if trig { 0.0 } else { 1.0 };
            let mut m_max = 0.0f64;
            let mut m_min = 0.0f64;
            for &(j, a) in &row_terms[r] {
                if a == 0.0 {
                    continue;
                }
                if j == yj {
                    let t = a * inactive_y;
                    m_max += t;
                    m_min += t;
                } else {
                    let (lo_t, hi_t) = if a > 0.0 {
                        (a * lx[j], a * ux[j])
                    } else {
                        (a * ux[j], a * lx[j])
                    };
                    m_max += hi_t;
                    m_min += lo_t;
                }
            }
            let has_lo = lc[r].is_finite();
            let has_hi = uc[r].is_finite();
            if has_hi && !m_max.is_finite() {
                return Err(format!(
                    "MPS line {ln}: indicator row {r} upper side has unbounded inactive activity"
                ));
            }
            if has_lo && !m_min.is_finite() {
                return Err(format!(
                    "MPS line {ln}: indicator row {r} lower side has unbounded inactive activity"
                ));
            }
            let orig_lc = lc[r];
            let orig_uc = uc[r];
            // Upper side (`a^T x <= uc` when `y == trig`):
            if has_hi {
                let r_hi = (m_max - orig_uc).max(0.0).next_up();
                if r_hi > 0.0 {
                    if trig {
                        // `a^T x + R_hi * y <= uc + R_hi`
                        triplets.push((r, yj, r_hi));
                        uc[r] = (orig_uc + r_hi).next_up();
                    } else {
                        // `a^T x - R_hi * y <= uc`
                        triplets.push((r, yj, -r_hi));
                    }
                }
            }
            // Lower side (`a^T x >= lc` when `y == trig`):
            if has_lo {
                let r_lo = (orig_lc - m_min).max(0.0).next_up();
                if has_hi {
                    // Split two-sided/equality indicator row cleanly into a dedicated `>=` row!
                    lc[r] = f64::NEG_INFINITY;
                    let r2 = m_final;
                    m_final += 1;
                    for &(j, a) in &row_terms[r] {
                        triplets.push((r2, j, a));
                    }
                    if r_lo > 0.0 {
                        if trig {
                            triplets.push((r2, yj, -r_lo));
                            lc.push((orig_lc - r_lo).next_down());
                        } else {
                            triplets.push((r2, yj, r_lo));
                            lc.push(orig_lc);
                        }
                    } else {
                        lc.push(orig_lc);
                    }
                    uc.push(f64::INFINITY);
                } else if r_lo > 0.0 {
                    if trig {
                        triplets.push((r, yj, -r_lo));
                        lc[r] = (orig_lc - r_lo).next_down();
                    } else {
                        triplets.push((r, yj, r_lo));
                    }
                }
            }
        }
    }

    let sign = if maximize { -1.0 } else { 1.0 };
    let c: Vec<f64> = col_obj.iter().map(|&v| sign * v).collect();
    let integer_obj =
        obj_rhs.fract() == 0. && (0..n).all(|j| c[j] == 0.0 || (col_int[j] && c[j].fract() == 0.0));
    let lp = LinearProgram::from_triplets(
        n,
        m_final,
        -sign * obj_rhs,
        c,
        lx,
        ux,
        lc,
        uc,
        col_int,
        col_names,
        triplets,
    );
    if lp.c.iter().chain(&lp.row_val).any(|v| !v.is_finite())
        || lp.lx.iter().chain(&lp.ux).any(|v| v.is_nan())
    {
        return Err("nonfinite MPS coefficient or invalid bound".into());
    }
    Ok(ParsedMps {
        name,
        maximize,
        integer_obj,
        lp,
    })
}

/// Solve a parsed MPS LP/MILP and return structured JSON-ready output.
pub fn solve(parsed: &ParsedMps, seed: u64, time_limit: Option<Duration>) -> MpsSolution {
    let deadline = make_deadline(time_limit);
    let (res, method) = solve_profiled(&parsed.lp, parsed.integer_obj, seed, deadline, 2_000_000);
    let mut result = format_result(parsed, res);
    result.method = method;
    result
}

pub fn format_result(parsed: &ParsedMps, res: crate::mip::MipResult) -> MpsSolution {
    let sign = if parsed.maximize { -1.0 } else { 1.0 };
    let has_incumbent = matches!(res.status, Status::Optimal | Status::Feasible);
    let objective = has_incumbent.then_some(sign * res.primal_obj);
    let dual_bound = res.dual_bound.is_finite().then_some(sign * res.dual_bound);
    let gap = match (objective, dual_bound) {
        (Some(p), Some(d)) => Some((p - d).abs() / p.abs().max(1.0)),
        _ => None,
    };
    let decisions = parsed
        .lp
        .var_names
        .iter()
        .zip(&res.x)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    MpsSolution {
        name: parsed.name.clone(),
        status: res.status,
        objective,
        dual_bound,
        gap,
        violation: res.violation,
        method: default_method(&parsed.lp),
        vars: parsed.lp.num_vars,
        constraints: parsed.lp.num_cons,
        nodes: res.nodes,
        lp_iters: res.lp_iters,
        fj_moves: res.fj_moves,
        unbounded_ray: if res.status == Status::Unbounded {
            crate::mip::improving_axis(&parsed.lp)
                .map(|(j, d)| BTreeMap::from([(parsed.lp.var_names[j].clone(), d)]))
        } else {
            None
        },
        decisions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padded_bound_cards_preserve_domains() {
        let src = "NAME TEST\nROWS\n N OBJ\n L R\nCOLUMNS\n X R 1\n Y R 1\nRHS\n B R 2\nBOUNDS\n FR B X .000000\n BV B Y 1.000000\nENDATA\n";
        let lp = parse(src).unwrap().lp;
        assert_eq!(lp.lx, [f64::NEG_INFINITY, 0.]);
        assert_eq!(lp.ux, [f64::INFINITY, 1.]);
        assert_eq!(lp.is_int, [false, true]);
        for bad in ["NaN", "2", "bad"] {
            assert!(parse(&src.replace("1.000000", bad)).is_err());
        }
        assert!(parse(&src.replace("X .000000", "X 1")).is_err());
    }

    #[test]
    fn repeated_columns_respect_markers_and_long_cards() {
        let src = "NAME A\nROWS\n N O\n E A\n G B\nCOLUMNS\n x O 2 B 1 A 3\n m 'MARKER' 'INTORG'\n x A 2\n e 'MARKER' 'INTEND'\n y B -1\n x O -1\nRHS\n r A 5 B 0\nENDATA";
        for space in [" ", "\t", "\u{b}", "\u{2003}"] {
            let lp = parse(&src.replace("x O", &format!("x{space}O")))
                .unwrap()
                .lp;
            assert_eq!(lp.var_names, ["x", "y"]);
            assert_eq!(lp.is_int, [true, false]);
            assert_eq!(lp.row_val, [5., 1., -1.]);
            assert_eq!(lp.c, [1., 0.]);
        }
    }

    #[test]
    fn parses_and_solves_standard_mps_milp() {
        let mps = "\
NAME          TINYMIP
OBJSENSE
 MAX
ROWS
 N  OBJ
 L  C1
 L  C2
COLUMNS
    MARK0000  'MARKER'                 'INTORG'
    X1        OBJ       10.0  C1        4.0
    X1        C2         2.0
    X2        OBJ       14.0  C1        5.0
    X2        C2         6.0
    X3        OBJ        9.0  C1        3.0
    X3        C2         4.0
    X4        OBJ       15.0  C1        7.0
    X4        C2         3.0
    MARK0001  'MARKER'                 'INTEND'
RHS
    RHS1      C1        11.0  C2        10.0
BOUNDS
 BV BND1      X1
 BV BND1      X2
 BV BND1      X3
 BV BND1      X4
ENDATA
";
        let parsed = parse(mps).unwrap();
        let sol = solve(&parsed, 0, Some(Duration::from_secs(5)));
        assert_eq!(sol.status, Status::Optimal);
        // X1(4,2,10) + X4(7,3,15) => w1=11, w2=5, val=25. Or X2(5,6,14)+X3(3,4,9)=23. Opt = 25!
        assert_eq!(sol.objective, Some(25.0));
        assert!(sol.dual_bound.unwrap() >= 25.0 - 1e-6);
    }
}
