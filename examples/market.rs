//! Benchmark adapter. Time parsing and solving separately, then export a
//! witness to the independent checker outside the measured solve interval.
use edgesolver::{Result, hxm, solve};
use std::{
    collections::BTreeMap,
    env, fs,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    if !(6..=7).contains(&args.len()) {
        return Err("market MODEL DATA SEED SECONDS OUTPUT [THREADS]".into());
    }
    let source = fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
    let input = fs::read_to_string(&args[2]).map_err(|e| e.to_string())?;
    let seed = args[3].parse().map_err(|_| "invalid seed")?;
    let seconds = args[4].parse().map_err(|_| "invalid budget")?;
    let strings = BTreeMap::from([
        ("solFileName".into(), args[5].clone()),
        ("outFileName".into(), args[5].clone()),
    ]);
    let t = Instant::now();
    let script = hxm::prepare(&source, &BTreeMap::new(), &strings, Some(&input))?;
    let mut opts = script.options.clone();
    opts.seed = seed;
    if let Some(count) = args.get(6) {
        opts.threads = count.parse().map_err(|_| "invalid thread count")?;
    }
    opts.time_limit = Some(Duration::from_secs(seconds));
    opts.starts = 10_000;
    opts.iterations = 250_000_000;
    let setup = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let solution = solve(script.model(), &opts)?;
    let elapsed = t.elapsed().as_secs_f64();
    if solution.violation == 0. {
        let output = script.output(&solution)?;
        let mut dest = fs::File::create_new(&args[5]).map_err(|e| e.to_string())?;
        use std::io::Write;
        dest.write_all(output.file.ok_or("missing solution output")?.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    println!(
        "{}",
        serde_json::json!({"setup":setup,"elapsed":elapsed,"solution":solution})
    );
    Ok(())
}
