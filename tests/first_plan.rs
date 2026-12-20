use edgesolver::{Status, certify_nlp_global_bound, hxm, minimize_blackbox, mps, solve};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn sparse_nil_and_flexible_job_shop_hxm_solves_and_certifies() {
    let src = r#"
function input() {
    INFINITE = 1000000;
    nbJobs = 2;
    nbMachines = 2;
    nbTasks = 4;
    processingTime = {};
    taskProcessingTime = {};
    jobOperationTask = {};
    nbOperations[0] = 2;
    nbOperations[1] = 2;

    // Job 0: op0 on m0(3) or m1(5); op1 on m1(4) only
    processingTime[0][0][0] = 3; taskProcessingTime[0][0] = 3;
    processingTime[0][0][1] = 5; taskProcessingTime[0][1] = 5;
    jobOperationTask[0][0] = 0;

    processingTime[0][1][1] = 4; taskProcessingTime[1][1] = 4;
    jobOperationTask[0][1] = 1;

    // Job 1: op0 on m0(4) only; op1 on m0(2) or m1(3)
    processingTime[1][0][0] = 4; taskProcessingTime[2][0] = 4;
    jobOperationTask[1][0] = 2;

    processingTime[1][1][0] = 2; taskProcessingTime[3][0] = 2;
    processingTime[1][1][1] = 3; taskProcessingTime[3][1] = 3;
    jobOperationTask[1][1] = 3;

    maxEnd = 0;
    for [j in 0...nbJobs][o in 0...nbOperations[j]] {
        local maxP = 0;
        for [m in 0...nbMachines] {
            if (processingTime[j][o][m] == nil) {
                local task = jobOperationTask[j][o];
                taskProcessingTime[task][m] = INFINITE;
            } else if (processingTime[j][o][m] >= maxP) {
                maxP = processingTime[j][o][m];
            }
        }
        maxEnd += maxP;
    }
}
function model() {
    jobsOrder[m in 0...nbMachines] <- list(nbTasks);
    constraint partition[m in 0...nbMachines](jobsOrder[m]);
    for [i in 0...nbTasks][m in 0...nbMachines : taskProcessingTime[i][m] == INFINITE]
        constraint !contains(jobsOrder[m], i);
    taskMachine[i in 0...nbTasks] <- find(jobsOrder, i);
    tasks[i in 0...nbTasks] <- interval(0, maxEnd);
    duration[i in 0...nbTasks] <- taskProcessingTime[i][taskMachine[i]];
    for [i in 0...nbTasks]
        constraint length(tasks[i]) == duration[i];
    for [j in 0...nbJobs][o in 0...nbOperations[j]-1] {
        local i1 = jobOperationTask[j][o];
        local i2 = jobOperationTask[j][o + 1];
        constraint tasks[i1] < tasks[i2];
    }
    for [m in 0...nbMachines] {
        local sequence <- jobsOrder[m];
        constraint and(0...count(sequence)-1,
            i => tasks[sequence[i]] < tasks[sequence[i + 1]]);
    }
    makespan <- max[i in 0...nbTasks](end(tasks[i]));
    minimize makespan;
}
function output() {
    for [i in 0...nbTasks]
        println(i, ":", taskMachine[i].value, ":", tasks[i].value.start, "-", tasks[i].value.end);
}
"#;
    let script = hxm::prepare(src, &BTreeMap::new(), &BTreeMap::new(), None).unwrap();
    let opt = script.options.clone();
    let res = script.execute(&opt).unwrap();
    assert_eq!(res.solution.method, "flexible-shop");
    assert_eq!(res.solution.status, Status::Optimal);
    assert_eq!(res.solution.violation, 0.0);
    assert_eq!(res.solution.objectives, [9.0]);
    assert_eq!(res.solution.lower_bound, Some(9));
    assert!(res.output.unwrap().console.contains('-'));
}

