#![forbid(unsafe_code)]
use kortral::{Result, cluster, fzn_fmt, hxm, lp_fmt, median::Graph, mps, nl_fmt};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    process::ExitCode,
    time::Duration,
};

const HELP:&str="kortral MODEL.hxm [inFileName=FILE] [solFileName=FILE | outFileName=FILE] [name=VALUE ...] [--generic] [hxSeed=N] [hxNbThreads=N] [hxIterationLimit=N] [hxTimeLimit=SECONDS] [--starts N] [--exact-limit N] [--expansion-limit N]
kortral MODEL.mps [hxSeed=N] [hxTimeLimit=SECONDS] [--proof OUT.vipr] [--iis]
kortral MODEL.lp [hxSeed=N] [hxTimeLimit=SECONDS] [--proof OUT.vipr] [--iis]
kortral MODEL.nl [hxSeed=N] [hxTimeLimit=SECONDS]
kortral MODEL.fzn [hxTimeLimit=SECONDS]
kortral --solve-json [FILE|-] [--iis] [--duals] [--slacks] [--lean4-cert] [--nonzero-only] [hxTimeLimit=SECONDS] [hxSeed=N]
kortral --pareto-json [FILE|-] [hxTimeLimit=SECONDS] [hxSeed=N]
kortral --solve-vrp [FILE|-] [hxTimeLimit=SECONDS]
kortral --check-hxm [FILE|-]
kortral --mcp
kortral --mcp-http [--bind 127.0.0.1:8080] [--path /mcp] [--allow-origin ORIGIN] [--auth-token TOKEN] [--max-body-bytes N]
kortral --capabilities
kortral --version
kortral pmedian GRAPH [--seed N] [--starts N]
kortral kmeans CSV K [--seed N] [--starts N]
kortral --lsp
Result is JSON. See specs/02-hxm.md and skills/kortral/SKILL.md for modeling & AI agent usage.";
fn read(path: &str) -> Result<String> {
    if path == "-" {
        let mut buf = String::new();
        io::Read::read_to_string(&mut io::stdin().lock(), &mut buf)
            .map_err(|e| format!("stdin: {e}"))?;
        return Ok(buf);
    }
    fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}
fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    s.parse().map_err(|_| format!("invalid number {s}"))
}
fn json(v: impl serde::Serialize) -> Result<()> {
    let mut out = io::BufWriter::with_capacity(64 * 1024, io::stdout().lock());
    serde_json::to_writer_pretty(&mut out, &v).map_err(|e| e.to_string())?;
    out.write_all(b"\n")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}
