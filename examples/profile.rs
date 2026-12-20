//! Fixed-work benchmark. Run with PROFILE_ALLOC=1 for separate allocation counts.
use edgesolver::{hxm, solve};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    env, fs,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Instant,
};
struct Counting;
#[global_allocator]
static ALLOC: Counting = Counting;
static ON: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
fn count(n: usize) {
    if ON.load(Relaxed) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n as u64, Relaxed);
    }
}
// SAFETY: every request is forwarded unchanged to the same System allocator.
// Only non-allocating atomic operations run inside the callbacks.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        count(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count(n);
        unsafe { System.realloc(p, l, n) }
    }
}
fn main() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 6 {
        return Err("usage: profile MODEL INPUT ITERATIONS THREADS REPEATS".into());
    }
    let src = fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
    let data = fs::read_to_string(&args[2]).map_err(|e| e.to_string())?;
    let iterations = args[3].parse().map_err(|_| "invalid iterations")?;
    let threads: usize = args[4].parse().map_err(|_| "invalid threads")?;
    let repeats: usize = args[5].parse().map_err(|_| "invalid repeats")?;
    let allocations = env::var_os("PROFILE_ALLOC").is_some();
    let mut globals = std::collections::BTreeMap::new();
    if let Ok(value) = env::var("PROFILE_TARGET") {
        globals.insert(
            "hxObjectiveThreshold".to_string(),
            value.parse().map_err(|_| "invalid target")?,
        );
    }
    if threads != 1 {
        globals.insert("hxNbThreads".to_string(), threads as f64);
    }
    for trial in 0..=repeats {
        let t = Instant::now();
        let (m, mut opts) = hxm::compile(&src, &globals, Some(&data))?;
        let prep = t.elapsed().as_nanos();
        opts.iterations = iterations;
        opts.time_limit = None;
        CALLS.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        ON.store(allocations, Relaxed);
        let t = Instant::now();
        let sol = solve(&m, &opts)?;
        let elapsed = t.elapsed().as_nanos();
        ON.store(false, Relaxed);
        let calls = CALLS.load(Relaxed);
        let bytes = BYTES.load(Relaxed);
        assert!(sol.probes <= iterations && sol.violation == 0.);
        println!(
            "{trial},{prep},{elapsed},{},{:?},{},{calls},{bytes}",
            sol.probes,
            sol.status,
            sol.objectives
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    Ok(())
}
