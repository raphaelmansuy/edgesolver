//! Standalone language and search regressions. Original third-party templates
//! are exercised separately by scripts/vendor.py against SHA-256 pins.
use edgesolver::{
    Solution, Status,
    hxm::{compile, prepare},
    solve,
};
use std::{collections::BTreeMap, fs, process::Command};

fn run(src: &str) -> Solution {
    let (m, o) = compile(src, &Default::default(), None).unwrap();
    solve(&m, &o).unwrap()
}
fn model(body: &str) -> Solution {
    run(&format!("function model(){{{body}}}"))
}

#[test]
fn complete_script_with_token_and_line_streams() {
    let src = r#"use io;
        function bonus(x) { return round(2*x); }
        function input(){
            if (inFileName==nil) throw "filename required";
            local f=io.openRead(inFileName);
            local header=f.readln().trim();
            if(!header.startsWith("items")) throw header;
            n=header.split("=")[1].toInt();
            for [i in 0...n] {
                price[i]=bonus(f.readDouble());
                tag[i]=f.readString();
            }
            if (!f.eof()) throw "trailing data";
            f.close();
        }
        function model(){
            x[i in 0...n] <- bool();
            constraint sum[i in 0...n](x[i]) == 1;
            revenue <- sum[i in 0...n](price[i]*x[i]);
            maximize revenue;
        }
        function param(){if(hxSeed==nil) hxSeed=5;}
        function output(){
            if(solFileName==nil) return;
            local out=io.openWrite(solFileName);
            out.println("total=",revenue.value);
            for[i in 0...n:x[i].value] out.println(tag[i]);
            out.close();
            println("done");
        }"#;
    let names = BTreeMap::from([("solFileName".into(), "capture".into())]);
    let script = prepare(
        src,
        &Default::default(),
        &names,
        Some(" items = 2 \r\n1.25 alpha\n4.5 beta\n"),
    )
    .unwrap();
    let sol = solve(script.model(), &script.options).unwrap();
    assert_eq!(sol.seed, 5);
    let out = script.output(&sol).unwrap();
    assert_eq!(out.console, "done\n");
    assert_eq!(out.file.as_deref(), Some("total=9\nbeta\n"));
    assert!(
        compile(src, &Default::default(), None)
            .unwrap_err()
            .contains("filename required")
    );
}
#[test]
fn local_frames_control_flow_and_recursion() {
    let s = run(r#"
        function plus(x) {return x+offset;}
        function fact(x) {if(x==0)return 1;return x*fact(x-1);}
        function input(){
            offset=5;
            local i;
            if(i==nil)i=0;
            total=0;
            do {i+=1;if(i==2) continue;total+=i;} while(i<4);
            while(i>0){i-=1;if(i==2)break;}
            for[a in 0...4][b in 0...4]{if(b==1)break;total+=1;}
        }
        function model(){
            local offset=100;
            minimize plus(total);maximize fact(5);
            minimize true || unknown==1;
        }"#);
    assert_eq!(s.objectives, [14., 120., 1.]);
}
#[test]
fn range_bound_evaluated_once() {
    let s = run(
        "function next(){n+=1;return n;} function model(){n=2;minimize sum[i in 0...next()](i);maximize n;}",
    );
    assert_eq!(s.objectives, [3., 3.]);
}
#[test]
fn table_snapshots_and_inactive_invalid_branches() {
    let s = model(
        "cost={{4,2},{8,1}}; i<-int(0,2); before<- cost[i][1]; cost[0][1]=9;
        maximize i<2 ? cost[i][1]-before : 0; minimize i==0 ? 1 : 1/i;",
    );
    assert_eq!(s.objectives, [7., 1.]);
}
#[test]
fn mixed_index_declarations_and_interpolation_at_jumps() {
    let sol = model(
        "for [i in 0...2] t[i][j in 0...3]=10*i+j;
        x <- int(-1, 4); constraint x==2;
        minimize piecewise({0,2,2,3},{5,0,7,8},x);
        maximize piecewise({0,3},{1,7},x);
        minimize t[1][x];",
    );
    assert_eq!(sol.objectives, [7., 5., 12.]);
    assert_eq!(
        model("x<-int(3,4); minimize piecewise({0,2},{0,9},x);").status,
        Status::Infeasible
    );
}
#[test]
fn vector_operations_and_variable_indices() {
    let s = model(
        "v=stepArray({2,4},{1,4}); y <- int(0,3);
        maximize scalar(v,array[i in 0...4](i+y));
        minimize at(constArray({3,8,2,1}),y);
        minimize dist(y,7);maximize contains(v,4);",
    );
    assert_eq!(s.objectives, [51., 1., 4., 1.]);
}
#[test]
fn optional_intervals_guard_undefined_endpoints() {
    let s = model(
        "a<-optionalInterval(0,3); constraint !presence(a);
        minimize count(a); maximize presence(a)?end(a):99;",
    );
    assert_eq!(s.objectives, [0., 99.]);
    assert_eq!(
        model("a<-optionalInterval(0,2); constraint !presence(a); minimize length(a);").status,
        Status::Infeasible
    );
}
#[test]
fn intervals_intersection_hull_half_open_and_precedence() {
    let s = model(
        "a<-interval(0,2); b<-interval(1,3);
        constraint length(a)==2;constraint length(b)==2;
        minimize length(hull(a,b));maximize count(intersection(a,b));maximize contains(a,2);",
    );
    assert_eq!(s.objectives, [3., 1., 0.]);
    let s = model(
        "a<-interval(0,3); b<-interval(0,3);
        constraint length(a)==2; constraint length(b)==1;constraint a<b;minimize end(b);",
    );
    assert_eq!(s.objectives, [3.]);
}
#[test]
fn serial_schedule_on_a_chain() {
    let (m, mut o) = compile(
        "function model(){a<-interval(1,30);b<-interval(0,30);
        constraint length(a)==4; constraint length(b)==5;constraint a<b;minimize end(b);}",
        &Default::default(),
        None,
    )
    .unwrap();
    o.iterations = 9;
    let s = solve(&m, &o).unwrap();
    assert_eq!(s.method, "serial-schedule");
    assert_eq!(s.objectives, [10.]);
    assert!(s.probes <= 9);
}
#[test]
fn partition_and_dynamic_set_lookup() {
    let s = model(
        "b[i in 0...2]<-set(3);constraint partition[i in 0...2](b[i]);
        constraint contains(b[0],0);
        owner<-find(b,0); constraint count(intersection(b[owner],array(1)))==0;
        maximize sum(b[0], j=> j+1);minimize count(union(b[0],b[1]));",
    );
    assert_eq!(s.objectives, [4., 3.]);
    assert_eq!(s.decisions["contains(b[1],1)"], 1.);
}
#[test]
fn disjoint_cover_and_membership() {
    let s = model(
        "a<-set(3);b<-set(3);constraint cover(a,b);constraint disjoint(a,b);
        constraint count(a)==1; minimize sum(a,i=>i-1);maximize count(b);",
    );
    assert_eq!(s.objectives, [-1., 2.]);
}
#[test]
fn partial_list_iteration_and_bounds() {
    let s = model(
        "r<-list(4);constraint count(r)==2;maximize sum(r,i=>i);
        minimize sum(0...count(r),i=>r[i]);maximize indexOf(r,0);",
    );
    assert_eq!(s.objectives, [5., 5., -1.]);
    let s = model("r<-list(2);constraint count(r)==0;minimize r[0];");
    assert_eq!(s.status, Status::Unknown);
    assert!(s.objectives.is_empty());
}
#[test]
fn route_partitions_include_every_item_once() {
    let s = run(
        "function model(){r[t in 0...2]<-list(4); constraint partition[t in 0...2](r[t]);
        minimize abs(count(r[0])-count(r[1]));maximize sum(r[0],i=>i)+sum(r[1],i=>i);}
        function param(){hxIterationLimit=64;}",
    );
    assert_eq!(s.method, "route-partition");
    assert_eq!(s.objectives, [0., 6.]);
    let mut items: Vec<_> = (0..2)
        .flat_map(|t| (0..2).map(move |j| (t, j)))
        .map(|(t, j)| s.decisions[&format!("r[{t}][{j}]")] as usize)
        .collect();
    items.sort();
    assert_eq!(items, [0, 1, 2, 3]);
}
#[test]
fn permutation_initialization_and_output_validity() {
    let src="function model(){r<-list(3); constraint partition(r); minimize r[0];}
        function param(){r.value.clear(); r.value.add(2);r.value.add(0);r.value.add(1);hxIterationLimit=1;}
        function output(){println[j in r.value](j);}";
    let script = prepare(src, &Default::default(), &Default::default(), None).unwrap();
    let mut s = solve(script.model(), &script.options).unwrap();
    assert_eq!(s.objectives, [2.]);
    assert_eq!(script.output(&s).unwrap().console, "201\n");
    s.decisions.insert("r[0]".into(), 0.);
    let script = prepare(src, &Default::default(), &Default::default(), None).unwrap();
    assert!(script.output(&s).is_err());
    assert!(compile(&src.replace("add(1)", "add(0)"), &Default::default(), None).is_err());
}
#[test]
fn threshold_early_exit_is_not_a_proof() {
    let s =
        run("function model(){a<-int(0,9);maximize a;}function param(){hxObjectiveThreshold=4;}");
    assert_eq!(
        (s.probes, s.status, s.objectives),
        (5, Status::Feasible, vec![4.])
    );
}
#[test]
fn dp_differential_and_near_miss() {
    let src = include_str!("../examples/capacity.hxm");
    for cap in 0..=18 {
        let data = format!("6 0 2 2 3 6 8 1 7 6 5 9 12 {cap}");
        let (m, mut o) = compile(src, &Default::default(), Some(&data)).unwrap();
        let brute = solve(&m, &o).unwrap();
        o.exact_limit = 0;
        let dp = solve(&m, &o).unwrap();
        assert_eq!(dp.status, Status::Optimal);
        assert_eq!(dp.method, "capacity-dp");
        assert_eq!(brute.objectives, dp.objectives);
        o.generic = true;
        assert_eq!(solve(&m, &o).unwrap().method, "descent");
    }
    let (m, mut o) = compile(
        &src.replace("v[i]*chosen[i]", "v[i]*chosen[0]"),
        &Default::default(),
        Some("2 2 3 5 6 3"),
    )
    .unwrap();
    o.exact_limit = 0;
    assert_eq!(solve(&m, &o).unwrap().method, "descent");
}
#[test]
fn assignment_kernel_requires_correct_indices() {
    let src = "function model(){a={{0,2,3},{4,0,1},{1,5,0}};p<-list(3);constraint count(p)==3;
        minimize sum[i in 0...3][j in 0...3](a[i][j]*a[p[i]][p[j]]);}";
    let s = run(src);
    assert_eq!(s.method, "assignment-tabu");
    assert_eq!(
        s.objectives,
        run(&src.replace("a[p[i]][p[j]]", "a[p[i]][p[j]]+0")).objectives
    );
    assert_eq!(run(&src.replace("p[j]", "p[i]")).method, "descent");
}
#[test]
fn explicit_rejections() {
    for src in [
        "function model(){minimize scalar({1},{1,2});}",
        "function model(){maximize piecewise({2,1},{0,1},1);}",
        "function model(){maximize count(stepArray({2,2},{1,4}));}",
        "function model(){break;}",
        "function model(){x<-int(0,1); if(x) minimize x;}",
        "function model(){x<-list(2);} function param(){x.value.add(1);}",
        "function model(){throw \"stop\";}",
        "function model(){} function main(){}",
        "function model(){} function input(){local f=io.openRead(\"private\");}",
    ] {
        assert!(compile(src, &Default::default(), None).is_err(), "{src}")
    }
}
#[test]
fn cli_only_writes_new_caller_selected_files() {
    let dir = std::env::temp_dir().join(format!("edgesolver-compat-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = dir.join("script.hxm");
    let out = dir.join("result.sol");
    fs::write(
        &script,
        r#"use io; function model(){x<-bool();maximize x;}
        function output(){local f=io.openWrite(solFileName);f.println("x=",x.value);}"#,
    )
    .unwrap();
    let invoke = || {
        Command::new(env!("CARGO_BIN_EXE_edgesolver"))
            .arg(&script)
            .arg(format!("solFileName={}", out.display()))
            .output()
            .unwrap()
    };
    let first = invoke();
    assert!(first.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&first.stdout).unwrap()["objectives"][0],
        1.
    );
    assert_eq!(fs::read_to_string(&out).unwrap(), "x=1\n");
    fs::write(&out, "prior").unwrap();
    assert!(!invoke().status.success());
    assert_eq!(fs::read_to_string(&out).unwrap(), "prior");
    fs::remove_file(script).unwrap();
    fs::remove_file(out).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn reduced_cost_fixing_matches_enumeration_across_ties_and_zero_weights() {
    let mut seed = 137_u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) % 12
    };
    for _ in 0..100 {
        let items: Vec<_> = (0..14).map(|_| next().to_string()).collect();
        let data = format!("7 {} {}", items.join(" "), next() + next());
        let (m, mut opt) = compile(
            include_str!("../examples/capacity.hxm"),
            &Default::default(),
            Some(&data),
        )
        .unwrap();
        let expected = solve(&m, &opt).unwrap();
        opt.exact_limit = 0;
        let sol = solve(&m, &opt).unwrap();
        assert_eq!(sol.status, Status::Optimal);
        assert_eq!(sol.objectives, expected.objectives, "{data}");
    }
}
#[test]
fn recursive_arrays_with_resource_scope() {
    let source = r#"use io;
        function input(){with(f=io.openRead(inFileName)){t[i in 0...2][j in 0...3]=f.readInt();}}
        function model(){
            p<-list(3);constraint count(p)==3;
            a<-array(0...3,(j,prev)=>prev+t[0][p[j]],0);
            b<-array(0...3,(j,prev)=>max(prev,a[j])+t[1][p[j]],0);
            minimize b[2];
        }"#;
    let (m, mut o) = compile(source, &Default::default(), Some("3 1 4 1 2 3")).unwrap();
    o.iterations = 20;
    let sol = solve(&m, &o).unwrap();
    assert_eq!(sol.method, "flow-insertion");
    assert_eq!(sol.objectives, [9.]);
    o.generic = true;
    assert_eq!(sol.objectives, solve(&m, &o).unwrap().objectives);
}

