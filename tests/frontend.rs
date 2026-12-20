//! Exercise both representations through public APIs. The scalar variants
//! deliberately use filtered binders to bypass rectangular specialization.
use edgesolver::{
    Options, Status,
    hxm::{self, Template},
    solve,
};
use std::collections::BTreeMap;

fn prepare<'a>(src: &str, data: Option<&'a str>) -> hxm::Script<'a> {
    hxm::prepare(
        src,
        &BTreeMap::new(),
        &BTreeMap::from([("solFileName".into(), "out".into())]),
        data,
    )
    .unwrap()
}

fn compare(src: &str, data: Option<&str>, options: &Options) -> hxm::Execution {
    let script = prepare(src, data);
    let expected = solve(script.model(), options).unwrap();
    let actual = prepare(src, data).execute(options).unwrap();
    assert_eq!(
        serde_json::to_vec_pretty(&actual.solution).unwrap(),
        serde_json::to_vec_pretty(&expected).unwrap()
    );
    if expected.violation == 0. {
        let output = script.output(&expected).unwrap();
        let got = actual.output.as_ref().unwrap();
        assert_eq!(got.file, output.file);
        assert_eq!(got.console, output.console);
    } else {
        assert!(actual.output.is_none())
    }
    actual
}

#[test]
fn decimal_suffix_order_including_partial_levels() {
    for n in [
        1, 2, 9, 10, 11, 12, 19, 20, 21, 98, 99, 100, 101, 102, 110, 119, 999, 1000, 1001, 12235,
    ] {
        let src = format!("function model(){{ flags[i in 0...{n}]<-bool(); maximize flags[0]; }}");
        let result = compare(
            &src,
            None,
            &Options {
                iterations: 1,
                ..Default::default()
            },
        );
        assert_eq!(result.solution.decisions.iter().len(), n);
    }
}

const WEIGHTED: &str = r#"
use io;
function input(){
 local f=io.openRead(inFileName);
 n=f.readInt();
 cost[i in 0...n]=f.readDouble();
 profit[i in 0...n]=f.readInt();
 limit=f.readInt();
 if (!f.eof()) throw "extra";
}
function model(){
 x[i in 0...n]<-bool();
 used<-sum[i in 0...n](cost[i]*x[i]);
 constraint used<=limit;
 maximize sum[i in 0...n](x[i]*profit[i]);
}
function output(){
 with (o=io.openWrite(solFileName)){
 o.println((used+1).value);
 for[i in 0...n:x[i].value==1]o.print(i+" ");
 }
}"#;

#[test]
fn fused_and_scalar_models_match_with_and_without_search_kernels() {
    let expanded = WEIGHTED.replace("0...n]", "0...n : true]");
    for n in [1, 5, 9, 25, 43] {
        let data = std::iter::once(n)
            .chain((0..2 * n).map(|i| (i * 13 + 5) % 17))
            .chain([4 * n])
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(" \t\r\n");
        let fast = prepare(WEIGHTED, Some(&data));
        let slow = prepare(&expanded, Some(&data));
        assert_eq!(fast.model().node_count(), n + 4);
        assert_eq!(slow.model().node_count(), n * 5 + 4);
        for generic in [false, true] {
            let opt = Options {
                generic,
                iterations: 1000,
                starts: 3,
                ..Default::default()
            };
            let got = compare(WEIGHTED, Some(&data), &opt);
            let original = compare(&expanded, Some(&data), &opt);
            // One fused node replaces n multiply nodes. All other
            // solution fields, including the move count, must agree.
            let mut compact = serde_json::to_value(&got.solution).unwrap();
            let mut scalar = serde_json::to_value(&original.solution).unwrap();
            assert!(got.solution.incremental_nodes <= original.solution.incremental_nodes);
            compact.as_object_mut().unwrap().remove("incremental_nodes");
            scalar.as_object_mut().unwrap().remove("incremental_nodes");
            assert_eq!(compact, scalar);
            assert_eq!(got.output.unwrap().file, original.output.unwrap().file);
        }
    }
}

