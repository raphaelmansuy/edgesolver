//! Optional Metal accelerators (shortest-path closure, GPU rPDHG LP, GPU Parallel Tempering Ising/Max-Cut).
//! The main solver remains safe Rust.
#![cfg(target_os = "macos")]
pub mod ising;
pub mod rpdhg;
pub mod sdp;
use metal::*;
use objc::rc::autoreleasepool;
use edgesolver::{Result, median::Graph};

pub struct Backend {
    device: Device,
    queue: CommandQueue,
    pipeline: ComputePipelineState,
}
impl Backend {
    pub fn new() -> Result<Self> {
        autoreleasepool(|| {
            let device = Device::system_default().ok_or("Metal device unavailable")?;
            let lib = device
                .new_library_with_source(include_str!("closure.metal"), &CompileOptions::new())?;
            let kernel = lib.get_function("closure", None)?;
            let pipeline = device.new_compute_pipeline_state_with_function(&kernel)?;
            if pipeline.max_total_threads_per_threadgroup() < 256 {
                return Err("Metal device does not support a 16x16 threadgroup".into());
            }
            let queue = device.new_command_queue();
            Ok(Self {
                device,
                queue,
                pipeline,
            })
        })
    }
    pub fn parse(&self, input: &str) -> Result<Graph> {
        Graph::parse_with(input, |d, n| self.close(d, n))
    }
    pub fn close(&self, d: &mut [u16], n: usize) -> Result<()> {
        if !(1..=2000).contains(&n) || d.len() != n * n {
            return Err("invalid matrix size".into());
        }
        let pitch = n.next_multiple_of(16);
        let tiles = (pitch / 16) as u64;
        let mut data = vec![u16::MAX; pitch * pitch];
        for (src, dst) in d.chunks_exact(n).zip(data.chunks_exact_mut(pitch)) {
            dst[..n].copy_from_slice(src)
        }
        autoreleasepool(|| {
            let buf = self.device.new_buffer_with_data(
                data.as_ptr().cast(),
                size_of_val(&data[..]) as u64,
                MTLResourceOptions::StorageModeShared,
            );
            let commands = self.queue.new_command_buffer();
            for p in 0..tiles {
                for (phase, (width, height)) in [(1, 1), (tiles - 1, 2), (tiles - 1, tiles - 1)]
                    .into_iter()
                    .enumerate()
                {
                    if width == 0 {
                        continue;
                    }
                    let enc = commands.new_compute_command_encoder();
                    let args = [pitch as u32, p as u32, phase as u32, 0];
                    enc.set_compute_pipeline_state(&self.pipeline);
                    enc.set_buffer(0, Some(&buf), 0);
                    enc.set_bytes(1, size_of_val(&args) as u64, args.as_ptr().cast());
                    enc.dispatch_thread_groups(
                        MTLSize {
                            width,
                            height,
                            depth: 1,
                        },
                        MTLSize {
                            width: 16,
                            height: 16,
                            depth: 1,
                        },
                    );
                    enc.end_encoding();
                }
            }
            commands.commit();
            commands.wait_until_completed();
            if commands.status() != MTLCommandBufferStatus::Completed {
                return Err("Metal closure dispatch failed".into());
            }
            // SAFETY: the shared buffer copied pitch² initialized u16 values,
            // its only GPU writer has finished and buf lives through the copy.
            let result =
                unsafe { std::slice::from_raw_parts(buf.contents().cast::<u16>(), pitch * pitch) };
            for (dst, src) in d.chunks_exact_mut(n).zip(result.chunks_exact(pitch)) {
                dst.copy_from_slice(&src[..n]);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a Metal device"]
    fn partial_tiles_match_scalar_closure() {
        let gpu = Backend::new().unwrap();
        for n in [1, 15, 16, 17, 32, 55, 127, 251] {
            let mut d: Vec<u16> = (0..n * n)
                .map(|k| {
                    if k % n == k / n {
                        0
                    } else if k % 3 == 0 {
                        u16::MAX
                    } else {
                        ((k * 317 + 5) % 61000) as u16
                    }
                })
                .collect();
            let mut other = d.clone();
            gpu.close(&mut other, n).unwrap();
            for k in 0..n {
                for i in 0..n {
                    for j in 0..n {
                        d[i * n + j] = d[i * n + j].min(d[i * n + k].saturating_add(d[k * n + j]));
                    }
                }
            }
            assert_eq!(d, other);
        }
    }
}