#[test]
fn dynamic_recursive_array_vrptw_reaches_zero_lateness() {
    let src = r#"
function input() {
    nbCustomers = 4;
    nbTrucks = 4;
    truckCapacity = 10;
    maxHorizon = 100;
    demands = {3, 3, 3, 3};
    earliestStart = {0, 10, 0, 15};
    serviceTime = {5, 5, 5, 5};
    latestEnd = {25, 45, 25, 50};
    distanceDepot = {5, 10, 6, 12};
    distanceMatrix = {
        {0, 6, 15, 18},
        {6, 0, 16, 14},
        {15, 16, 0, 6},
        {18, 14, 6, 0}
    };
}
function model() {
    customersSequences[k in 0...nbTrucks] <- list(nbCustomers);
    constraint partition[k in 0...nbTrucks](customersSequences[k]);
    for [k in 0...nbTrucks] {
        local sequence <- customersSequences[k];
        local c <- count(sequence);
        truckUsed[k] <- c > 0;
        routeQuantity[k] <- sum(sequence, j => demands[j]);
        constraint routeQuantity[k] <= truckCapacity;
        endTime[k] <- array(0...c, (i, prev) => max(earliestStart[sequence[i]],
            i == 0 ?
            distanceDepot[sequence[0]] :
            prev + distanceMatrix[sequence[i - 1]][sequence[i]]) + serviceTime[sequence[i]], 0);
        homeLateness[k] <- truckUsed[k] ?
            max(0, endTime[k][c - 1] + distanceDepot[sequence[c - 1]] - maxHorizon) :
            0;
        routeDistances[k] <- sum(1...c, i => distanceMatrix[sequence[i - 1]][sequence[i]])
            + (truckUsed[k] ? (distanceDepot[sequence[0]] + distanceDepot[sequence[c - 1]]) : 0);
        lateness[k] <- homeLateness[k] + sum(0...c, i => max(0, endTime[k][i] - latestEnd[sequence[i]]));
    }
    totalLateness <- sum[k in 0...nbTrucks](lateness[k]);
    nbTrucksUsed <- sum[k in 0...nbTrucks](truckUsed[k]);
    totalDistance <- round(100 * sum[k in 0...nbTrucks](routeDistances[k])) / 100;
    minimize totalLateness;
    minimize nbTrucksUsed;
    minimize totalDistance;
}
"#;
    let (m, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_millis(200));
    let sol = solve(&m, &opt).unwrap();
    assert_eq!(sol.method, "vrp-hgs");
    assert_eq!(sol.violation, 0.0);
    assert_eq!(sol.objectives[0], 0.0); // zero lateness
    assert_eq!(sol.objectives[1], 2.0); // 2 trucks suffice (pair {0,1} and {2,3})
    assert_eq!(sol.objectives[2], 45.0); // (5+6+10) + (6+6+12) = 21 + 24 = 45
}