#[test]
fn rebind_after_failures_keeps_streams_and_graphs_private() {
    let template = Template::parse(WEIGHTED).unwrap();
    let bind = |data| {
        template.bind(
            &Default::default(),
            &BTreeMap::from([("solFileName".into(), "out".into())]),
            Some(data),
        )
    };
    let first = bind("2 2.5 3 1 5 3").unwrap();
    for data in [
        "2 1 NaN 3 4 1",
        "2 1 2 3",
        "1 2 9007199254740992 2",
        "1 3 4 5 extra",
        "3 2 4 5.6 3.2 1 1 9",
    ] {
        assert!(bind(data).is_err(), "{data}");
    }
    let second = bind("1\u{2003}3\n7 4")
        .unwrap()
        .execute(&Options::default())
        .unwrap();
    assert_eq!(second.solution.objectives, [7.]);
    assert_eq!(second.output.unwrap().file.as_deref(), Some("4\n0 "));
    let checked = first.solve(&Options::default()).unwrap();
    assert_eq!(checked.solution().decisions, [0., 1.]);
    assert_eq!(
        checked.finish().unwrap().output.unwrap().file.as_deref(),
        Some("4\n1 ")
    );
}

#[test]
fn indexed_mutations_preserve_old_tables_and_reductions() {
    let src = r#"use io;
    function input(){
        local f=io.openRead(inFileName);
        a[i in 0..1][j in 0...2]=f.readInt();
        v[i in 0..1]=f.readInt();
        if(f.readln()!="tail")throw "stream";
    }
    function model(){
        x[i in 0..1]<-bool();
        old<-a[x[0]][x[1]] + a[1][x[1]];
        dot<-sum[i in 0..1](x[i]*v[i]);
        a[1][1]+=10; v[1]=42;
        constraint x[0]==1; constraint x[1]==1;
        maximize old;
        maximize a[x[0]][x[1]] + a[1][x[1]];
        maximize dot;
        maximize sum[i in 0..1](x[i]*v[i]);
    }
    function output(){println(a[1][1]," ",v[1]);}"#;
    let r = compare(src, Some("1 2 3 4 5 6\ntail\r\n"), &Options::default());
    assert_eq!(r.solution.objectives, [8., 28., 11., 47.]);
    assert_eq!(r.output.unwrap().console, "14 42\n");
}

#[test]
fn compressed_ranges_keep_boundaries_masks_and_iteration() {
    let src = r#"function model(){
        a=stepArray({2,3,7},{9,-1,3});
        x<-int(-1,7);
        minimize (x<0 || x>=7) ? 99 : a[x];
        maximize count(a);
        maximize sum[i in a](i);
    }function output(){println(a," ",a[1]," ",a[2]," ",a[6]);}"#;
    let r = compare(src, None, &Options::default());
    assert_eq!(r.solution.objectives, [-1., 7., 29.]);
    assert_eq!(r.output.unwrap().console, "9 9 -1 3 3 3 3 9 -1 3\n");
    let src = "function model(){ s=stepArray({1,2000000},{3,8}); x<-int(0,4); maximize s[x]; }";
    assert!(prepare(src, None).model().node_count() <= 3);
}

#[test]
fn lists_and_sets_do_not_alias_and_output_can_extend_graph() {
    let src = r#"function model(){
        a<-list(3);constraint count(a)==3;
        b<-set(3);constraint count(b)==3;
        minimize a[0];
    } function output(){
        for [i in 0...3] println(a.value[i]," ",b.value[i]," ",(a[i]+1).value);
        println("items ",a.value.count()," ",b.value.count());
    }"#;
    let result = compare(src, None, &Options::default());
    let values: BTreeMap<_, _> = result.solution.decisions.iter().collect();
    let mut expected = String::new();
    for i in 0..3 {
        let x = values[format!("a[{i}]").as_str()];
        expected += &format!("{x} {i} {}\n", x + 1.);
    }
    expected += "items 3 3\n";
    assert_eq!(result.output.unwrap().console, expected);
}

#[test]
fn skip_output_only_on_infeasibility_and_recheck_external_solutions() {
    let r = compare(
        "function model(){x<-bool();constraint x>2;}function output(){throw 1;}",
        None,
        &Default::default(),
    );
    assert_eq!(r.solution.status, Status::Infeasible);
    let src = "function model(){x[i in 0...3]<-bool();constraint x[0]==1;}function output(){println(x[0].value);}";
    for value in [0., -1., 0.5, f64::NAN] {
        let script = prepare(src, None);
        let mut result = solve(script.model(), &script.options).unwrap();
        result.decisions.insert("x[0]".into(), value);
        assert!(script.output(&result).is_err());
    }
    let fail = "function model(){x<-bool();}function output(){throw 7;}";
    assert!(prepare(fail, None).execute(&Options::default()).is_err());
}

