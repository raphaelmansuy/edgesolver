//! Additional acceptance tests for cache-aware kernels.
use edgesolver::{Status, hxm, median::Graph, solve};

const SHOP: &str = r#"function model(){
  duration={{3,2},{4,1}};
  a[i in 0...2][j in 0...2]<-interval(0,10);
  for[i in 0...2][j in 0...2] constraint length(a[i][j])==duration[i][j];
  constraint a[0][0]<a[0][1]; constraint a[1][1]<a[1][0];
  seq[j in 0...2]<-list(2);
  for[j in 0...2] {
    constraint count(seq[j])==2;
    constraint a[seq[j][0]][j]<a[seq[j][1]][j];
  }
  minimize max(end(a[0][1]),end(a[1][0]));
}
function param(){hxNbThreads=4; hxIterationLimit=101;}"#;

#[test]
fn workload_certificate_and_shared_budget() {
    let (m, opt) = hxm::compile(SHOP, &Default::default(), None).unwrap();
    assert_eq!(opt.threads, 4);
    let result = solve(&m, &opt).unwrap();
    assert_eq!(result.method, "critical-path");
    assert_eq!(result.status, Status::Optimal);
    assert_eq!(result.objectives, [7.]);
    assert!(result.probes <= 101 && result.starts <= opt.starts);
    assert_eq!(result.decisions, solve(&m, &opt).unwrap().decisions);
}

#[test]
fn job_shop_requires_full_endpoint_coverage() {
    let src = SHOP.replace("end(a[1][0])", "end(a[1][1])");
    let (m, o) = hxm::compile(&src, &Default::default(), None).unwrap();
    let result = solve(&m, &o).unwrap();
    assert_ne!(result.method, "critical-path");
    assert_eq!(result.status, Status::Feasible);
}

#[test]
fn thread_limits_and_seed_replay() {
    let src = "function model(){ r[k in 0...3]<-list(9);constraint partition[k in 0...3](r[k]);minimize sum[k in 0...3](abs(count(r[k])-3));}";
    let (m, mut o) = hxm::compile(src, &Default::default(), None).unwrap();
    o.iterations = 43;
    o.starts = 8;
    for workers in [0, 1, 2, 4, 100] {
        o.threads = workers;
        let s = solve(&m, &o).unwrap();
        assert!(s.probes <= 43 && s.starts <= 8);
        assert_eq!(s.status, Status::Feasible);
        let t = solve(&m, &o).unwrap();
        assert_eq!(s.decisions, t.decisions);
        assert_eq!(s.probes, t.probes);
    }
    for arg in ["-1", "1.5"] {
        assert!(
            hxm::compile(
                &SHOP.replace("Threads=4", &format!("Threads={arg}")),
                &Default::default(),
                None
            )
            .is_err()
        );
    }
}

#[test]
fn compact_closure_handles_saturation_and_wide_edges() {
    for weight in [32767, 32768, 65535, 999999999] {
        let graph = Graph::parse(&format!("3 2 1 1 2 {weight} 2 3 {weight}")).unwrap();
        let s = graph.solve(1, 2).unwrap();
        assert_eq!(s.cost, 2 * weight);
        assert_eq!(s.sites, [2]);
    }
    assert!(Graph::parse_with("2 1 1 1 2 9", |_, _| Err("backend unavailable".into())).is_err());
}

#[test]
fn target_fixing_and_packed_witness_match_dense_dp() {
    let src = include_str!("../examples/capacity.hxm");
    let mut state = 27_u64;
    for trial in 0..60 {
        let mut pick = |n| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 32) as usize % n
        };
        let n = 20 + pick(110);
        let cap = 60 + pick(400);
        let w: Vec<_> = (0..n).map(|_| pick(60)).collect();
        let v: Vec<_> = w
            .iter()
            .map(|&mass| if trial % 2 == 0 { mass } else { pick(100) })
            .collect();
        let mut dp = vec![0; cap + 1];
        for (&weight, &price) in w.iter().zip(&v) {
            for j in (weight..=cap).rev() {
                dp[j] = dp[j].max(dp[j - weight] + price)
            }
        }
        let nums = w
            .iter()
            .chain(&v)
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        let input = format!("{n} {nums} {cap}");
        let (m, opts) = hxm::compile(src, &Default::default(), Some(&input)).unwrap();
        let s = solve(&m, &opts).unwrap();
        assert_eq!(s.status, Status::Optimal);
        assert_eq!(s.objectives, [dp[cap] as f64]);
    }
}

#[test]
fn shop_handles_zero_terminal_and_rejects_zero_interior() {
    for (duration, accepted) in [("3,0", true), ("0,2", false)] {
        let src = SHOP.replace("3,2", duration);
        let (m, o) = hxm::compile(&src, &Default::default(), None).unwrap();
        let s = solve(&m, &o).unwrap();
        assert_eq!(s.method == "critical-path", accepted);
        assert_eq!(s.lower_bound.is_some(), accepted);
        if accepted {
            assert_eq!(s.lower_bound, Some(7));
            assert_eq!(s.status, Status::Optimal);
        }
    }
}

