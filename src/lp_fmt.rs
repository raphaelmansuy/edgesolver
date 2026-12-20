//! Standard Industry CPLEX `.lp` File Format Parser (`Minimize`/`Maximize`, `Subject To`,
//! `Bounds`, `Binaries`, `Generals`, `End`) producing ZZ Solver's `ParsedMps` representation!
//!
//! Enables drop-in execution via `edgesolver model.lp [hxTimeLimit=S] [hxSeed=N]` alongside `.hxm` & `.mps`.
use crate::{Result, lp::LinearProgram, mps::ParsedMps};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sec {
    None,
    Obj,
    Cons,
    Bounds,
    Generals,
    Binaries,
}

fn parse_bound_val(tok: &str) -> Result<f64> {
    let low = tok.to_ascii_lowercase();
    if low == "+inf" || low == "inf" || low == "+infinity" || low == "infinity" {
        Ok(f64::INFINITY)
    } else if low == "-inf" || low == "-infinity" {
        Ok(f64::NEG_INFINITY)
    } else {
        tok.parse::<f64>()
            .map_err(|_| format!("invalid number '{tok}' in .lp file"))
    }
}

/// Parse an industry-standard CPLEX `.lp` linear / mixed-integer program into `ParsedMps`.
pub fn parse(src: &str) -> Result<ParsedMps> {
    let mut sec = Sec::None;
    let mut maximize = false;
    let mut var_map: HashMap<String, usize> = HashMap::new();
    let mut var_names: Vec<String> = Vec::new();
    let mut lx: Vec<f64> = Vec::new();
    let mut ux: Vec<f64> = Vec::new();
    let mut is_int: Vec<bool> = Vec::new();

    let get_var = |name: &str,
                   vmap: &mut HashMap<String, usize>,
                   vnames: &mut Vec<String>,
                   lx: &mut Vec<f64>,
                   ux: &mut Vec<f64>,
                   is_int: &mut Vec<bool>|
     -> usize {
        if let Some(&id) = vmap.get(name) {
            return id;
        }
        let id = vnames.len();
        vmap.insert(name.to_owned(), id);
        vnames.push(name.to_owned());
        lx.push(0.0);
        ux.push(f64::INFINITY);
        is_int.push(false);
        id
    };

    let mut obj_buf = String::new();
    let mut cons_bufs: Vec<String> = Vec::new();
    let mut cur_con = String::new();
    let mut bounds_lines: Vec<String> = Vec::new();
    let mut gen_vars: Vec<String> = Vec::new();
    let mut bin_vars: Vec<String> = Vec::new();

    for raw_line in src.lines() {
        let line = raw_line.split('\\').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();
        let kw = low.split_whitespace().next().unwrap_or("");
        match kw {
            "minimize" | "min" | "minimum" => {
                maximize = false;
                sec = Sec::Obj;
                let rest = line[kw.len()..].trim();
                if !rest.is_empty() {
                    obj_buf.push(' ');
                    obj_buf.push_str(rest);
                }
                continue;
            }
            "maximize" | "max" | "maximum" => {
                maximize = true;
                sec = Sec::Obj;
                let rest = line[kw.len()..].trim();
                if !rest.is_empty() {
                    obj_buf.push(' ');
                    obj_buf.push_str(rest);
                }
                continue;
            }
            "subject" | "such" | "st" | "s.t." | "st." => {
                if !cur_con.trim().is_empty() {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
                sec = Sec::Cons;
                continue;
            }
            "bounds" | "bound" => {
                if !cur_con.trim().is_empty() {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
                sec = Sec::Bounds;
                continue;
            }
            "general" | "generals" | "gen" | "integer" | "integers" => {
                if !cur_con.trim().is_empty() {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
                sec = Sec::Generals;
                let rest = line[kw.len()..].trim();
                for t in rest.split_whitespace() {
                    gen_vars.push(t.to_owned());
                }
                continue;
            }
            "binary" | "binaries" | "bin" => {
                if !cur_con.trim().is_empty() {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
                sec = Sec::Binaries;
                let rest = line[kw.len()..].trim();
                for t in rest.split_whitespace() {
                    bin_vars.push(t.to_owned());
                }
                continue;
            }
            "end" => {
                if !cur_con.trim().is_empty() {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
                break;
            }
            _ => {}
        }

        match sec {
            Sec::Obj => {
                obj_buf.push(' ');
                obj_buf.push_str(line);
            }
            Sec::Cons => {
                if line.contains(':') && !cur_con.trim().is_empty() {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
                cur_con.push(' ');
                cur_con.push_str(line);
                if line.contains("<=") || line.contains(">=") || line.contains('=') {
                    cons_bufs.push(std::mem::take(&mut cur_con));
                }
            }
            Sec::Bounds => bounds_lines.push(line.to_owned()),
            Sec::Generals => {
                for t in line.split_whitespace() {
                    gen_vars.push(t.to_owned());
                }
            }
            Sec::Binaries => {
                for t in line.split_whitespace() {
                    bin_vars.push(t.to_owned());
                }
            }
            Sec::None => {}
        }
    }

    // Tokenize linear expression `a1 x1 - a2 x2 + c0` into `(terms, const_offset)`!
    let parse_lin_expr = |expr: &str,
                          vmap: &mut HashMap<String, usize>,
                          vnames: &mut Vec<String>,
                          lx: &mut Vec<f64>,
                          ux: &mut Vec<f64>,
                          is_int: &mut Vec<bool>|
     -> Result<(Vec<(usize, f64)>, f64)> {
        let body = expr.split(':').next_back().unwrap_or(expr);
        // Split cleanly while preserving `+` and `-` signs (except inside scientific notation `1e-5`).
        let mut spaced = String::with_capacity(body.len() + 32);
        let bytes = body.as_bytes();
        for i in 0..bytes.len() {
            let ch = bytes[i] as char;
            let prev = if i > 0 { bytes[i - 1] as char } else { ' ' };
            if (ch == '+' || ch == '-') && prev != 'e' && prev != 'E' {
                spaced.push(' ');
                spaced.push(ch);
                spaced.push(' ');
            } else {
                spaced.push(ch);
            }
        }
        let toks: Vec<&str> = spaced.split_whitespace().collect();
        let mut terms: Vec<(usize, f64)> = Vec::new();
        let mut c0 = 0.0f64;
        let mut sign = 1.0f64;
        let mut idx = 0usize;
        while idx < toks.len() {
            match toks[idx] {
                "+" => {
                    sign = 1.0;
                    idx += 1;
                }
                "-" => {
                    sign = -1.0;
                    idx += 1;
                }
                tok => {
                    if let Ok(num) = tok.parse::<f64>() {
                        if idx + 1 < toks.len() && toks[idx + 1] != "+" && toks[idx + 1] != "-" {
                            let vname = toks[idx + 1];
                            let vid = get_var(vname, vmap, vnames, lx, ux, is_int);
                            terms.push((vid, sign * num));
                            idx += 2;
                        } else {
                            c0 += sign * num;
                            idx += 1;
                        }
                    } else {
                        let vid = get_var(tok, vmap, vnames, lx, ux, is_int);
                        terms.push((vid, sign));
                        idx += 1;
                    }
                    sign = 1.0;
                }
            }
        }
        Ok((terms, c0))
    };

    let (obj_terms, obj_c0) = parse_lin_expr(
        &obj_buf,
        &mut var_map,
        &mut var_names,
        &mut lx,
        &mut ux,
        &mut is_int,
    )?;

    let mut triplets: Vec<(usize, usize, f64)> = Vec::new();
    let mut lc: Vec<f64> = Vec::new();
    let mut uc: Vec<f64> = Vec::new();

    for c_line in &cons_bufs {
        let (lhs_str, sense, rhs_str) = if let Some(p) = c_line.find("<=") {
            (&c_line[..p], "<=", &c_line[p + 2..])
        } else if let Some(p) = c_line.find(">=") {
            (&c_line[..p], ">=", &c_line[p + 2..])
        } else if let Some(p) = c_line.find('=') {
            (&c_line[..p], "=", &c_line[p + 1..])
        } else {
            return Err(format!("invalid constraint in .lp file: '{c_line}'"));
        };
        let (terms, lhs_c0) = parse_lin_expr(
            lhs_str,
            &mut var_map,
            &mut var_names,
            &mut lx,
            &mut ux,
            &mut is_int,
        )?;
        let rhs = parse_bound_val(rhs_str.trim())? - lhs_c0;
        let r = lc.len();
        for (vid, val) in terms {
            triplets.push((r, vid, val));
        }
        match sense {
            "<=" => {
                lc.push(f64::NEG_INFINITY);
                uc.push(rhs);
            }
            ">=" => {
                lc.push(rhs);
                uc.push(f64::INFINITY);
            }
            _ => {
                lc.push(rhs);
                uc.push(rhs);
            }
        }
    }

    for bl in &bounds_lines {
        let parts: Vec<&str> = bl.split_whitespace().collect();
        if parts.len() == 2 && parts[1].eq_ignore_ascii_case("free") {
            let vid = get_var(
                parts[0],
                &mut var_map,
                &mut var_names,
                &mut lx,
                &mut ux,
                &mut is_int,
            );
            lx[vid] = f64::NEG_INFINITY;
            ux[vid] = f64::INFINITY;
        } else if parts.len() == 5 && parts[1] == "<=" && parts[3] == "<=" {
            let lo = parse_bound_val(parts[0])?;
            let vid = get_var(
                parts[2],
                &mut var_map,
                &mut var_names,
                &mut lx,
                &mut ux,
                &mut is_int,
            );
            let hi = parse_bound_val(parts[4])?;
            lx[vid] = lo;
            ux[vid] = hi;
        } else if parts.len() == 3 {
            match parts[1] {
                "<=" => {
                    if let Ok(lo) = parse_bound_val(parts[0]) {
                        let vid = get_var(
                            parts[2],
                            &mut var_map,
                            &mut var_names,
                            &mut lx,
                            &mut ux,
                            &mut is_int,
                        );
                        lx[vid] = lo;
                    } else {
                        let vid = get_var(
                            parts[0],
                            &mut var_map,
                            &mut var_names,
                            &mut lx,
                            &mut ux,
                            &mut is_int,
                        );
                        ux[vid] = parse_bound_val(parts[2])?;
                    }
                }
                ">=" => {
                    let vid = get_var(
                        parts[0],
                        &mut var_map,
                        &mut var_names,
                        &mut lx,
                        &mut ux,
                        &mut is_int,
                    );
                    lx[vid] = parse_bound_val(parts[2])?;
                }
                "=" => {
                    let vid = get_var(
                        parts[0],
                        &mut var_map,
                        &mut var_names,
                        &mut lx,
                        &mut ux,
                        &mut is_int,
                    );
                    let v = parse_bound_val(parts[2])?;
                    lx[vid] = v;
                    ux[vid] = v;
                }
                _ => {}
            }
        }
    }

    for g in gen_vars {
        let vid = get_var(
            &g,
            &mut var_map,
            &mut var_names,
            &mut lx,
            &mut ux,
            &mut is_int,
        );
        is_int[vid] = true;
    }
    for b in bin_vars {
        let vid = get_var(
            &b,
            &mut var_map,
            &mut var_names,
            &mut lx,
            &mut ux,
            &mut is_int,
        );
        is_int[vid] = true;
        lx[vid] = lx[vid].max(0.0);
        ux[vid] = ux[vid].min(1.0);
    }

    let n = var_names.len();
    let m = lc.len();
    let sign = if maximize { -1.0 } else { 1.0 };
    let mut c = vec![0.0; n];
    for (vid, v) in obj_terms {
        c[vid] += sign * v;
    }
    if !obj_c0.is_finite()
        || c.iter().any(|v| !v.is_finite())
        || triplets.iter().any(|&(_, _, v)| !v.is_finite())
        || lx
            .iter()
            .chain(&ux)
            .chain(&lc)
            .chain(&uc)
            .any(|v| v.is_nan())
    {
        return Err("nonfinite LP coefficient or invalid bound".into());
    }
    let integer_obj = obj_c0.fract() == 0.
        && c.iter()
            .enumerate()
            .all(|(j, &cj)| cj == 0.0 || (is_int[j] && cj.fract() == 0.));
    let lp = LinearProgram::from_triplets(
        n,
        m,
        sign * obj_c0,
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
        name: "LP".to_owned(),
        maximize,
        integer_obj,
        lp,
    })
}
