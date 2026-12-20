//! Standalone paired benchmark of a frozen adjacent-rotation score pass.
//! Inputs are eight little-endian u32 values per arc from scripts/swap-rows.py.
#[cfg(target_os = "macos")]
fn main() -> Result<(), String> {
    use metal::*;
    use std::{env, fs, hint::black_box, time::Instant};
    let file = env::args().nth(1).ok_or("swaps ROWS.bin")?;
    let data = fs::read(file).map_err(|e| e.to_string())?;
    if data.is_empty() || data.len() % 32 != 0 || data.len() > 32 * 2_000_000 {
        return Err("invalid swap row count".into());
    }
    let count = (data.len() / 32) as u32;
    let rows = data
        .chunks_exact(32)
        .map(|row| {
            std::array::from_fn::<_, 8, _>(|k| {
                u32::from_le_bytes(row[4 * k..4 * k + 4].try_into().unwrap())
            })
        })
        .collect::<Vec<_>>();
    let mut cpu = vec![0u32; count as usize];
    let start = Instant::now();
    let device = Device::system_default().ok_or("Metal device unavailable")?;
    let lib =
        device.new_library_with_source(include_str!("swaps.metal"), &CompileOptions::new())?;
    let kernel = lib.get_function("swap_cost", None)?;
    let pipeline = device.new_compute_pipeline_state_with_function(&kernel)?;
    let queue = device.new_command_queue();
    let init = start.elapsed().as_secs_f64() * 1000.;
    println!("arcs,trial,init_ms,cpu_us,metal_us");
    for trial in 0..11 {
        objc::rc::autoreleasepool(|| -> Result<(), String> {
            let mut scalar = || -> Result<f64, String> {
                let clock = Instant::now();
                for (v, &[left, rx, px, qx, right, ry, py, qy]) in
                    cpu.iter_mut().zip(black_box(&rows))
                {
                    let y = left.max(ry).checked_add(py).ok_or("overflow")?;
                    let x = y.max(rx).checked_add(px).ok_or("overflow")?;
                    *v = y
                        .checked_add(qy)
                        .ok_or("overflow")?
                        .max(x.checked_add(qx.max(right)).ok_or("overflow")?);
                }
                Ok(clock.elapsed().as_secs_f64() * 1e6)
            };
            let metal = || -> Result<(Vec<u32>, f64), String> {
                let clock = Instant::now();
                let input = device.new_buffer_with_data(
                    data.as_ptr().cast(),
                    data.len() as u64,
                    MTLResourceOptions::StorageModeShared,
                );
                let out =
                    device.new_buffer(4 * count as u64, MTLResourceOptions::StorageModeShared);
                let cmd = queue.new_command_buffer();
                let enc = cmd.new_compute_command_encoder();
                enc.set_compute_pipeline_state(&pipeline);
                enc.set_buffer(0, Some(&input), 0);
                enc.set_buffer(1, Some(&out), 0);
                enc.set_bytes(2, 4, (&count as *const u32).cast());
                let width = pipeline.max_total_threads_per_threadgroup().min(256);
                enc.dispatch_thread_groups(
                    MTLSize {
                        width: (count as u64).div_ceil(width),
                        height: 1,
                        depth: 1,
                    },
                    MTLSize {
                        width,
                        height: 1,
                        depth: 1,
                    },
                );
                enc.end_encoding();
                cmd.commit();
                cmd.wait_until_completed();
                if cmd.status() != MTLCommandBufferStatus::Completed {
                    return Err("Metal scoring failed".into());
                }
                // SAFETY: a completed kernel wrote one u32 per in-range thread.
                // The shared buffer is live and exactly count * 4 bytes long.
                let result = unsafe {
                    std::slice::from_raw_parts(out.contents().cast::<u32>(), count as usize)
                }
                .to_vec();
                Ok((result, clock.elapsed().as_secs_f64() * 1e6))
            };
            let (a, (result, b)) = if trial % 2 == 0 {
                (scalar()?, metal()?)
            } else {
                let gpu = metal()?;
                (scalar()?, gpu)
            };
            if cpu != result {
                return Err("inconsistent swap estimates".into());
            }
            println!("{count},{trial},{init:.3},{a:.3},{b:.3}");
            Ok(())
        })?;
    }
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This benchmark requires Metal on macOS.");
}