// A 3x2 flow shop. Machine loads give 4, releases give 5 and no
// permutation fits 5. An early stop at the known optimum cannot prove it.
#[test]
fn certificate_requires_completed_search_and_survives_reduction() {
    let src = r#"function model(){
        p={1,1,2};
        a[i in 0...3][j in 0...2]<-interval(0,8);
        for[i in 0...3][j in 0...2] constraint length(a[i][j])==p[i];
        for[i in 0...3] constraint a[i][0]<a[i][1];
        seq[j in 0...2]<-list(3);
        for[j in 0...2] {
            constraint count(seq[j])==3;
            for[k in 0...2] constraint a[seq[j][k]][j]<a[seq[j][k+1]][j];
        }
        minimize max[i in 0...3](end(a[i][1]));
    }"#;
    let (m, mut opt) = hxm::compile(src, &Default::default(), None).unwrap();
    opt.iterations = 1;
    let s = solve(&m, &opt).unwrap();
    assert_eq!(s.lower_bound, Some(5));
    assert_eq!(s.proof_nodes, Some(0));
    assert_eq!(s.probes, 1);
    assert_eq!(s.status, Status::Feasible);
    opt.iterations = 2000;
    for threads in [1, 2, 4, 5] {
        opt.threads = threads;
        opt.time_limit = None;
        let s = solve(&m, &opt).unwrap();
        assert_eq!(s, solve(&m, &opt).unwrap());
        opt.time_limit = Some(std::time::Duration::from_secs(1));
        for r in [s, solve(&m, &opt).unwrap()] {
            assert_eq!(r.status, Status::Optimal);
            assert_eq!(r.lower_bound, Some(6));
            assert_eq!(r.objectives, [6.]);
            assert!(r.proof_nodes.unwrap() > 0 && r.probes <= opt.iterations);
        }
    }
    let (m, opt) = hxm::compile(
        &format!("{src} function param(){{hxObjectiveThreshold=6;}}"),
        &Default::default(),
        None,
    )
    .unwrap();
    let s = solve(&m, &opt).unwrap();
    assert_eq!(s.objectives, [6.]);
    assert_eq!(s.status, Status::Feasible);
    assert_eq!(s.lower_bound, Some(5));
}

#[test]
fn verify_order_before_trying_to_certify() {
    use edgesolver::certify_job_shop;
    let (m, mut opt) = hxm::compile(SHOP, &Default::default(), None).unwrap();
    let good = [vec![0, 1], vec![1, 0]];
    let cert = certify_job_shop(&m, &good, &opt, 1).unwrap();
    assert_eq!(
        (cert.status, cert.lower_bound, cert.makespan),
        (Status::Optimal, 7, 7)
    );
    for bad in [
        vec![],
        vec![vec![0, 0], vec![1, 0]],
        vec![vec![0, 1], vec![2, 0]],
        vec![vec![1, 0], vec![0, 1]],
    ] {
        assert!(certify_job_shop(&m, &bad, &opt, 1).is_err());
    }
    let worse = [vec![0, 1], vec![0, 1]];
    let cert = certify_job_shop(&m, &worse, &opt, 1).unwrap();
    assert_eq!(cert.status, Status::Feasible);
    assert!(cert.lower_bound < cert.makespan);
    opt.time_limit = Some(std::time::Duration::ZERO);
    let cert = certify_job_shop(&m, &worse, &opt, 1).unwrap();
    assert_eq!(
        (cert.status, cert.excluded, cert.nodes),
        (Status::Feasible, 0, 0)
    );
}

#[test]
fn native_wide_shop_solve_and_certify() {
    use edgesolver::certify_job_shop;
    for n in [33, 65, 100, 129, 1025] {
        let src = format!(
            r#"function model(){{
            n={n};
            a[j in 0...n][m in 0...2]<-interval(0,10000);
            for[j in 0...n][m in 0...2] constraint length(a[j][m])==1;
            for[j in 0...n] constraint a[j][0]<a[j][1];
            seq[m in 0...2]<-list(n);
            for[m in 0...2] constraint count(seq[m])==n;
            for[m in 0...2][k in 0...n-1] constraint a[seq[m][k]][m]<a[seq[m][k+1]][m];
            minimize max[j in 0...n](end(a[j][1]));
        }}"#
        );
        let (m, mut opt) = hxm::compile(&src, &Default::default(), None).unwrap();
        opt.iterations = 1;
        let s = solve(&m, &opt).unwrap();
        assert_eq!(s.method, "critical-path");
        assert_eq!(s.status, Status::Optimal);
        assert_eq!(s.lower_bound, Some(n as u32 + 1));
        let mut order = vec![(0..n).collect::<Vec<_>>(); 2];
        let cert = certify_job_shop(&m, &order, &opt, 0).unwrap();
        assert_eq!(cert.status, Status::Optimal);
        assert_eq!(cert.makespan, n as u32 + 1);
        order[1].reverse();
        let cert = certify_job_shop(&m, &order, &opt, 0).unwrap();
        assert_eq!(cert.status, Status::Feasible);
        assert_eq!(cert.makespan, 2 * n as u32);
        order[0][n - 1] = 0;
        assert!(certify_job_shop(&m, &order, &opt, 0).is_err());
    }
}

