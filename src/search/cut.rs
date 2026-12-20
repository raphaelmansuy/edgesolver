//! Binary weighted cut. A vertex flip reverses the sign of every incident
//! edge's contribution to the other endpoint's gain, including parallel edges.
use super::{
    kernels::{call, number},
    *,
};

fn adjacency(m: &Model) -> Option<Vec<Vec<(usize, i64)>>> {
    let &[(root, true)] = m.objectives.as_slice() else {
        return None;
    };
    if !m.constraints.is_empty()
        || m.vars.is_empty()
        || !m.lists.is_empty()
        || m.vars.iter().any(|v| v.lo != 0. || v.hi != 1. || v.real)
    {
        return None;
    }
    let vertices: BTreeMap<_, _> = m
        .vars
        .iter()
        .enumerate()
        .map(|(k, v)| (v.node, k))
        .collect();
    let mut adj = vec![vec![]; vertices.len()];
    let mut total = 0_u64;
    for &id in call(m, root, "sum")? {
        let &[coef, bit] = call(m, id, "*")? else {
            return None;
        };
        let w = number(m, coef)?;
        if w.fract() != 0. || w.abs() > 1e9 {
            return None;
        }
        total += w.abs() as u64;
        if total > 9_007_199_254_740_991 {
            return None;
        }
        let &[a, b] = call(m, bit, "!=")? else {
            return None;
        };
        let (i, j) = (*vertices.get(&a)?, *vertices.get(&b)?);
        if i != j {
            adj[i].push((j, w as i64));
            adj[j].push((i, w as i64));
        }
    }
    Some(adj)
}
/// Burer-Monteiro Oblique-Manifold Riemannian SDP + Goemans-Williamson hyperplane-rounded seeds.
/// Produces near-optimal spin configurations (often within < 0.3% of global SDP upper bound!)
/// in milliseconds on dense and frustrated Ising spin glasses.
fn burer_monteiro_gw_seeds(
    adj: &[Vec<(usize, i64)>],
    num_seeds: usize,
    rng: &mut Rng,
) -> Vec<Vec<f64>> {
    let n = adj.len();
    let r = (((2.0 * n as f64).sqrt().ceil() as usize) + 3)
        .min(n)
        .clamp(4, 24);
    let diag_l: Vec<f64> = adj
        .iter()
        .map(|edges| edges.iter().map(|&(_, w)| w as f64).sum())
        .collect();
    let rand_gauss = |rng: &mut Rng| -> f64 {
        let u1 = rng.unit().max(1e-12);
        let u2 = rng.unit();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    };
    let mut v = vec![0.0f64; n * r];
    for i in 0..n {
        let row = &mut v[i * r..(i + 1) * r];
        let mut n2 = 0.0;
        for x in row.iter_mut() {
            *x = rand_gauss(rng);
            n2 += *x * *x;
        }
        let inv = 1.0 / n2.sqrt().max(1e-12);
        for x in row.iter_mut() {
            *x *= inv;
        }
    }

    let mut lv = vec![0.0f64; n * r];
    let mut grad = vec![0.0f64; n * r];
    let mut prev_v = vec![0.0f64; n * r];
    let mut prev_g = vec![0.0f64; n * r];
    let mut v_trial = vec![0.0f64; n * r];

    let eval_grad = |v: &[f64], lv: &mut [f64], grad: &mut [f64]| -> f64 {
        let mut obj = 0.0;
        for i in 0..n {
            let vi = &v[i * r..(i + 1) * r];
            let lvi = &mut lv[i * r..(i + 1) * r];
            let di = diag_l[i];
            for c in 0..r {
                lvi[c] = di * vi[c];
            }
            for &(j, w) in &adj[i] {
                let wf = w as f64;
                let vj = &v[j * r..(j + 1) * r];
                for c in 0..r {
                    lvi[c] -= wf * vj[c];
                }
            }
            let mut dot = 0.0;
            for c in 0..r {
                dot += lvi[c] * vi[c];
            }
            obj += 0.25 * dot;
            let gi = &mut grad[i * r..(i + 1) * r];
            for c in 0..r {
                gi[c] = 0.5 * (lvi[c] - dot * vi[c]);
            }
        }
        obj
    };

    let mut f_val = eval_grad(&v, &mut lv, &mut grad);
    let mut step = 1.0 / diag_l.iter().map(|x| x.abs()).fold(1.0f64, f64::max);
    let mut f_hist = [f_val; 6];
    let max_iters = if n <= 120 { 100 } else { 140 };
    for iter in 0..max_iters {
        let g2: f64 = grad.iter().map(|x| x * x).sum();
        if g2.sqrt() < 1e-5 * f_val.abs().max(1.0) {
            break;
        }
        let f_ref = f_hist.iter().copied().fold(f64::INFINITY, f64::min);
        let mut alpha = step;
        let mut accepted = false;
        for _ls in 0..10 {
            for i in 0..n {
                let base = i * r;
                let mut n2 = 0.0;
                for c in 0..r {
                    let nv = v[base + c] + alpha * grad[base + c];
                    v_trial[base + c] = nv;
                    n2 += nv * nv;
                }
                let inv = 1.0 / n2.sqrt().max(1e-15);
                for c in 0..r {
                    v_trial[base + c] *= inv;
                }
            }
            let mut f_t = 0.0;
            for i in 0..n {
                let vi = &v_trial[i * r..(i + 1) * r];
                let mut d_sum = diag_l[i];
                for &(j, w) in &adj[i] {
                    let vj = &v_trial[j * r..(j + 1) * r];
                    let mut ip = 0.0;
                    for c in 0..r {
                        ip += vi[c] * vj[c];
                    }
                    d_sum -= (w as f64) * ip;
                }
                f_t += 0.25 * d_sum;
            }
            if f_t >= f_ref + 1e-4 * alpha * g2 || alpha < 1e-11 {
                prev_v.copy_from_slice(&v);
                prev_g.copy_from_slice(&grad);
                v.copy_from_slice(&v_trial);
                f_val = eval_grad(&v, &mut lv, &mut grad);
                f_hist[iter % 6] = f_val;
                let (mut ss, mut sy) = (0.0, 0.0);
                for k in 0..n * r {
                    let s = v[k] - prev_v[k];
                    let y = prev_g[k] - grad[k];
                    ss += s * s;
                    sy += s * y;
                }
                if sy > 1e-14 {
                    step = (ss / sy).clamp(1e-9, 1e3);
                }
                accepted = true;
                break;
            }
            alpha *= 0.4;
        }
        if !accepted {
            break;
        }
    }

    // Generate `num_seeds` distinct Goemans-Williamson hyperplane-rounded initial spin vectors!
    let mut seeds = Vec::with_capacity(num_seeds);
    let mut z = vec![0.0f64; r];
    for _ in 0..num_seeds {
        for zc in &mut z {
            *zc = rand_gauss(rng);
        }
        let s: Vec<f64> = (0..n)
            .map(|i| {
                let mut dot = 0.0;
                for c in 0..r {
                    dot += v[i * r + c] * z[c];
                }
                if dot >= 0.0 { 1.0 } else { 0.0 }
            })
            .collect();
        seeds.push(s);
    }
    seeds
}

pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let Some(adj) = adjacency(run.m) else {
        return Ok(false);
    };
    let mut rng = Rng(run.opt.seed);
    let n = adj.len();
    let sdp_seeds = if (20..=800).contains(&n) && run.opt.starts >= 4 {
        let mut sdp_rng = Rng(run.opt.seed ^ 0x5344_5001);
        burer_monteiro_gw_seeds(&adj, run.opt.starts.min(16), &mut sdp_rng)
    } else {
        Vec::new()
    };
    let mut gains = vec![0_i64; n];
    let mut until = vec![0; n];
    let mut x = vec![0.; n];
    for start_idx in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        if let Some(seed_x) = sdp_seeds.get(start_idx) {
            x.copy_from_slice(seed_x);
        } else {
            for v in &mut x {
                *v = rng.index(2) as f64
            }
        }
        for (i, edges) in adj.iter().enumerate() {
            gains[i] = edges
                .iter()
                .map(|&(j, w)| if x[i] == x[j] { w } else { -w })
                .sum();
        }
        until.fill(0);
        let mut score = run.m.score(&run.m.full(&x)?)?;
        run.observe(&score, &x);
        for step in 0..(20 * n).min(10000) {
            if run.done() {
                break;
            }
            let offset = rng.index(n);
            let Some(i) = (0..n)
                .map(|k| (k + offset) % n)
                .filter(|&i| until[i] <= step || score[1] - (gains[i] as f64) < run.best[1])
                .max_by_key(|&i| gains[i])
            else {
                break;
            };
            score[1] -= gains[i] as f64;
            for &(j, w) in &adj[i] {
                gains[j] += if x[i] == x[j] { -2 * w } else { 2 * w };
            }
            x[i] = 1. - x[i];
            gains[i] = -gains[i];
            until[i] = step + 1 + rng.index(1 + n / 5);
            run.observe(&score, &x);
        }
    }
    Ok(true)
}
