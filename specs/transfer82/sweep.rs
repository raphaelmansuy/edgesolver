// Compile with sweep.sh, which appends the shared scoring helpers.
use edgesolver::lp::LinearProgram;
use std::{hint::black_box, time::Instant};
mod jump {
    include!("jump_body.rs");
}

fn main() {
    println!("degree,all_candidates,sweep_candidates,all_us,sweep_us,minimum");
    for n in [128, 512, 2048, 8192, 13295] {
        // Minimize sum |x-i|. The exact optimum is a median and the
        // minimum value is floor(n^2/4), independently of enumeration.
        let values: Vec<_> = (0..n).map(|i| i as f64).collect();
        let p = LinearProgram::from_triplets(
            1,
            n,
            0.,
            vec![0.],
            vec![-1.],
            vec![n as f64],
            values.clone(),
            values,
            vec![false],
            vec![],
            (0..n).map(|i| (i, 0, 1.)).collect(),
        );
        let act = vec![0.; n];
        let weights = vec![1.; n];
        let mut sweep = jump::Sweep::default();
        let mut moves = Vec::new();
        let mut times = [vec![], vec![]];
        let mut counts = [0; 2];
        let minimum = (n * n / 4) as f64;
        for repeat in 0..5 {
            for mode in [repeat % 2, 1 - repeat % 2] {
                let start = Instant::now();
                moves.clear();
                if mode == 0 {
                    for i in 0..n {
                        push_candidate(&mut moves, p.lc[i], -1., n as f64, false, 0.);
                    }
                    moves.extend([-1., n as f64]);
                    moves.sort_unstable_by(f64::total_cmp);
                    moves.dedup();
                } else {
                    sweep.candidates(&p, 0, 0., &act, &weights, 0., &mut moves);
                }
                let best = black_box(&moves)
                    .iter()
                    .map(|&x| {
                        (0..n)
                            .map(|i| row_viol(act[i] + p.col_val[i] * x, p.lc[i], p.uc[i]))
                            .sum::<f64>()
                    })
                    .fold(f64::INFINITY, f64::min);
                times[mode].push(start.elapsed().as_nanos());
                counts[mode] = moves.len();
                assert_eq!(best, minimum);
            }
        }
        times.iter_mut().for_each(|t| t.sort_unstable());
        println!(
            "{n},{},{},{},{},{minimum}",
            counts[0],
            counts[1],
            times[0][2] as f64 / 1000.,
            times[1][2] as f64 / 1000.
        );
    }
}
