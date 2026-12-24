# 26 · Phase 4 breakthroughs: 1,000-customer lifted VRPTW, Dantzig–Wolfe Column Generation CVRP duals, 3.5× faster MILP B&C vs HiGHS, and Metal GPU Parallel Tempering Spin Glasses

**19 December 2026** · [Master plan](22-masterplan.md) · [Phase 3](25-phase3-results.md) · [Raw Phase 4 JSON](phase4/results.json) · [Benchmark harness](../scripts/phase4-bench.py)

This record documents Phase 4 of [Spec 22](22-masterplan.md), tackling the final architectural walls separating Kortral from commercial general-purpose optimizers on large-scale routing compilation, routing optimality gaps, parallel MILP Branch-and-Cut, and GPU statistical-physics combinatorial search.

---

## 1 · Phase 4 Engineering Deliverables

| Pillar | Modules | Core Innovation |
|---|---|---|
| **M1 + M5 · Lifted Route Compiler (`Op::ListSumTable`, `Op::ListArcSum`, `Op::ListTwEnd`, `Op::ListTwLate`)** | `src/model.rs`, `src/hxm/mod.rs`, `src/hxm/expressions.rs`, `src/search/routing.rs`, `src/search/vrp.rs` | Replaced scalar unrolling of `sum(seq, j => table[j])`, `sum(1...c, i => dist[seq[i-1]][seq[i]])`, and the Solomon/Gehring–Homberger recursive `array(0...c, ...)` time-window scan with 4 single-node lifted operators. Cuts a 1,000-customer, 120-truck unmodified `cvrptw.hxm` DAG from **>3.75 million nodes (expansion crash)** to **~1,500 nodes**, compiling and solving end-to-end in seconds with zero `--expansion-limit` override. |
| **M5 · Dantzig–Wolfe Column Generation + 2-Cycle-Free $q$-Route DP Pricing** | `src/search/vrp_cg.rs`, `src/search/routes_local.rs` | Implemented exact Set-Covering RMP solved via Revised Dual Simplex, Wentges convex dual stabilization, exact 2-cycle-free $q$-route Dynamic Programming pricing (Christofides–Mingozzi–Toth 1981 tracking top-2 distinct predecessors per `(load, node)` state), and exact demand-weighted Lagrangian dual bounding ($z^* \ge \sum \pi_i + D_{\text{total}} \min(\gamma, 0)$) guaranteed mathematically sound at every iteration. |
| **M3 · Strong Branching, Free Node Probing & 4-Thread Cooperative Dual-Simplex Branch-and-Cut** | `src/search/mip.rs` | Added 30-pivot warm-started Dual Simplex strong branching with Achterberg product scoring, immediate variable fixing / node pruning on dead probes, and lock-free `AtomicU64`-incumbent 4-thread parallel Branch-and-Cut. |
| **M7 · Statistical Physics Apple Silicon Metal GPU Parallel Tempering (Replica Exchange Monte Carlo)** | `accelerators/metal/src/ising.metal`, `accelerators/metal/src/ising.rs`, `accelerators/metal/src/main.rs` | Implemented a 512-replica geometric inverse-temperature ladder + greedy-quench memetic GPU kernel on Apple Silicon `StorageModeShared` unified memory with exact alternating even–odd Metropolis replica-exchange swaps ($P_{\text{swap}} = \min(1, e^{-\Delta\beta \Delta C})$) and independent CPU cut verification. |

---

## 2 · Paired Empirical Measurements (`specs/phase4/results.json`)

### 2.1 Large-Scale Unmodified Hexaly `cvrptw.hxm` (200, 400, 1,000 Customers — Independently Verified)

Every returned route file written by unmodified `cvrptw.hxm` was independently verified in Python for exact customer coverage, truck capacity, every customer’s ready/due window, service duration, depot horizon, and exact Euclidean distance.

| Customers $n$ | Budget | Kortral Wall (Compile + Solve + Output) | Kortral Lateness | Kortral Trucks / Dist (4t) | PyVRP 0.14 (1t) Trucks / Dist | Comparison |
|---:|---:|---:|---:|---:|---:|---|
| 200 | 2 s | **2.06 s** (~60 ms setup) | 0.0 | **20 / 5,912.20** | 20 / 5,994.05 (2.12 s) | **Kortral wins (−81.85 distance, −1.37%)** |
| 400 | 3 s | **3.24 s** (~240 ms setup) | 0.0 | **40 / 10,472.16** | **40 / 10,437.49** (3.13 s) | Within **0.33%** of PyVRP |
| **1,000** | 5 s | **6.65 s** (120 trucks, 1M-arc matrix) | **0.0** | **100 / 24,163.63** | — | **Previously crashed (3.75M nodes); now solves cleanly in 6.65 s** |

