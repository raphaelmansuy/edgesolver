//! Run a large HXM model and emit its actual output file without a second
//! copy of all named decisions. Replay the orders independently afterwards.
use edgesolver::{Result, hxm};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    time::{Duration, Instant},
};
fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 7 {
        return Err("industrial MODEL INPUT SEED SECONDS OUTPUT THREADS".into());
    }
    let source = fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
    let input = fs::read_to_string(&args[2]).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let script = hxm::Template::parse(&source)?.bind_with_limit(
        &Default::default(),
        &BTreeMap::from([("outFileName".into(), args[5].clone())]),
        Some(&input),
        10_000_000,
    )?;
    let setup = start.elapsed();
    let mut opt = script.options.clone();
    opt.threads = args[6].parse().map_err(|_| "threads")?;
    opt.time_limit = Some(Duration::from_secs(args[4].parse().map_err(|_| "seconds")?));
    opt.starts = 10000;
    opt.seed = args[3].parse().map_err(|_| "seed")?;
    opt.iterations = 250_000_000;
    let clock = Instant::now();
    let solved = script.solve(&opt)?;
    let elapsed = clock.elapsed();
    let sol = solved.solution();
    if sol.violation != 0. || sol.method != "critical-path" {
        return Err("expected feasible job shop".into());
    }
    let output = Instant::now();
    let result = solved.finish()?;
    let orders = result
        .output
        .and_then(|o| o.file)
        .ok_or("missing order file")?;
    fs::File::create_new(&args[5])
        .and_then(|mut f| f.write_all(orders.as_bytes()))
        .map_err(|e| e.to_string())?;
    let s = result.solution;
    println!(
        "{}",
        serde_json::json!({"setup_s":setup.as_secs_f64(),"solve_s":elapsed.as_secs_f64(),"output_s":output.elapsed().as_secs_f64(),"lb":s.lower_bound,"ub":s.objectives[0] as u32,"status":s.status,"probes":s.probes,"starts":s.starts,"repairs":s.repairs,"incremental_nodes":s.incremental_nodes})
    );
    Ok(())
}