#[test]
fn guards_preserve_irregular_dimensions_duplicates_and_limits() {
    let src = r#"use io;
    function input(){
        local f=io.openRead(inFileName);
        a[i in 0...3][j in 0...i]=f.readInt();
    }
    function model(){ maximize a[1][0]+a[2][0]+a[2][1]; }"#;
    assert_eq!(
        compare(src, Some("1 2 3"), &Default::default())
            .solution
            .objectives,
        [6.]
    );
    for body in [
        "x[i in 0...2000001]<-bool();",
        "x[i in 0..3]<-bool();x[2]<-bool();",
        "x[i in 0..3]<-bool();maximize x[4];",
        "a=stepArray({1,3},{5,6});maximize a[3];",
    ] {
        assert!(
            hxm::compile(
                &format!("function model(){{{body}}}"),
                &Default::default(),
                None
            )
            .is_err()
        );
    }
}

#[test]
fn local_manifest_uses_selected_order_and_cumulative_totals() {
    let r = compare(
        include_str!("../examples/cumulative.hxm"),
        Some(include_str!("../data/packing.txt")),
        &Options::default(),
    );
    assert_eq!(r.solution.objectives, [16.]);
    let text = r.output.unwrap().file.unwrap();
    assert!(text.starts_with("order weight revenue\n"));
    assert!(text.ends_with(" 16\n"));
}

#[test]
fn output_shortcuts_preserve_delimiters_and_fall_back_for_effects() {
    let src = r#"use io;
    function seen(j){ visits+=1; return j; }
    function model(){
        n=13; x[i in 0...n]<-bool();
        for[i in 0...n]constraint x[i]==(i%2);
    }
    function output(){
        visits=0;
        with(f=io.openWrite(solFileName)){
            for[i in 0..12:x[i].value==0] f.print(i,":");
            f.println();
            for[i in 0...n:x[i].value==1] f.println(i+"!");
            for[i in 0...n:x[i].value==1] f.print(seen(i));
            f.println(" ",visits);
        }
    }"#;
    let r = compare(src, None, &Options::default());
    assert_eq!(
        r.output.unwrap().file.as_deref(),
        Some("0:2:4:6:8:10:12:\n1!\n3!\n5!\n7!\n9!\n11!\n1357911 6\n")
    );
}
#[test]
fn tariff_card_crosses_over_at_expected_cost() {
    let src = include_str!("../examples/rate_card.hxm");
    let template = Template::parse(src).unwrap();
    for price in [1000, 50000] {
        let script = template
            .bind(
                &BTreeMap::from([("fixed".into(), price as f64)]),
                &Default::default(),
                None,
            )
            .unwrap();
        let result = script.execute(&Default::default()).unwrap();
        let charges: i64 = (0..12000)
            .map(|i| {
                4000 + match (7919 * i + 137) % 2_000_000 {
                    0..=100_000 => 6000,
                    100_001..=500_000 => 10000,
                    500_001..=1_000_000 => 18000,
                    1_000_001..=1_500_000 => 32000,
                    _ => 48000,
                }
            })
            .sum();
        assert_eq!(
            result.solution.objectives,
            [charges.min(price * 12000) as f64]
        );
        assert_eq!(result.solution.status, Status::Optimal);
    }
}

#[test]
fn expansion_limit_is_local_to_binding_and_includes_output() {
    let template = Template::parse(
        r#"function model(){x[i in 0...8]<-bool();maximize x[0];}
        function output(){for[i in 0...4] println(i);}"#,
    )
    .unwrap();
    let bind = |n| template.bind_with_limit(&BTreeMap::new(), &BTreeMap::new(), None, n);
    assert!(bind(7).is_err());
    assert!(bind(11).unwrap().execute(&Options::default()).is_err());
    assert!(bind(12).unwrap().execute(&Options::default()).is_ok());
    assert!(bind(0).is_err());
    assert_eq!(hxm::DEFAULT_EXPANSION_LIMIT, 2_000_000);
    let machine = Template::parse(
        r#"function model(){
      a[j in 0...5]<-interval(0,10);s<-list(5);constraint count(s)==5;
      constraint and[i in 0...4](a[s[i]]<a[s[i+1]]);
      minimize end(a[0]);}"#,
    )
    .unwrap();
    for n in [8, 9] {
        assert_eq!(
            machine
                .bind_with_limit(&BTreeMap::new(), &BTreeMap::new(), None, n)
                .is_ok(),
            n == 9
        );
    }
}

