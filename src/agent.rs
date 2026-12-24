//! AI-Agent Structured Optimization Core (`crate::agent`).
//!
//! Single Source of Truth shared by Kortral's built-in MCP server (`kortral --mcp`),
//! agent-friendly JSON CLI (`kortral --solve-json`, `kortral --check-hxm`, `kortral --capabilities`),
//! and embedded library callers.
//!
//! Design principles (2026 AI Agent Engineering best practices):
//! - **Named-variable JSON schema** (eliminates CSR index & fixed-column MPS hallucination).
//! - **Strict validation with actionable error messages** (names the exact offending field/variable).
//! - **Bounded, self-verified structured outputs** (`status`, `objective`, `dual_bound`, `gap_pct`,
//!   `violation`, optional `nonzero_only`, optional `shadow_prices`, optional `lean4_certificate`).
//! - **Closed-loop infeasibility diagnosis** (maps Minimal IIS indices back to human-readable
//!   constraint & variable names).
//! - **Hard millisecond deadlines** (capped to prevent runaway agent tool calls).

use crate::{
    Result, Status,
    cert::tape::ProofTape,
    fzn_fmt, hxm, iis, ipm,
    lp::{LinearProgram, LpStatus, make_deadline},
    lp_fmt, mip, mps, nl_fmt, sparse_simplex,
    time::Instant,
    vrp,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

const DEFAULT_TIME_LIMIT_MS: f64 = 5_000.0;
const MAX_TIME_LIMIT_MS: f64 = 300_000.0;
const DEFAULT_MAX_VALUES: usize = 500;

fn clamp_duration(time_limit_ms: Option<f64>) -> Duration {
    let ms = time_limit_ms
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(DEFAULT_TIME_LIMIT_MS)
        .clamp(10.0, MAX_TIME_LIMIT_MS);
    Duration::from_secs_f64(ms * 1e-3)
}

#[derive(Clone, Debug, Deserialize)]
pub struct NamedVar {
    pub name: String,
    #[serde(rename = "type", default = "default_var_type")]
    pub var_type: String,
    #[serde(default)]
    pub lb: Option<f64>,
    #[serde(default)]
    pub ub: Option<f64>,
}

fn default_var_type() -> String {
    "continuous".to_string()
}

#[derive(Clone, Debug, Deserialize)]
pub struct NamedConstraint {
    #[serde(default)]
    pub name: Option<String>,
    pub terms: BTreeMap<String, f64>,
    #[serde(default)]
    pub sense: Option<String>,
    #[serde(default)]
    pub rhs: Option<f64>,
    #[serde(default)]
    pub lb: Option<f64>,
    #[serde(default)]
    pub ub: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NamedObjective {
    #[serde(default = "default_sense")]
    pub sense: String,
    #[serde(default)]
    pub terms: BTreeMap<String, f64>,
    #[serde(default)]
    pub offset: f64,
}

fn default_sense() -> String {
    "min".to_string()
}

#[derive(Clone, Debug, Deserialize)]
pub struct NamedModel {
    pub variables: Vec<NamedVar>,
    #[serde(default)]
    pub constraints: Vec<NamedConstraint>,
    pub objective: NamedObjective,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SolveModelRequest {
    #[serde(flatten)]
    pub model: NamedModel,
    #[serde(default)]
    pub time_limit_ms: Option<f64>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub nonzero_only: Option<bool>,
    #[serde(default)]
    pub max_values: Option<usize>,
    #[serde(default)]
    pub compute_duals: bool,
    #[serde(default)]
    pub emit_lean4_cert: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DiagnoseIisRequest {
    #[serde(flatten)]
    pub model: NamedModel,
    #[serde(default)]
    pub time_limit_ms: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ParetoSweepRequest {
    #[serde(flatten)]
    pub model: NamedModel,
    pub secondary_objective: NamedObjective,
    #[serde(default = "default_pareto_steps")]
    pub steps: usize,
    #[serde(default)]
    pub time_limit_ms: Option<f64>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub nonzero_only: Option<bool>,
}

fn default_pareto_steps() -> usize {
    5
}

#[derive(Clone, Debug, Deserialize)]
pub struct NamedPoint {
    #[serde(default)]
    pub name: Option<String>,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NamedCustomer {
    #[serde(alias = "id")]
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub demand: i32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SolveVrpRequest {
    pub depot: NamedPoint,
    pub customers: Vec<NamedCustomer>,
    pub capacity: i32,
    #[serde(default)]
    pub time_limit_ms: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SolveTextRequest {
    pub format: String,
    pub source: String,
    #[serde(default)]
    pub input_data: Option<String>,
    #[serde(default)]
    pub time_limit_ms: Option<f64>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub diagnose_iis: bool,
    #[serde(default)]
    pub emit_vipr: bool,
}

struct CompiledNamedModel {
    lp: LinearProgram,
    maximize: bool,
    var_names: Vec<String>,
    con_names: Vec<String>,
    has_integers: bool,
    integer_obj: bool,
}

fn parse_sense(sense: &str) -> Result<bool> {
    match sense.trim().to_ascii_lowercase().as_str() {
        "min" | "minimize" | "minimise" => Ok(false),
        "max" | "maximize" | "maximise" => Ok(true),
        other => Err(format!(
            "invalid objective sense '{other}'; expected 'min' or 'max'"
        )),
    }
}

fn compile_named_model(model: &NamedModel) -> Result<CompiledNamedModel> {
    if model.variables.is_empty() {
        return Err("model must declare at least one variable in 'variables'".into());
    }
    let n = model.variables.len();
    let mut name_to_col = HashMap::with_capacity(n);
    let mut var_names = Vec::with_capacity(n);
    let mut lx = Vec::with_capacity(n);
    let mut ux = Vec::with_capacity(n);
    let mut is_int = Vec::with_capacity(n);

    for (j, v) in model.variables.iter().enumerate() {
        if v.name.trim().is_empty() {
            return Err(format!("variable at index {j} has an empty name"));
        }
        if name_to_col.insert(v.name.clone(), j).is_some() {
            return Err(format!("duplicate variable name '{}'", v.name));
        }
        let vt = v.var_type.trim().to_ascii_lowercase();
        let (def_lb, def_ub, int_flag) = match vt.as_str() {
            "continuous" | "float" | "real" => (0.0, f64::INFINITY, false),
            "integer" | "int" | "general" => (0.0, f64::INFINITY, true),
            "binary" | "bool" | "boolean" => (0.0, 1.0, true),
            other => {
                return Err(format!(
                    "variable '{}' has invalid type '{other}'; expected 'continuous', 'integer', or 'binary'",
                    v.name
                ));
            }
        };
        let lo = v.lb.unwrap_or(def_lb);
        let hi = v.ub.unwrap_or(def_ub);
        if lo.is_nan() || hi.is_nan() {
            return Err(format!("variable '{}' has NaN bound", v.name));
        }
        if lo > hi + 1e-12 {
            return Err(format!(
                "variable '{}' has invalid bounds lb ({lo}) > ub ({hi})",
                v.name
            ));
        }
        var_names.push(v.name.clone());
        lx.push(lo);
        ux.push(hi);
        is_int.push(int_flag);
    }

    let maximize = parse_sense(&model.objective.sense)?;
    if !model.objective.offset.is_finite() {
        return Err("objective.offset must be a finite number".into());
    }
    let sign = if maximize { -1.0 } else { 1.0 };
    let mut c = vec![0.0; n];
    for (vname, &coeff) in &model.objective.terms {
        let &col = name_to_col.get(vname).ok_or_else(|| {
            format!(
                "objective references unknown variable '{vname}'; declare it in 'variables' first"
            )
        })?;
        if !coeff.is_finite() {
            return Err(format!("objective coefficient for '{vname}' is not finite"));
        }
        c[col] += sign * coeff;
    }
    let c0 = sign * model.objective.offset;

    let m = model.constraints.len();
    let mut con_names = Vec::with_capacity(m);
    let mut lc = Vec::with_capacity(m);
    let mut uc = Vec::with_capacity(m);
    let mut triplets = Vec::new();

    for (i, con) in model.constraints.iter().enumerate() {
        let cname = con
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("c{i}"));
        let (row_lo, row_hi) = if let Some(ref s) = con.sense {
            let rhs = con.rhs.ok_or_else(|| {
                format!("constraint '{cname}' specifies sense '{s}' but is missing numeric 'rhs'")
            })?;
            if !rhs.is_finite() {
                return Err(format!("constraint '{cname}' rhs must be finite"));
            }
            match s.trim().to_ascii_lowercase().as_str() {
                "<=" | "le" | "l" => (f64::NEG_INFINITY, rhs),
                ">=" | "ge" | "g" => (rhs, f64::INFINITY),
                "=" | "==" | "eq" | "e" => (rhs, rhs),
                other => {
                    return Err(format!(
                        "constraint '{cname}' has invalid sense '{other}'; expected '<=', '>=', or '='"
                    ));
                }
            }
        } else {
            let lo = con.lb.unwrap_or(f64::NEG_INFINITY);
            let hi = con.ub.unwrap_or(f64::INFINITY);
            if lo.is_nan() || hi.is_nan() || lo > hi + 1e-12 {
                return Err(format!(
                    "constraint '{cname}' has invalid ranged bounds [{lo}, {hi}]"
                ));
            }
            if !lo.is_finite() && !hi.is_finite() {
                return Err(format!(
                    "constraint '{cname}' must specify either ('sense' + 'rhs') or at least one of 'lb'/'ub'"
                ));
            }
            (lo, hi)
        };
        for (vname, &val) in &con.terms {
            let &col = name_to_col.get(vname).ok_or_else(|| {
                format!(
                    "constraint '{cname}' references unknown variable '{vname}'; declare it in 'variables' first"
                )
            })?;
            if !val.is_finite() {
                return Err(format!(
                    "constraint '{cname}' coefficient for '{vname}' is not finite"
                ));
            }
            if val != 0.0 {
                triplets.push((i, col, val));
            }
        }
        con_names.push(cname);
        lc.push(row_lo);
        uc.push(row_hi);
    }

    let has_integers = is_int.iter().any(|&b| b);
    let integer_obj = c
        .iter()
        .enumerate()
        .all(|(j, &cj)| cj == 0.0 || (is_int[j] && (cj - cj.round()).abs() <= 1e-9))
        && (c0 - c0.round()).abs() <= 1e-9;

    let lp = LinearProgram::from_triplets(
        n,
        m,
        c0,
        c,
        lx,
        ux,
        lc,
        uc,
        is_int,
        var_names.clone(),
        triplets,
    );
    Ok(CompiledNamedModel {
        lp,
        maximize,
        var_names,
        con_names,
        has_integers,
        integer_obj,
    })
}

fn format_values(
    var_names: &[String],
    x: &[f64],
    is_int: &[bool],
    nonzero_only: bool,
    max_values: usize,
) -> (Map<String, Value>, bool) {
    let mut out = Map::new();
    let mut truncated = false;
    for (j, name) in var_names.iter().enumerate() {
        let Some(&raw) = x.get(j) else { continue };
        let val = if is_int.get(j).copied().unwrap_or(false) && (raw - raw.round()).abs() < 1e-7 {
            raw.round()
        } else if raw.abs() < 1e-12 {
            0.0
        } else {
            raw
        };
        if nonzero_only && val.abs() < 1e-9 {
            continue;
        }
        if out.len() >= max_values {
            truncated = true;
            break;
        }
        out.insert(name.clone(), json!(val));
    }
    (out, truncated)
}

fn relative_gap_pct(obj: Option<f64>, dual: Option<f64>) -> Option<f64> {
    let (o, d) = (obj?, dual?);
    if !o.is_finite() || !d.is_finite() {
        return None;
    }
    let denom = o.abs().max(d.abs()).max(1.0);
    Some(((o - d).abs() / denom) * 100.0)
}

/// Solve a structured named-variable JSON LP or MILP with verified bounds and optional duals / Lean 4 proof.
pub fn solve_named_model(req: &SolveModelRequest) -> Result<Value> {
    let t0 = Instant::now();
    let compiled = compile_named_model(&req.model)?;
    let tl = clamp_duration(req.time_limit_ms);
    let dl = make_deadline(Some(tl));
    let sign = if compiled.maximize { -1.0 } else { 1.0 };
    let nonzero_only = req.nonzero_only.unwrap_or(compiled.var_names.len() > 100);
    let max_values = req.max_values.unwrap_or(DEFAULT_MAX_VALUES).max(1);

    // If continuous LP and dual sensitivity or Lean 4 root dual cert is requested, solve LP directly for exact duals.
    let mut shadow_prices: Option<Map<String, Value>> = None;
    let mut reduced_costs: Option<Map<String, Value>> = None;
    let mut root_dual_y: Option<Vec<f64>> = None;

    if !compiled.has_integers && (req.compute_duals || req.emit_lean4_cert) {
        let lp = &compiled.lp;
        let lp_sol =
            sparse_simplex::solve_sparse_dual_simplex(lp, None, None, None, 30_000, false, dl)
                .map(|sr| sr.sol)
                .or_else(|| ipm::solve_ipm(lp, None, None, 1e-7, 60, dl))
                .unwrap_or_else(|| lp.solve_rpdhg(None, None, None, 1e-7, 25_000, dl));
        let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
        let status_str = match lp_sol.status {
            LpStatus::Optimal => "Optimal",
            LpStatus::Infeasible => "Infeasible",
            LpStatus::Unbounded => "Unbounded",
            LpStatus::TimeLimit | LpStatus::IterationLimit => {
                if lp_sol.primal_res <= 1e-5 {
                    "Feasible"
                } else {
                    "Unknown"
                }
            }
        };
        let feasible = lp_sol.primal_res <= 1e-5
            && lp_sol.primal_obj.is_finite()
            && matches!(
                lp_sol.status,
                LpStatus::Optimal | LpStatus::TimeLimit | LpStatus::IterationLimit
            );
        let obj = feasible.then_some(sign * lp_sol.primal_obj);
        let dual = lp_sol
            .safe_dual_bound
            .is_finite()
            .then_some(sign * lp_sol.safe_dual_bound);
        let (values, truncated) = format_values(
            &compiled.var_names,
            &lp_sol.x,
            &lp.is_int,
            nonzero_only,
            max_values,
        );
        if req.compute_duals && lp_sol.y.len() == compiled.con_names.len() {
            let mut sp = Map::new();
            for (i, cname) in compiled.con_names.iter().enumerate() {
                sp.insert(cname.clone(), json!(sign * lp_sol.y[i]));
            }
            shadow_prices = Some(sp);

            // Compute reduced costs rc = c - A^T y (in user objective sign convention).
            let mut aty = vec![0.0; lp.num_vars];
            for (i, &yi) in lp_sol.y.iter().enumerate().take(lp.num_cons) {
                if yi != 0.0 {
                    for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                        aty[lp.col_idx[k]] += yi * lp.row_val[k];
                    }
                }
            }
            let mut rc = Map::new();
            for (j, vname) in compiled.var_names.iter().enumerate() {
                let r = sign * (lp.c[j] - aty[j]);
                rc.insert(vname.clone(), json!(if r.abs() < 1e-12 { 0.0 } else { r }));
            }
            reduced_costs = Some(rc);
        }
        let lean4_cert = if req.emit_lean4_cert && lp_sol.y.len() == lp.num_cons {
            let mut tape = ProofTape::new(lp);
            tape.record_root_dual(lp, feasible.then(|| lp_sol.x.clone()), lp_sol.y.clone());
            let verified = tape.verify_independent(lp, 1e-4).is_ok();
            Some(json!({
                "verified_independent": verified,
                "lean4": tape.to_lean4_certificate("kortral_lp_solve"),
            }))
        } else {
            None
        };
        let mut out = json!({
            "status": status_str,
            "objective": obj,
            "dual_bound": dual,
            "gap_pct": relative_gap_pct(obj, dual),
            "violation": lp_sol.primal_res,
            "values": values,
            "values_truncated": truncated,
            "num_vars": lp.num_vars,
            "num_constraints": lp.num_cons,
            "lp_iters": lp_sol.iterations,
            "wall_ms": wall_ms,
        });
        if let Some(obj_map) = out.as_object_mut() {
            if let Some(sp) = shadow_prices {
                obj_map.insert("shadow_prices".into(), Value::Object(sp));
            }
            if let Some(rc) = reduced_costs {
                obj_map.insert("reduced_costs".into(), Value::Object(rc));
            }
            if let Some(cert) = lean4_cert {
                obj_map.insert("lean4_certificate".into(), cert);
            }
            if status_str == "Infeasible" {
                obj_map.insert(
                    "hint".into(),
                    json!("Model is infeasible. Call kortral_diagnose_iis with the same model to retrieve the exact minimal conflicting constraints and variable bounds."),
                );
            }
        }
        return Ok(out);
    }

    let res = mip::solve_mip(&compiled.lp, compiled.integer_obj, req.seed, dl, 200_000);
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
    let feasible = res.violation <= 1e-5
        && res.primal_obj.is_finite()
        && matches!(res.status, Status::Optimal | Status::Feasible);
    let obj = feasible.then_some(sign * res.primal_obj);
    let dual = res.dual_bound.is_finite().then_some(sign * res.dual_bound);
    let (values, truncated) = format_values(
        &compiled.var_names,
        &res.x,
        &compiled.lp.is_int,
        nonzero_only,
        max_values,
    );

    if req.emit_lean4_cert
        && let Some(sr) = sparse_simplex::solve_sparse_dual_simplex(
            &compiled.lp,
            None,
            None,
            None,
            10_000,
            false,
            make_deadline(Some(Duration::from_millis(500))),
        )
    {
        root_dual_y = Some(sr.sol.y);
    }

    let mut out = json!({
        "status": format!("{:?}", res.status),
        "objective": obj,
        "dual_bound": dual,
        "gap_pct": relative_gap_pct(obj, dual),
        "violation": res.violation,
        "values": values,
        "values_truncated": truncated,
        "num_vars": compiled.lp.num_vars,
        "num_constraints": compiled.lp.num_cons,
        "nodes": res.nodes,
        "lp_iters": res.lp_iters,
        "wall_ms": wall_ms,
    });
    if let Some(obj_map) = out.as_object_mut() {
        if req.compute_duals && compiled.has_integers {
            obj_map.insert(
                "duals_note".into(),
                json!("Shadow prices are defined for continuous LPs; relax integer/binary variables to 'continuous' if you want LP sensitivity duals."),
            );
        }
        if req.emit_lean4_cert {
            let mut tape = ProofTape::new(&compiled.lp);
            if let Some(y) = root_dual_y {
                tape.record_root_dual(&compiled.lp, feasible.then(|| res.x.clone()), y);
            } else if feasible {
                tape.primal_x = Some(res.x.clone());
                tape.claimed_ub = res.primal_obj;
                tape.claimed_lb = res.dual_bound;
            }
            let verified = tape.verify_independent(&compiled.lp, 1e-4).is_ok();
            obj_map.insert(
                "lean4_certificate".into(),
                json!({
                    "verified_independent": verified,
                    "lean4": tape.to_lean4_certificate("kortral_milp_solve"),
                }),
            );
        }
        if res.status == Status::Infeasible {
            obj_map.insert(
                "hint".into(),
                json!("Model is infeasible. Call kortral_diagnose_iis with the same model to retrieve the exact minimal conflicting constraints and variable bounds."),
            );
        }
    }
    Ok(out)
}

/// Diagnose an infeasible structured JSON model via Minimal IIS with human-readable names.
pub fn diagnose_named_iis(req: &DiagnoseIisRequest) -> Result<Value> {
    let t0 = Instant::now();
    let compiled = compile_named_model(&req.model)?;
    let tl = clamp_duration(req.time_limit_ms);
    let iis_opt = iis::compute_iis(&compiled.lp, Some(tl));
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
    let Some(res) = iis_opt else {
        return Ok(json!({
            "status": "NoIisFound",
            "hint": "Model appears feasible (or IIS budget expired). Solve with kortral_solve_model to verify feasibility.",
            "wall_ms": wall_ms,
        }));
    };
    let rows: Vec<Value> = res
        .rows
        .iter()
        .map(|&r| {
            json!({
                "index": r,
                "name": compiled.con_names.get(r).cloned().unwrap_or_else(|| format!("c{r}")),
                "lb": compiled.lp.lc.get(r).copied().filter(|v| v.is_finite()),
                "ub": compiled.lp.uc.get(r).copied().filter(|v| v.is_finite()),
            })
        })
        .collect();
    let lower_bounds: Vec<Value> = res
        .lower_bounds
        .iter()
        .map(|&j| {
            json!({
                "index": j,
                "name": compiled.var_names.get(j).cloned().unwrap_or_else(|| format!("x{j}")),
                "lb": compiled.lp.lx.get(j).copied().filter(|v| v.is_finite()),
            })
        })
        .collect();
    let upper_bounds: Vec<Value> = res
        .upper_bounds
        .iter()
        .map(|&j| {
            json!({
                "index": j,
                "name": compiled.var_names.get(j).cloned().unwrap_or_else(|| format!("x{j}")),
                "ub": compiled.lp.ux.get(j).copied().filter(|v| v.is_finite()),
            })
        })
        .collect();
    Ok(json!({
        "status": "IisFound",
        "verified_infeasible": res.verified_infeasible,
        "verified_minimal": res.verified_minimal,
        "conflicting_constraints": rows,
        "conflicting_lower_bounds": lower_bounds,
        "conflicting_upper_bounds": upper_bounds,
        "suggested_next_step": "Relax at least one constraint or variable bound listed above (or introduce a penalized slack variable) and re-solve with kortral_solve_model.",
        "wall_ms": wall_ms,
    }))
}

/// Sweep a 2-objective Pareto frontier in a single bounded call.
pub fn pareto_sweep_named(req: &ParetoSweepRequest) -> Result<Value> {
    let t0 = Instant::now();
    let compiled = compile_named_model(&req.model)?;
    let n = compiled.lp.num_vars;
    let sec_max = parse_sense(&req.secondary_objective.sense)?;
    if !req.secondary_objective.offset.is_finite() {
        return Err("secondary_objective.offset must be finite".into());
    }
    let sec_sign = if sec_max { -1.0 } else { 1.0 };
    let name_to_col: HashMap<&str, usize> = compiled
        .var_names
        .iter()
        .enumerate()
        .map(|(j, name)| (name.as_str(), j))
        .collect();
    let mut c2 = vec![0.0; n];
    for (vname, &coeff) in &req.secondary_objective.terms {
        let &col = name_to_col
            .get(vname.as_str())
            .ok_or_else(|| format!("secondary_objective references unknown variable '{vname}'"))?;
        if !coeff.is_finite() {
            return Err(format!(
                "secondary_objective coefficient for '{vname}' is not finite"
            ));
        }
        c2[col] += sec_sign * coeff;
    }
    let c2_0 = sec_sign * req.secondary_objective.offset;

    let steps = req.steps.clamp(2, 25);
    let total_tl = clamp_duration(req.time_limit_ms);
    let per_step = Duration::from_secs_f64((total_tl.as_secs_f64() / steps as f64).max(0.05));
    let prim_sign = if compiled.maximize { -1.0 } else { 1.0 };
    let nonzero_only = req.nonzero_only.unwrap_or(compiled.var_names.len() > 100);

    // Scale normalization based on L1 norm of each objective vector so weights are well-conditioned.
    let norm1 = compiled.lp.c.iter().map(|v| v.abs()).sum::<f64>().max(1.0);
    let norm2 = c2.iter().map(|v| v.abs()).sum::<f64>().max(1.0);

    struct RawParetoPoint {
        weight: f64,
        p_min: f64,
        s_min: f64,
        status: String,
        gap: Option<f64>,
        vals: Map<String, Value>,
    }

    let mut raw_points: Vec<RawParetoPoint> = Vec::new();
    for s in 0..steps {
        if t0.elapsed() >= total_tl {
            break;
        }
        let w = 1.0 - (s as f64) / ((steps - 1) as f64);
        let blended_updates: Vec<(usize, f64)> = (0..n)
            .map(|j| {
                (
                    j,
                    (w / norm1) * compiled.lp.c[j] + ((1.0 - w) / norm2) * c2[j],
                )
            })
            .collect();
        let blended_lp = compiled.lp.with_updated_objective(0.0, &blended_updates);
        let rem = total_tl.saturating_sub(t0.elapsed()).min(per_step);
        let dl = make_deadline(Some(rem));
        let res = mip::solve_mip(&blended_lp, false, req.seed, dl, 100_000);
        if res.violation <= 1e-5 && matches!(res.status, Status::Optimal | Status::Feasible) {
            // Evaluate both original objectives in minimization space (for dominance) and user sign space.
            let p_min = compiled.lp.c0
                + compiled
                    .lp
                    .c
                    .iter()
                    .zip(&res.x)
                    .map(|(&c, &x)| c * x)
                    .sum::<f64>();
            let s_min = c2_0 + c2.iter().zip(&res.x).map(|(&c, &x)| c * x).sum::<f64>();
            let dup = raw_points
                .iter()
                .any(|pt| (pt.p_min - p_min).abs() < 1e-6 && (pt.s_min - s_min).abs() < 1e-6);
            if !dup {
                let (vals, _) = format_values(
                    &compiled.var_names,
                    &res.x,
                    &compiled.lp.is_int,
                    nonzero_only,
                    DEFAULT_MAX_VALUES,
                );
                let gap = relative_gap_pct(
                    Some(res.primal_obj),
                    res.dual_bound.is_finite().then_some(res.dual_bound),
                );
                raw_points.push(RawParetoPoint {
                    weight: w,
                    p_min,
                    s_min,
                    status: format!("{:?}", res.status),
                    gap,
                    vals,
                });
            }
        }
    }

    // Keep strictly non-dominated points in minimization space `(p_min, s_min)`.
    let mut pareto = Vec::new();
    for (idx, pt) in raw_points.iter().enumerate() {
        let dominated = raw_points.iter().enumerate().any(|(j, other)| {
            j != idx
                && other.p_min <= pt.p_min + 1e-7
                && other.s_min <= pt.s_min + 1e-7
                && (other.p_min < pt.p_min - 1e-7 || other.s_min < pt.s_min - 1e-7)
        });
        if !dominated {
            pareto.push(json!({
                "weight_primary": (pt.weight * 1000.0).round() / 1000.0,
                "primary_objective": prim_sign * pt.p_min,
                "secondary_objective": sec_sign * pt.s_min,
                "status": pt.status,
                "gap_pct": pt.gap,
                "values": pt.vals,
            }));
        }
    }

    Ok(json!({
        "status": if pareto.is_empty() { "NoFeasiblePoints" } else { "Ok" },
        "steps_requested": steps,
        "num_pareto_points": pareto.len(),
        "pareto_points": pareto,
        "wall_ms": t0.elapsed().as_secs_f64() * 1e3,
    }))
}

/// Solve a named Capacitated Vehicle Routing Problem (CVRP) with independent verification.
pub fn solve_vrp_named(req: &SolveVrpRequest) -> Result<Value> {
    let t0 = Instant::now();
    if req.capacity <= 0 {
        return Err(format!(
            "vehicle capacity must be > 0 (got {})",
            req.capacity
        ));
    }
    if req.customers.is_empty() {
        return Err("customers list must contain at least one customer".into());
    }
    if !req.depot.x.is_finite() || !req.depot.y.is_finite() {
        return Err("depot coordinates (x, y) must be finite".into());
    }
    let depot_name = req
        .depot
        .name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Depot".to_string());
    let mut coords = Vec::with_capacity(req.customers.len() + 1);
    coords.push((req.depot.x, req.depot.y));
    let mut demands = Vec::with_capacity(req.customers.len());
    for c in &req.customers {
        if !c.x.is_finite() || !c.y.is_finite() {
            return Err(format!("customer '{}' has non-finite coordinates", c.name));
        }
        if c.demand < 0 {
            return Err(format!(
                "customer '{}' has negative demand ({})",
                c.name, c.demand
            ));
        }
        if c.demand > req.capacity {
            return Err(format!(
                "customer '{}' demand ({}) exceeds vehicle capacity ({}); split delivery or increase capacity",
                c.name, c.demand, req.capacity
            ));
        }
        coords.push((c.x, c.y));
        demands.push(c.demand);
    }

    let tl = clamp_duration(req.time_limit_ms.or(Some(1_500.0)));
    let sol = vrp::solve_mega_cvrp_kd(&coords, &demands, req.capacity, tl);
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;

    let named_routes: Vec<Value> = sol
        .routes
        .iter()
        .enumerate()
        .map(|(r_idx, route)| {
            let mut stops = Vec::with_capacity(route.len() + 2);
            stops.push(depot_name.clone());
            let mut load = 0i64;
            let mut dist = 0.0f64;
            let mut prev = coords[0];
            for &cust_idx in route {
                if let Some(cust) = req.customers.get(cust_idx.saturating_sub(1)) {
                    stops.push(cust.name.clone());
                    load += cust.demand as i64;
                    let cur = (cust.x, cust.y);
                    dist += (cur.0 - prev.0).hypot(cur.1 - prev.1);
                    prev = cur;
                }
            }
            dist += (coords[0].0 - prev.0).hypot(coords[0].1 - prev.1);
            stops.push(depot_name.clone());
            json!({
                "vehicle": r_idx + 1,
                "stops": stops,
                "load": load,
                "capacity": req.capacity,
                "distance": dist,
            })
        })
        .collect();

    Ok(json!({
        "verified": sol.verified,
        "total_distance": sol.total_distance,
        "initial_distance": sol.initial_distance,
        "num_routes": sol.num_routes,
        "num_customers": req.customers.len(),
        "moves_accepted": sol.moves_accepted,
        "routes": named_routes,
        "wall_ms": wall_ms,
    }))
}

/// Validate `.hxm` syntax & semantics without running search (fast agent pre-flight check).
pub fn check_hxm_source(source: &str, input_data: Option<&str>) -> Value {
    match hxm::prepare(source, &BTreeMap::new(), &BTreeMap::new(), input_data) {
        Ok(script) => {
            let m = script.model();
            json!({
                "ok": true,
                "num_vars": m.vars.len(),
                "num_constraints": m.constraints.len(),
                "num_objectives": m.objectives.len(),
                "num_nodes": m.nodes.len(),
            })
        }
        Err(err) => {
            let (line, col) = parse_line_col(&err);
            json!({
                "ok": false,
                "error": err,
                "line": line,
                "column": col,
                "hint": "Remember HXM array literals use braces `{1, 2, 3}` inside `function input()` and half-open loops use `for [i in 0...N] { ... }`.",
            })
        }
    }
}

fn parse_line_col(err: &str) -> (Option<usize>, Option<usize>) {
    let mut parts = err.split(':');
    let line = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
    let col = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
    (line, col)
}

/// Universal multi-paradigm text solver (`hxm`, `lp`, `mps`, `nl`, `fzn`).
pub fn solve_text_model(req: &SolveTextRequest) -> Result<Value> {
    let t0 = Instant::now();
    let tl = clamp_duration(req.time_limit_ms);
    let fmt = req.format.trim().to_ascii_lowercase();
    match fmt.as_str() {
        "hxm" => {
            let script = hxm::prepare(
                &req.source,
                &BTreeMap::new(),
                &BTreeMap::new(),
                req.input_data.as_deref(),
            )?;
            let mut opt = script.options.clone();
            opt.time_limit = Some(tl);
            opt.seed = req.seed;
            let exec = script.execute(&opt)?;
            let mut val = serde_json::to_value(&exec.solution).map_err(|e| e.to_string())?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("wall_ms".into(), json!(t0.elapsed().as_secs_f64() * 1e3));
                if let Some(out) = exec.output {
                    obj.insert("console".into(), json!(out.console));
                }
            }
            Ok(val)
        }
        "mps" | "lp" => {
            let parsed = if fmt == "mps" {
                mps::parse(&req.source)?
            } else if req.emit_vipr {
                lp_fmt::parse_for_proof(&req.source)?
            } else {
                lp_fmt::parse(&req.source)?
            };
            if req.diagnose_iis {
                let res = iis::compute_iis(&parsed.lp, Some(tl));
                return Ok(json!({
                    "iis": res,
                    "wall_ms": t0.elapsed().as_secs_f64() * 1e3,
                }));
            }
            if req.emit_vipr {
                let dl = make_deadline(Some(tl));
                let (res, cert_opt) =
                    mip::solve_mip_with_vipr(&parsed.lp, parsed.integer_obj, req.seed, dl, 50_000);
                let sol = mps::format_result(&parsed, res);
                let vipr = cert_opt
                    .map(|c| c.export_vipr(&parsed.lp, parsed.maximize))
                    .transpose()?;
                let mut val = serde_json::to_value(&sol).map_err(|e| e.to_string())?;
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("vipr_proof".into(), json!(vipr));
                    obj.insert("wall_ms".into(), json!(t0.elapsed().as_secs_f64() * 1e3));
                }
                return Ok(val);
            }
            let sol = mps::solve(&parsed, req.seed, Some(tl));
            let mut val = serde_json::to_value(&sol).map_err(|e| e.to_string())?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("wall_ms".into(), json!(t0.elapsed().as_secs_f64() * 1e3));
            }
            Ok(val)
        }
        "nl" => match nl_fmt::parse_program(&req.source)? {
            nl_fmt::NlProgram::Linear(parsed) => {
                let sol = mps::solve(&parsed, req.seed, Some(tl));
                let mut val = serde_json::to_value(&sol).map_err(|e| e.to_string())?;
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("wall_ms".into(), json!(t0.elapsed().as_secs_f64() * 1e3));
                }
                Ok(val)
            }
            nl_fmt::NlProgram::Nonlinear(model) => {
                let opt = crate::Options {
                    seed: req.seed,
                    time_limit: Some(tl),
                    ..crate::Options::default()
                };
                let sol = crate::solve(&model, &opt)?;
                let mut val = serde_json::to_value(&sol).map_err(|e| e.to_string())?;
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("wall_ms".into(), json!(t0.elapsed().as_secs_f64() * 1e3));
                }
                Ok(val)
            }
        },
        "fzn" => {
            let model = fzn_fmt::parse(&req.source)?;
            let sol = fzn_fmt::solve(&model, Some(tl));
            let mut val = serde_json::to_value(&sol).map_err(|e| e.to_string())?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("wall_ms".into(), json!(t0.elapsed().as_secs_f64() * 1e3));
            }
            Ok(val)
        }
        other => Err(format!(
            "unsupported format '{other}'; expected one of 'hxm', 'lp', 'mps', 'nl', or 'fzn'"
        )),
    }
}