#[test]
fn composite_routes_plus_binary_facility_decisions_never_crash() {
    let src = r#"
function input() {
    d = {{0, 4, 8, 6}, {4, 0, 5, 7}, {8, 5, 0, 4}, {6, 7, 4, 0}};
    depot = {3, 5, 7, 4};
    fixed = {10, 12};
}
function model() {
    r[k in 0...2] <- list(4);
    open[k in 0...2] <- bool();
    constraint partition[k in 0...2](r[k]);
    for [k in 0...2] {
        local c <- count(r[k]);
        constraint c <= 3 * open[k];
        dist[k] <- sum(1...c, i => d[r[k][i - 1]][r[k][i]])
            + (c > 0 ? depot[r[k][0]] + depot[r[k][c - 1]] : 0);
    }
    minimize sum[k in 0...2](fixed[k] * open[k] + dist[k]);
}
"#;
    let (m, opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    let sol = solve(&m, &opt).unwrap();
    assert_eq!(sol.status, Status::Feasible);
    assert_eq!(sol.violation, 0.0);
}

#[test]
fn mps_continuous_lp_converges_with_safe_dual() {
    let mps_src = "\
NAME          TINYLP
OBJSENSE
 MIN
ROWS
 N  OBJ
 G  C1
 G  C2
COLUMNS
    X1        OBJ        2.0  C1        1.0
    X1        C2         3.0
    X2        OBJ        3.0  C1        2.0
    X2        C2         1.0
RHS
    RHS1      C1         4.0  C2        3.0
BOUNDS
 UP BND1      X1        10.0
 UP BND1      X2        10.0
ENDATA
";
    let parsed = mps::parse(mps_src).unwrap();
    let sol = mps::solve(&parsed, 0, Some(Duration::from_secs(2)));
    assert_eq!(sol.status, Status::Optimal);
    // Intersection: x1 + 2x2 = 4, 3x1 + x2 = 3 => x1 = 0.4, x2 = 1.8 => 2(0.4)+3(1.8) = 6.2.
    assert!((sol.objective.unwrap() - 6.2).abs() < 1e-3);
    assert!(sol.dual_bound.unwrap() <= 6.2 + 1e-6);
}

#[test]
fn spatial_bb_certifies_global_bound_on_nonconvex_optimal_bucket() {
    let src = r#"
function model() {
    PI = 3.14159265359;
    R <- float(0, 1);
    r <- float(0, 1);
    h <- float(0, 1);
    surface <- PI * pow(r, 2) + PI * (R + r) * sqrt(pow(R - r, 2) + pow(h, 2));
    constraint surface <= PI;
    volume <- PI * h / 3 * (pow(R, 2) + R * r + pow(r, 2));
    maximize volume;
}
"#;
    let (m, opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    let sol = solve(&m, &opt).unwrap();
    let primal = sol.objectives[0];
    assert!(primal > 0.68709, "primal={primal}");
    let (global_ub, boxes) = certify_nlp_global_bound(&m, primal, 1e-3, 12_000).unwrap();
    // Outward-rounded global upper bound on max volume MUST satisfy global_ub >= primal AND be tight!
    assert!(
        global_ub >= primal - 1e-9,
        "UNSAFE global_ub={global_ub} < primal={primal}"
    );
    assert!(
        global_ub <= primal * 1.03,
        "loose global_ub={global_ub} vs primal={primal} ({boxes} boxes)"
    );
}

#[test]
fn cumulative_rcpsp_hxm_proves_optimal() {
    let src = r#"
function input() {
    nbTasks = 5;
    nbResources = 1;
    capacity = {4};
    duration = {3, 4, 2, 3, 2};
    weight = {{2}, {3}, {2}, {2}, {3}};
    nbSuccessors = {2, 1, 1, 1, 0};
    successors[0][0] = 2; successors[0][1] = 3;
    successors[1][0] = 4;
    successors[2][0] = 4;
    successors[3][0] = 4;
    horizon = sum[i in 0...nbTasks](duration[i]);
}
function model() {
    tasks[i in 0...nbTasks] <- interval(0, horizon);
    for [i in 0...nbTasks]
        constraint length(tasks[i]) == duration[i];
    for [i in 0...nbTasks][s in 0...nbSuccessors[i]]
        constraint tasks[i] < tasks[successors[i][s]];
    makespan <- max[i in 0...nbTasks](end(tasks[i]));
    for [r in 0...nbResources]
        constraint and(0...makespan,
            t => sum[i in 0...nbTasks](weight[i][r] * contains(tasks[i], t)) <= capacity[r]);
    minimize makespan;
}
"#;
    let (m, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_millis(500));
    let sol = solve(&m, &opt).unwrap();
    assert_eq!(sol.method, "rcpsp-fbi");
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.violation, 0.0);
    // Task 0 (dur 3, w=2) & Task 1 (dur 4, w=3) cannot overlap (2+3=5 > 4)!
    // Best: t0 [0,3], t2 [3,5] (w=2) & t3 [3,6] (w=2, sum=4<=4), t1 [6,10] (w=3), t4 [10,12] => 12?
    // Wait: t1 [0,4], t0 [4,7], t2 [7,9] + t3 [7,10], t4 [10,12] = 12;
    // Wait: t0 [0,3], t1 [3,7] + t2 [3,5]? No 3+2=5>4! Wait: t0 [0,3], t3 [3,6], t2 [3,5], t1 [6,10], t4 [10,12] = 12!
    assert_eq!(sol.objectives, [12.0]);
    assert_eq!(sol.lower_bound, Some(12));
}

#[test]
fn blackbox_cma_es_and_nonsmooth_hxm_work_cleanly() {
    // Direct Rust closure black-box optimization (shifted sphere + sinusoidal ripples).
    let bbo = minimize_blackbox(
        |x| {
            (x[0] - 1.25).powi(2)
                + (x[1] + 0.75).powi(2)
                + 0.1 * (1.0 - (6.0 * (x[0] - 1.25)).cos())
        },
        &[-5.0, -5.0],
        &[5.0, 5.0],
        7,
        3_000,
    );
    assert!(bbo.objective < 1e-6, "bbo={}", bbo.objective);

    // Non-differentiable stepped HXM model automatically routed to CMA-ES!
    let src = r#"
function model() {
    x <- float(-4.0, 4.0);
    y <- float(-4.0, 4.0);
    minimize pow(round(x) - 2, 2) + pow(x - 2.2, 2) + pow(y + 1.3, 2);
}
"#;
    let (m, opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    let sol = solve(&m, &opt).unwrap();
    assert_eq!(sol.method, "cma-es");
    assert!(sol.objectives[0] < 1e-4, "obj={}", sol.objectives[0]);
}
