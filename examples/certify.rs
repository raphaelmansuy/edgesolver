use edgesolver::{certify_job_shop, hxm};
use std::{env, fs, time::Duration};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = env::args().collect();
    if a.len() != 7 {
        return Err("certify MODEL DATA SCHEDULE SECONDS THREADS DEPTH".into());
    }
    let (m, mut opt) = hxm::compile(
        &fs::read_to_string(&a[1])?,
        &Default::default(),
        Some(&fs::read_to_string(&a[2])?),
    )?;
    let input: serde_json::Value = serde_json::from_slice(&fs::read(&a[3])?)?;
    let orders: Vec<Vec<usize>> = serde_json::from_value(input["orders"].clone())?;
    opt.time_limit = Some(Duration::from_secs(a[4].parse()?));
    opt.threads = a[5].parse()?;
    opt.iterations = 1_000_000_000;
    let result = certify_job_shop(&m, &orders, &opt, a[6].parse()?)?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