/// Machine-readable solver capabilities for AI agent self-discovery.
pub fn capabilities_json() -> Value {
    json!({
        "name": "kortral",
        "version": env!("CARGO_PKG_VERSION"),
        "safe_rust": true,
        "wasm_supported": true,
        "lean4_kernel": {
            "name": "KortralCert",
            "path": "formal/kortralcert",
            "theorems": 33,
            "zero_sorry": true
        },
        "paradigms": [
            "LP (Dual/Primal Simplex, HSD/Mehrotra Barrier, Crossover)",
            "MILP (Event-Queue Presolve, Work-Stealing B&C, Cuts, ALNS, IIS, VIPR)",
            "CVRP / VRPTW (Bandit-SISR/HGS + Exact Branch-Price-and-Cut)",
            "CP-SAT & Scheduling (CDCL/LCG, FlatZinc .fzn, Job-Shop)",
            "NLP & Global Nonconvex MINLP (TemplateBlock AD, Spatial B&C)"
        ],
        "formats": ["json-model", "vrp-json", "hxm", "lp", "mps", "nl", "fzn"],
        "mcp_tools": [
            "kortral_solve_model",
            "kortral_diagnose_iis",
            "kortral_pareto_sweep",
            "kortral_solve_vrp",
            "kortral_solve_text",
            "kortral_check_hxm",
            "kortral_capabilities"
        ],
        "default_time_limit_ms": DEFAULT_TIME_LIMIT_MS,
        "max_time_limit_ms": MAX_TIME_LIMIT_MS
    })
}