fn run() -> Result<()> {
    let mut args = env::args().skip(1);
    let cmd = args.next().ok_or(HELP)?;
    if matches!(cmd.as_str(), "-h" | "--help") {
        println!("{HELP}");
        return Ok(());
    }
    if matches!(cmd.as_str(), "-V" | "--version") {
        println!("kortral {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if cmd == "--capabilities" {
        return json(kortral::agent::capabilities_json());
    }
    if cmd == "--mcp" {
        return kortral::mcp::serve_stdio();
    }
    if cmd == "--mcp-http" {
        let mut cfg = kortral::mcp_http::HttpConfig::default();
        if let Ok(b) = env::var("KORTRAL_MCP_BIND")
            && !b.trim().is_empty()
        {
            cfg.bind = b;
        }
        if let Ok(raw_toks) = env::var("KORTRAL_MCP_AUTH_TOKEN") {
            cfg.auth_tokens.extend(
                raw_toks
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from),
            );
        }
        if let Ok(raw_origs) = env::var("KORTRAL_MCP_ALLOW_ORIGINS") {
            cfg.allowed_origins.extend(
                raw_origs
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from),
            );
        }
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--bind" => cfg.bind = args.next().ok_or(HELP)?,
                "--path" => cfg.path = args.next().ok_or(HELP)?,
                "--allow-origin" => cfg.allowed_origins.push(args.next().ok_or(HELP)?),
                "--auth-token" => cfg.auth_tokens.push(args.next().ok_or(HELP)?),
                "--max-body-bytes" => cfg.max_body_bytes = number(&args.next().ok_or(HELP)?)?,
                _ => return Err(format!("unknown argument {arg}")),
            }
        }
        return kortral::mcp_http::serve_http(cfg);
    }
    if cmd == "--lsp" {
        return kortral::lsp::serve_stdio();
    }
    if cmd == "--check-hxm" {
        let src_path = args.next().unwrap_or_else(|| "-".to_string());
        let src = read(&src_path)?;
        return json(kortral::agent::check_hxm_source(&src, None));
    }
    if cmd == "--pareto-json" {
        let mut src_path = "-".to_string();
        let mut tl_ms: Option<f64> = None;
        let mut seed_arg: Option<u64> = None;
        for arg in args {
            if let Some(rest) = arg.strip_prefix("hxTimeLimit=") {
                let s: f64 = number(rest)?;
                tl_ms = Some(s.max(0.0) * 1e3);
            } else if let Some(rest) = arg.strip_prefix("hxSeed=") {
                seed_arg = Some(number(rest)?);
            } else if !arg.starts_with("--") {
                src_path = arg;
            } else {
                return Err(format!("unknown argument {arg}"));
            }
        }
        let raw = read(&src_path)?;
        let mut req: kortral::agent::ParetoSweepRequest =
            serde_json::from_str(&raw).map_err(|e| format!("invalid Pareto JSON: {e}"))?;
        if tl_ms.is_some() {
            req.time_limit_ms = tl_ms;
        }
        if let Some(s) = seed_arg {
            req.seed = s;
        }
        return json(kortral::agent::pareto_sweep_named(&req)?);
    }
    if cmd == "--solve-vrp" {
        let mut src_path = "-".to_string();
        let mut tl_ms: Option<f64> = None;
        for arg in args {
            if let Some(rest) = arg.strip_prefix("hxTimeLimit=") {
                let s: f64 = number(rest)?;
                tl_ms = Some(s.max(0.0) * 1e3);
            } else if !arg.starts_with("--") {
                src_path = arg;
            } else {
                return Err(format!("unknown argument {arg}"));
            }
        }
        let raw = read(&src_path)?;
        let mut req: kortral::agent::SolveVrpRequest =
            serde_json::from_str(&raw).map_err(|e| format!("invalid VRP JSON: {e}"))?;
        if tl_ms.is_some() {
            req.time_limit_ms = tl_ms;
        }
        return json(kortral::agent::solve_vrp_named(&req)?);
    }
    if cmd == "--solve-json" {
        let mut src_path = "-".to_string();
        let mut iis_flag = false;
        let mut duals_flag = false;
        let mut slacks_flag = false;
        let mut lean4_flag = false;
        let mut nonzero_flag: Option<bool> = None;
        let mut tl_ms: Option<f64> = None;
        let mut seed_arg: Option<u64> = None;
        for arg in args {
            match arg.as_str() {
                "--iis" => iis_flag = true,
                "--duals" => duals_flag = true,
                "--slacks" => slacks_flag = true,
                "--lean4-cert" => lean4_flag = true,
                "--nonzero-only" => nonzero_flag = Some(true),
                _ if arg.starts_with("hxTimeLimit=") => {
                    let s: f64 = number(arg.trim_start_matches("hxTimeLimit="))?;
                    tl_ms = Some(s.max(0.0) * 1e3);
                }
                _ if arg.starts_with("hxSeed=") => {
                    seed_arg = Some(number(arg.trim_start_matches("hxSeed="))?);
                }
                _ if !arg.starts_with("--") => src_path = arg,
                _ => return Err(format!("unknown argument {arg}")),
            }
        }
        let raw = read(&src_path)?;
        if iis_flag {
            let mut req: kortral::agent::DiagnoseIisRequest =
                serde_json::from_str(&raw).map_err(|e| format!("invalid JSON model: {e}"))?;
            if tl_ms.is_some() {
                req.time_limit_ms = tl_ms;
            }
            return json(kortral::agent::diagnose_named_iis(&req)?);
        }
        let mut req: kortral::agent::SolveModelRequest =
            serde_json::from_str(&raw).map_err(|e| format!("invalid JSON model: {e}"))?;
        if tl_ms.is_some() {
            req.time_limit_ms = tl_ms;
        }
        if let Some(s) = seed_arg {
            req.seed = s;
        }
        if duals_flag {
            req.compute_duals = true;
        }
        if slacks_flag {
            req.include_slacks = true;
        }
        if lean4_flag {
            req.emit_lean4_cert = true;
        }
        if nonzero_flag.is_some() {
            req.nonzero_only = nonzero_flag;
        }
        return json(kortral::agent::solve_named_model(&req)?);
    }
    let special = matches!(cmd.as_str(), "kmeans" | "pmedian");
    let path = if special {
        args.next().ok_or(HELP)?
    } else {
        cmd.clone()
    };
    let k = if cmd == "kmeans" {
        number(&args.next().ok_or(HELP)?)?
    } else {
        0
    };
    let (mut starts, mut seed, mut exact, mut input) = (None, 0, None, None);
    let mut globals = BTreeMap::new();
    let mut strings = BTreeMap::new();
    let mut output = None;
    let mut proof_path: Option<String> = None;
    let mut compute_iis_flag = false;
    let mut generic = false;
    let mut expansion_limit = hxm::DEFAULT_EXPANSION_LIMIT;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--generic" if !special => generic = true,
            "--starts" => starts = Some(number(&args.next().ok_or(HELP)?)?),
            "--seed" if special => seed = number(&args.next().ok_or(HELP)?)?,
            "--expansion-limit" if !special => expansion_limit = number(&args.next().ok_or(HELP)?)?,
            "--exact-limit" if !special => exact = Some(number(&args.next().ok_or(HELP)?)?),
            "--proof" if !special => proof_path = Some(args.next().ok_or(HELP)?),
            "--iis" if !special => compute_iis_flag = true,
            _ if !special => {
                let (key, val) = arg
                    .split_once('=')
                    .ok_or_else(|| format!("unknown argument {arg}"))?;
                if key == "inFileName" {
                    input = Some(read(val)?);
                    strings.insert(key.to_string(), val.to_string());
                } else if matches!(key, "solFileName" | "outFileName") {
                    if output.is_some() {
                        return Err("only one output path allowed".into());
                    }
                    output = Some(val.to_string());
                    strings.insert(key.to_string(), val.to_string());
                } else if let Ok(x) = val.parse::<f64>() {
                    globals.insert(key.to_string(), x);
                } else if key.starts_with("hx") {
                    return Err(format!("invalid parameter {key}"));
                } else {
                    strings.insert(key.to_string(), val.to_string());
                }
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    if proof_path.is_some()
        && (compute_iis_flag || !(path.ends_with(".mps") || path.ends_with(".lp")))
    {
        return Err("--proof requires an MPS or LP solve without --iis".into());
    }
    let started = std::time::Instant::now();
    let source = read(&path)?;
    match cmd.as_str() {
        "pmedian" => json(Graph::parse(&source)?.solve(seed, starts.unwrap_or(12))?),
        "kmeans" => json(cluster::solve(
            &cluster::parse_csv(&source)?,
            k,
            seed,
            starts.unwrap_or(12),
        )?),
        _ if path.ends_with(".mps") || path.ends_with(".lp") => {
            let parsed = if path.ends_with(".mps") {
                mps::parse(&source).map_err(|e| format!("{path}: {e}"))?
            } else {
                let reader = if proof_path.is_some() {
                    lp_fmt::parse_for_proof
                } else {
                    lp_fmt::parse
                };
                reader(&source).map_err(|e| format!("{path}: {e}"))?
            };
            let mps_seed = globals.get("hxSeed").map_or(seed, |&v| v as u64);
            let mps_time = globals
                .get("hxTimeLimit")
                .map(|&s| Duration::from_secs_f64(s.max(0.0)));
            if compute_iis_flag {
                let iis = kortral::iis::compute_iis(&parsed.lp, mps_time);
                return json(iis);
            }
            if let Some(ref pp) = proof_path {
                let dl = mps_time.map(|d| std::time::Instant::now() + d);
                let (res, cert_opt) = kortral::mip::solve_mip_with_vipr(
                    &parsed.lp,
                    parsed.integer_obj,
                    mps_seed,
                    dl,
                    50_000,
                );
                let cert = cert_opt.ok_or("could not establish a complete optimality proof")?;
                let proof = cert.export_vipr(&parsed.lp, parsed.maximize)?;
                let mut file = fs::File::create_new(pp).map_err(|e| format!("{pp}: {e}"))?;
                file.write_all(proof.as_bytes())
                    .map_err(|e| format!("{pp}: {e}"))?;
                #[derive(serde::Serialize)]
                struct Proven<'a> {
                    #[serde(flatten)]
                    solution: mps::MpsSolution,
                    vipr_columns: &'a [String],
                }
                return json(Proven {
                    solution: mps::format_result(&parsed, res),
                    vipr_columns: &parsed.lp.var_names,
                });
            }
            // Charge input and parsing once. Keep a bounded allowance for
            // postsolve and serializing the original-space decisions.
            let budget = mps_time.map(|limit| {
                let reserve = Duration::from_micros(
                    32_000 + parsed.lp.num_vars as u64 + parsed.lp.row_val.len() as u64 / 6,
                )
                .min(limit / 5);
                limit
                    .saturating_sub(started.elapsed())
                    .saturating_sub(reserve)
            });
            json(mps::solve(&parsed, mps_seed, budget))
        }
        _ if path.ends_with(".fzn") => {
            let parsed = fzn_fmt::parse(&source).map_err(|e| format!("{path}: {e}"))?;
            let fzn_time = globals
                .get("hxTimeLimit")
                .map(|&s| Duration::from_secs_f64(s.max(0.0)));
            json(fzn_fmt::solve(&parsed, fzn_time))
        }
        _ if path.ends_with(".nl") => {
            let nl_seed = globals.get("hxSeed").map_or(seed, |&v| v as u64);
            let nl_time = globals
                .get("hxTimeLimit")
                .map(|&s| Duration::from_secs_f64(s.max(0.0)));
            match nl_fmt::parse_program(&source).map_err(|e| format!("{path}: {e}"))? {
                nl_fmt::NlProgram::Linear(parsed) => json(mps::solve(&parsed, nl_seed, nl_time)),
                nl_fmt::NlProgram::Nonlinear(model) => {
                    let opt = kortral::Options {
                        seed: nl_seed,
                        time_limit: nl_time,
                        ..kortral::Options::default()
                    };
                    let sol = kortral::solve(&model, &opt).map_err(|e| format!("{path}: {e}"))?;
                    json(sol)
                }
            }
        }
        _ => {
            let script = hxm::Template::parse(&source)
                .and_then(|p| {
                    p.bind_with_limit(&globals, &strings, input.as_deref(), expansion_limit)
                })
                .map_err(|e| format!("{path}:{e}"))?;
            let mut opt = script.options.clone();
            opt.generic = generic;
            if let Some(n) = starts {
                opt.starts = n
            }
            if let Some(n) = exact {
                opt.exact_limit = n
            }
            let result = script.execute(&opt).map_err(|e| format!("{path}:{e}"))?;
            if let Some(rendered) = result.output {
                eprint!("{}", rendered.console);
                if let (Some(dest), Some(text)) = (output, rendered.file) {
                    let mut f = fs::File::create_new(&dest).map_err(|e| format!("{dest}: {e}"))?;
                    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
                }
            }
            json(result.solution)
        }
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kortral: {e}");
            ExitCode::FAILURE
        }
    }
}