const MATRIX_SHOP: &str = r#"
use io;
function input(){
 local f=io.openRead(inFileName);
 n=3; w=4;
 raw[i in 0...n][j in 0...w]=f.readInt();
 for[i in 0...n][j in 0...w]{
   local k=f.readInt()-1;
   route[i][j]=k;
   duration[i][k]=raw[i][j];
 }
 horizon=sum[i in 0...n][j in 0...w](duration[i][j]);
 marker=f.readInt();
}
function model(){
 box[i in 0...n][j in 0...w]<-interval(0,horizon);
 for[i in 0...n][j in 0...w] constraint length(box[i][j])==duration[i][j];
 for[i in 0...n][j in 0...w-1] constraint box[i][route[i][j]]<box[i][route[i][j+1]];
 seq[j in 0...w]<-list(n);
 for[j in 0...w] {
   constraint count(seq[j])==n;
   constraint and[i in 0...n-1](box[seq[j][i]][j]<box[seq[j][i+1]][j]);
 }
 minimize max[i in 0...n](end(box[i][route[i][w-1]]));
}
function output(){println(marker," ",horizon," ",route[2][1]," ",duration[2][1]," ",box[0][1].value);}
"#;
const MATRIX_INPUT: &str = "1 2 3 4 5 6 7 8 9 10 11 12\n2 1 3 4 4 3 1 2 3 1 2 4 719";

#[test]
fn matrix_shop_and_filtered_scalar_expansion_agree() {
    let scalar = MATRIX_SHOP.replace("0...n]", "0...n:true]");
    let opt = Options {
        seed: 51,
        iterations: 10000,
        starts: 3,
        ..Options::default()
    };
    let fast = compare(MATRIX_SHOP, Some(MATRIX_INPUT), &opt);
    let slow = compare(&scalar, Some(MATRIX_INPUT), &opt);
    assert_eq!(fast.solution.method, "critical-path");
    assert_eq!(
        serde_json::to_value(&fast.solution).unwrap(),
        serde_json::to_value(&slow.solution).unwrap()
    );
    let out = fast.output.unwrap().console;
    assert_eq!(out, slow.output.unwrap().console);
    assert!(out.starts_with("719 78 0 11 "));
    for text in [MATRIX_SHOP, &scalar] {
        let template = Template::parse(text).unwrap();
        // Five 3 x 4 loops, three precedence rows, four lists, four
        // machine constraints with two arcs each and three objective terms.
        for n in [105, 106] {
            let r = template.bind_with_limit(
                &Default::default(),
                &Default::default(),
                Some(MATRIX_INPUT),
                n,
            );
            assert_eq!(r.is_ok(), n == 106, "{:?}", r.err());
        }
    }
}

#[test]
fn non_permutation_input_replays_scalar_writes_and_cursor() {
    let source = MATRIX_SHOP.split(" horizon=").next().unwrap().to_owned()
        + r#"
 marker=f.readInt();}
 function model(){minimize duration[0][1]+marker;}
 function output(){println(route[0][1]," ",duration[0][1]," ",marker);}"#;
    let input = MATRIX_INPUT.replace("2 1 3 4", "2 2 3 4");
    let r = compare(&source, Some(&input), &Options::default());
    assert_eq!(r.output.unwrap().console, "1 2 719\n");
    assert!(hxm::compile(MATRIX_SHOP, &Default::default(), Some(&input)).is_err());
    assert!(hxm::compile(MATRIX_SHOP, &Default::default(), Some("1 2 3")).is_err());
}

#[test]
fn interval_matrix_mutation_and_variant_bounds_preserve_scalar_behavior() {
    let src = r#"function model(){
        a[i in 0...2][j in 0...3]<-interval(0,10);
        b[i in 0...2][j in 0...3]<-interval(i,j+2);
        a[1][0]<-b[1][1];
        minimize start(a[1][0])+end(b[1][2]);
    }"#;
    let slow = src.replace("0...2]", "0...2:true]");
    let opt = Options {
        iterations: 50,
        ..Options::default()
    };
    let a = compare(src, None, &opt);
    let b = compare(&slow, None, &opt);
    assert_eq!(
        serde_json::to_value(&a.solution).unwrap(),
        serde_json::to_value(&b.solution).unwrap()
    );
    assert_eq!(a.solution.objectives, vec![2.]);
    let duplicate = BTreeMap::from([("a[0][1]".to_string(), 1.)]);
    assert!(hxm::compile(src, &duplicate, None).is_err());
}