#[test]
fn both_cluster_forms_choose_structure_without_names() {
    let src = "function model(){pts={0,2,10,12};s[c in 0...2]<-set(4);
        constraint partition[c in 0...2](s[c]);
        for[c in 0...2]{
            local size<-count(s[c]);
            mu[c]<- size==0 ? 0 : sum(s[c],i=>pts[i])/size;
            loss[c]<-sum(sum(s[c],i=>pow(pts[i]-mu[c],2)));
        }
        minimize sum[c in 0...2](loss[c]);}";
    let (m, mut o) = compile(src, &Default::default(), None).unwrap();
    let brute = solve(&m, &o).unwrap();
    o.exact_limit = 0;
    let sol = solve(&m, &o).unwrap();
    assert_eq!(sol.method, "partition-relocation");
    assert_eq!(sol.objectives, brute.objectives);
    let continuous = model(
        "d={0,2,10,12};c[i in 0...2]<-float(0,12);
        minimize sum[j in 0...4](min[i in 0...2](sum(pow(c[i]-d[j],2))));",
    );
    assert_eq!(continuous.method, "centroid-relocation");
    assert_eq!(continuous.objectives, brute.objectives);
}

#[test]
fn scalar_and_collection_warm_starts_then_exhaustion() {
    let limited = "function model(){a<-int(-1,2); b[i in 0...2]<-bool(); s<-set(3);
            maximize a+b[1]+sum(s,j=>j);}
        function param(){a.value=1;b[1].value=1;s.value={2};hxIterationLimit=1;}";
    let s = run(limited);
    assert_eq!(s.objectives, [4.]);
    let full = run(&limited.replace("Limit=1", "Limit=1000"));
    assert_eq!(full.status, Status::Optimal);
    assert_eq!(full.probes, 128);
    assert_eq!(full.objectives, [6.]);
    assert!(
        compile(
            &limited.replace("a.value=1", "a.value=3"),
            &Default::default(),
            None
        )
        .is_err()
    );
    let s = run("function model(){p<-list(3);minimize p[0];}
        function param(){p.value={1,2,0};hxIterationLimit=1;}");
    assert_eq!(s.objectives, [1.]);
}

