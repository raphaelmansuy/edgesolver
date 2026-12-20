use edgesolver::{cluster, median::Graph};
use std::process::Command;

#[test]
fn shortest_paths_duplicate_order_and_one_based_labels() {
    let graph = Graph::parse("3 4 1 1 2 1 2 1 7 2 3 3 1 3 20").unwrap();
    let s = graph.solve(8, 2).unwrap();
    assert_eq!(s.cost, 10);
    assert_eq!(s.sites, [2]);
    assert_eq!(s.assignments, [2, 2, 2]);
    let path = Graph::parse("4 4 1 1 2 1 2 3 1 3 4 1 1 4 20").unwrap();
    assert_eq!(path.solve(0, 1).unwrap().cost, 4);
    let all = Graph::parse("2 1 2 1 2 4").unwrap().solve(1, 1).unwrap();
    assert_eq!(all.cost, 0);
    let line = Graph::parse(include_str!("../data/graph.txt")).unwrap();
    assert_eq!(line.solve(0, 12).unwrap().cost, 5)
}
#[test]
fn invalid_graph() {
    for input in [
        "",
        "0 0 0",
        "3 1 1 1 2 7",
        "2 1 1 1 3 1",
        "1 0 1 junk",
        "2 1 1 1 2 -2",
        "1 0 2",
        "1 0 0",
    ] {
        assert!(Graph::parse(input).is_err())
    }
    assert!(Graph::parse("1 0 1").unwrap().solve(1, 0).is_err());
}
#[test]
fn iris_nonempty_clusters_and_independent_cost() {
    let rows = cluster::parse_csv(include_str!("../data/iris.csv")).unwrap();
    let s = cluster::solve(&rows, 3, 0, 12).unwrap();
    assert_eq!(s.sizes.iter().sum::<usize>(), 150);
    assert_eq!(s.labels.len(), 150);
    let mut cost = 0.;
    for (j, center) in s.centers.iter().enumerate() {
        let members: Vec<_> = rows
            .iter()
            .zip(&s.labels)
            .filter(|&(_, &c)| c == j)
            .map(|(r, _)| r)
            .collect();
        assert!(!members.is_empty());
        assert_eq!(members.len(), s.sizes[j]);
        for (i, &a) in center.iter().enumerate() {
            let mean = members.iter().map(|r| r[i]).sum::<f64>() / members.len() as f64;
            assert!((a - mean).abs() < 1e-10);
            cost += members.iter().map(|r| (r[i] - mean).powi(2)).sum::<f64>()
        }
    }
    assert!((s.sse - cost).abs() < 1e-9);
    assert!((cost - 78.851441426146).abs() < 1e-8);
}
#[test]
fn singleton_duplicate_and_invalid_csv() {
    let x = cluster::parse_csv("1,2\n1,2\n1,2").unwrap();
    for k in 1..=3 {
        assert_eq!(cluster::solve(&x, k, 8, 2).unwrap().sse, 0.)
    }
    for k in [0, 4] {
        assert!(cluster::solve(&x, k, 0, 1).is_err())
    }
    assert!(cluster::solve(&[vec![2.], vec![1., 2.]], 1, 0, 1).is_err());
    for s in ["1,NaN", "inf,0", "1,", "x"] {
        assert!(cluster::parse_csv(s).is_err())
    }
}

#[test]
fn cli_json_and_error_streams() {
    let exe = env!("CARGO_BIN_EXE_edgesolver");
    let run = Command::new(exe)
        .args(["examples/packing.hxm", "inFileName=data/packing.txt"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let json: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(json["status"], "Optimal");
    assert_eq!(json["objectives"][0], 16.);
    for args in [
        vec!["examples/packing.hxm"],
        vec!["pmedian", "data/iris.csv"],
        vec!["kmeans", "data/iris.csv", "0"],
        vec!["examples/tour.hxm", "--bad"],
    ] {
        let bad = Command::new(exe).args(args).output().unwrap();
        assert!(!bad.status.success());
        assert!(bad.stdout.is_empty());
        assert!(!bad.stderr.is_empty());
    }
}