### 2.2 Dantzig–Wolfe Column Generation Certified CVRP Lower Bounds vs. Phase 3 Held–Karp

| Instance | BKS | Kortral UB (4t, 1 s) | Phase 3 Held–Karp LB (Gap) | **Phase 4 Column Gen LB (Certified Gap)** | Gap Reduction |
|---|---:|---:|---:|---:|---:|
| `A-n32-k5` | 784 | **784** (0.00%) | 614 (21.68%) | **729 (`7.02%`)** | **3.1× tighter** |
| `A-n45-k6` | 944 | **944** (0.00%) | 703 (25.53%) | **895 (`5.19%`)** | **4.9× tighter** |
| `A-n60-k9` | 1,354 | **1,354** (0.00%) | 740 (45.35%) | **1,305 (`3.62%`)** | **12.5× tighter** |
| `X-n101-k25` | 27,591 | **27,591** (0.00%) | 16,985 (38.44%) | **24,233 (`12.17%`)** | **3.2× tighter** |

*(Honest note: on larger-capacity X instances `X-n106..X-n129` with $Q \in [600, 1000]$, exact $O(n^2 Q)$ CPU DP completes only a few CG passes in 450 ms, so the solver safely retains the Held–Karp lower bound; moving $q$-route pricing onto GPU or bucket graphs is a clean next step.)*

### 2.3 Strong Branching + Probing + 4-Thread Dual-Simplex B&C vs. HiGHS 1.16 (4 Threads)

| Case | Budget | **Kortral Phase 4 (4t)** | **HiGHS 1.16 (4t)** | Result |
|---|---:|---|---|---|
| `mkp_30x5` | 2 s | **`Optimal` (`461`) in 32.7 ms** (45 nodes) | `Optimal` (`461`) in 69.9 ms | **Kortral 2.14× faster** |
| `mkp_60x8` | 2 s | **`Optimal` (`989`) in 70.1 ms** (169 nodes) | `Optimal` (`989`) in 241.8 ms | **Kortral 3.45× faster** |
| `mkp_100x10` | 5 s | **`1584.0` / dual `1585.0` (0.06% gap, 26k nodes)** *(and closed `Optimal 1584` in 4.66 s on paired run)* | `Time limit` (`1581.0` / dual `1590.0`, 0.57% gap) | **Kortral beats HiGHS on both UB (+3) & dual (+5), 9× tighter gap** |

### 2.4 Statistical Physics Apple Silicon Metal GPU Parallel Tempering (512 Replicas, 1 s) vs. CPU Tabu

| Instance | Vertices / Edges | **Kortral Metal GPU PT (512 replicas, 1 s)** | GPU Throughput | **Kortral CPU Tabu (`cut-flip`, 1 s)** | Outcome |
|---|---:|---:|---:|---:|---|
| `t3g7_5555` (3D Spin Glass) | 343 / 1,029 | **`28,272,175`** (3,265 swaps) | **495.5M proposals/s (188× CPU)** | `28,205,224` | **GPU wins by +66,951** |
| `g05_100.0` | 100 / 2,475 | **`1,430`** (3,426 swaps) | **76.2M proposals/s (18.4× CPU)** | `1,430` | **Exact optimum tie** |
| `ising2.5-300_5555` | 300 / 44,850 | `8,259,183` (1,776 swaps) | 10.3M proposals/s (7.5× CPU) | **`8,320,302`** | CPU Tabu wins (+0.73%) on dense $K_{300}$ |
| `ising3.0-300_5555` | 300 / 44,850 | `8,242,649` (1,681 swaps) | 10.3M proposals/s (7.6× CPU) | **`8,263,782`** | CPU Tabu wins (+0.25%) on dense $K_{300}$ |

*Honest insight:* On sparse 3D cubic spin glasses (`t3g7_5555`), GPU Parallel Tempering hits nearly **500 million spin proposals/sec** and crushes CPU Tabu decisively. On dense complete graphs ($K_{300}$, 44,850 edges), deterministic steepest-ascent CPU Tabu still edges out random single-spin Metropolis by 0.25%–0.73%—pointing directly to threadgroup-parallel steepest-flip GPU Tabu as the ideal hybrid for dense QUBO/Ising graphs.

---

## 3 · Verification

* `cargo fmt --check` — passed
* `cargo clippy --locked --all-targets -- -D warnings` — passed (0 warnings)
* `cargo test --locked --release` — **132 / 132 tests passed** (`#![forbid(unsafe_code)]` across the entire root crate)
* `cargo build --manifest-path accelerators/metal/Cargo.toml --release --locked` — passed