#[test]
fn signed_parallel_cut_edges_and_loops() {
    let (m, mut o) = compile(
        "function model(){u={0,0,0,1,2};v={0,1,1,2,0};w={77,2,3,-2,4};
        x[i in 0...3]<-bool(); maximize sum[e in 0...5](w[e]*(x[u[e]]!=x[v[e]]));}",
        &Default::default(),
        None,
    )
    .unwrap();
    let brute = solve(&m, &o).unwrap();
    o.exact_limit = 0;
    let s = solve(&m, &o).unwrap();
    assert_eq!(s.method, "cut-flip");
    assert_eq!(s.objectives, brute.objectives);
    assert_eq!(s.objectives, [9.]);
}

#[test]
fn shipped_schedule_script_including_output() {
    let script = prepare(
        include_str!("../examples/dispatch.hxm"),
        &Default::default(),
        &BTreeMap::from([("solFileName".into(), "demo".into())]),
        None,
    )
    .unwrap();
    let s = solve(script.model(), &script.options).unwrap();
    let rendered = script.output(&s).unwrap().file.unwrap();
    assert!(rendered.starts_with("Makespan 9\n"));
    let mut order: Vec<_> = rendered
        .lines()
        .nth(1)
        .unwrap()
        .split_whitespace()
        .collect();
    order.sort_unstable();
    assert_eq!(order, ["0", "1", "2"]);
}

#[test]
fn output_evaluates_new_expressions_and_rejects_closed_streams() {
    let source =
        "function model(){x<-int(1,2);minimize x;}function output(){println((x+3).value);}";
    let script = prepare(source, &Default::default(), &Default::default(), None).unwrap();
    let s = solve(script.model(), &script.options).unwrap();
    assert_eq!(script.output(&s).unwrap().console, "4\n");
    let source = "use io;function model(){} function output(){local f=io.openWrite(solFileName);f.close();f.print(1);}";
    let script = prepare(
        source,
        &Default::default(),
        &BTreeMap::from([("solFileName".into(), "new".into())]),
        None,
    )
    .unwrap();
    let s = solve(script.model(), &script.options).unwrap();
    assert!(script.output(&s).is_err());
}
