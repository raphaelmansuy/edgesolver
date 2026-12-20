use std::{
    alloc::{GlobalAlloc, Layout, System},
    env, fs,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Instant,
};
use edgesolver::hxm;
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

fn measure<T>(count: bool, f: impl FnOnce() -> T) -> (T, (u128, u64, u64)) {
    CALLS.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    ON.store(count, Relaxed);
    let t = Instant::now();
    let value = f();
    let ns = t.elapsed().as_nanos();
    ON.store(false, Relaxed);
    (value, (ns, CALLS.load(Relaxed), BYTES.load(Relaxed)))
}

fn main() -> Result<(), String> {
    use std::{collections::BTreeMap, hint::black_box};
    let args: Vec<_> = env::args().collect();
    let src = fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
    let data = if args[2] == "-" {
        None
    } else {
        Some(fs::read_to_string(&args[2]).map_err(|e| e.to_string())?)
    };
    let count = args[4] == "alloc";
    let repeats = if count {
        0
    } else {
        args[5].parse::<usize>().unwrap()
    };
    let mut globals = BTreeMap::from([
        ("hxIterationLimit".into(), args[3].parse().unwrap()),
        ("hxSeed".into(), 0.),
        ("hxTimeLimit".into(), 3600.),
        ("hxNbThreads".into(), 1.),
    ]);
    if args[1].ends_with("kmeans.hxm") {
        globals.insert("k".to_string(), 3.);
    }
    let key = if args[1].ends_with("jobshop.hxm") {
        "outFileName"
    } else {
        "solFileName"
    };
    let strings = BTreeMap::from([(key.to_string(), "output".to_string())]);
    for trial in 0..=repeats {
        let (script, setup) = measure(count, || {
            hxm::prepare(&src, &globals, &strings, data.as_deref()).unwrap()
        });
        let nodes = script.model().node_count();
        let opt = script.options.clone();
        #[cfg(legacy)]
        let (sol, search) = measure(count, || edgesolver::solve(script.model(), &opt).unwrap());
        #[cfg(legacy)]
        let (out, render) = measure(count, || script.output(&sol).unwrap());
        #[cfg(not(legacy))]
        let (verified, search) = measure(count, || script.solve(&opt).unwrap());
        #[cfg(not(legacy))]
        let (result, render) = measure(count, || verified.finish().unwrap());
        #[cfg(not(legacy))]
        let (sol, out) = (result.solution, result.output.unwrap());
        assert!(sol.violation == 0. && sol.probes <= opt.iterations && out.file.is_some());
        black_box(out);
        #[cfg(legacy)]
        let (_, json) = measure(count, || {
            black_box(serde_json::to_string_pretty(&sol).unwrap())
        });
        #[cfg(not(legacy))]
        let (_, json) = measure(count, || {
            use std::io::Write;
            let mut writer = std::io::BufWriter::with_capacity(64 * 1024, std::io::sink());
            serde_json::to_writer_pretty(black_box(&mut writer), &sol).unwrap();
            writer.flush().unwrap();
            black_box(writer);
        });
        for (phase, (ns, calls, bytes)) in [
            ("prepare", setup),
            ("solve", search),
            ("render", render),
            ("json", json),
        ] {
            println!("{trial},{nodes},{phase},{ns},{calls},{bytes}");
        }
    }
    Ok(())
}