#[test]
fn native_sequences_support_dispatch_without_a_makespan_proof() {
    let src = r#"function model(){
        a[j in 0...40]<-interval(0,80);
        s<-list(40);
        for[j in 0...40] constraint length(a[j])==2;
        constraint count(s)==40;
        constraint and[i in 0...39](a[s[i]]<a[s[i+1]]);
        minimize sum[j in 0...40](end(a[j]));
    }"#;
    let (m, mut opt) = hxm::compile(src, &Default::default(), None).unwrap();
    opt.iterations = 1;
    let sol = solve(&m, &opt).unwrap();
    assert_eq!(sol.method, "serial-schedule");
    assert_eq!(sol.status, Status::Feasible);
    assert_eq!(sol.objectives, [1640.]);
    assert_eq!(sol.lower_bound, None);
}

#[test]
fn wide_portfolio_replays_with_a_shared_work_budget() {
    use std::fmt::Write;
    let mut src = String::from("function model(){a[j in 0...40][m in 0...7]<-interval(0,10000);");
    let mut ends = vec![];
    for j in 0..40 {
        let mut last = None;
        for k in 0..7 {
            let m = (j + (j % 6 + 1) * k) % 7;
            let p = 1 + (j * 17 + m * 11 + j * m) % 29;
            write!(src, "constraint length(a[{j}][{m}])=={p};").unwrap();
            if let Some(i) = last {
                write!(src, "constraint a[{j}][{i}]<a[{j}][{m}];").unwrap();
            }
            last = Some(m);
        }
        ends.push(format!("end(a[{j}][{}])", last.unwrap()));
    }
    src.push_str(
        "seq[m in 0...7]<-list(40);
        for[m in 0...7] constraint count(seq[m])==40;
        for[m in 0...7][k in 0...39] constraint a[seq[m][k]][m]<a[seq[m][k+1]][m];
        minimize max(",
    );
    src.push_str(&ends.join(","));
    src.push_str(");}");
    let (model, mut opt) = hxm::compile(&src, &Default::default(), None).unwrap();
    opt.threads = 4;
    opt.time_limit = None;
    opt.starts = 32;
    for budget in [4, 203, 100_003] {
        opt.iterations = budget;
        let a = solve(&model, &opt).unwrap();
        let b = solve(&model, &opt).unwrap();
        assert_eq!(a.method, "critical-path");
        assert_eq!(a.violation, 0.);
        assert!(a.lower_bound.unwrap() as f64 <= a.objectives[0]);
        assert!(a.starts <= opt.starts && a.probes <= budget);
        assert_eq!(
            (a.starts, a.probes, a.status, a.objectives, a.decisions),
            (b.starts, b.probes, b.status, b.objectives, b.decisions)
        );
    }
}

#[test]
fn dense_schedule_budget_and_threshold_are_checked_end_to_end() {
    for (jobs, machines) in [(32, 257), (100, 83)] {
        let src = format!(
            r#"function model(){{
            n={jobs}; m={machines};
            a[j in 0...n][k in 0...m]<-interval(0,200000);
            for[j in 0...n][k in 0...m] constraint length(a[j][k])==1+(j*7+k*13)%17;
            for[j in 0...n][k in 0...m-1] constraint a[j][k]<a[j][k+1];
            q[k in 0...m]<-list(n);
            for[k in 0...m] constraint count(q[k])==n;
            for[k in 0...m][i in 0...n-1] constraint a[q[k][i]][k]<a[q[k][i+1]][k];
            minimize max[j in 0...n](end(a[j][m-1]));
        }}"#
        );
        let (m, mut opt) = hxm::compile(&src, &Default::default(), None).unwrap();
        opt.threads = 4;
        opt.starts = 8;
        for budget in [1, 17, 30007] {
            opt.iterations = budget;
            let a = solve(&m, &opt).unwrap();
            assert_eq!(a.method, "critical-path");
            assert_eq!(a.violation, 0.);
            assert!(a.starts <= 8 && a.probes <= budget);
            assert_eq!(
                a.status == Status::Optimal,
                a.lower_bound.unwrap() as f64 == a.objectives[0]
            );
            if budget > 1000 {
                assert!(a.repairs.unwrap() > 0);
                assert_eq!(a, solve(&m, &opt).unwrap());
            }
        }
        let (threshold, _) = hxm::compile(
            &src,
            &std::collections::BTreeMap::from([("hxObjectiveThreshold".into(), 200000.)]),
            None,
        )
        .unwrap();
        opt.threads = 1;
        assert_eq!(solve(&threshold, &opt).unwrap().probes, 1);
        opt.time_limit = Some(std::time::Duration::ZERO);
        assert_eq!(solve(&m, &opt).unwrap().probes, 1);
    }
}
