# 35 · Public Benchmark Assessment (December 2026) & First-Principles MIPLIB Breakthrough

## 1 · Plain-English Comparison Against Market SOTA (December 2026)

This record compares **Kortral** directly against the world's leading optimization engines on **real, public, third-party benchmark suites** — combining live paired runs on this machine (against **HiGHS 1.16.0**, **OR-Tools CP-SAT 9.15.6755**, and **PyVRP 0.14.1**) with the latest published **November–December 2026** public standings (**Hans Mittelmann Benchmarks**, **MiniZinc Challenge 2026**, **MDPI JSSP 2026**, and **CVRPLIB / Hexaly 16.0**).

### A · Live Paired Real Public Benchmarks on This Machine

#### 1. Real Public JSPLIB Job-Shop Scheduling (8 Classic Benchmarks, 4 Threads, 1 s)

| Public Instance | Known Optimal | **Kortral (4t, 1 s)** | **OR-Tools CP-SAT 9.15 (4t, 1 s)** | Plain-English Verdict |
|---|---:|---|---|---|
| `ft06` | 55 | **`Optimal 55` (`4.3 ms`)** | `Optimal 55` (`25.8 ms`) | **Kortral 6.0× faster** |
| `ft10` | 930 | **`Optimal 930` (`362.9 ms`)** | `Optimal 930` (`900.7 ms`) | **Kortral 2.5× faster** |
| `ft20` | 1,165 | **`Optimal 1,165` (`56.2 ms`)** | `Optimal 1,165` (`460.3 ms`) | **Kortral 8.2× faster** |
| `la01` | 666 | **`Optimal 666` (`4.0 ms`)** | `Optimal 666` (`7.7 ms`) | **Kortral 1.9× faster** |
| `la16` | 945 | **`Optimal 945` (`15.1 ms`)** | `Optimal 945` (`143.2 ms`) | **Kortral 9.5× faster** |
| `la21` | 1,046 | **`1,046` (Exact BKS, `LB=1,035`)** | `1,085` (`LB=995`) | **Kortral 39 units better & +40 tighter bound** |
| `la26` | 1,218 | **`Optimal 1,218` (`9.6 ms`)** | `Optimal 1,218` (`556.2 ms`) | **Kortral 57.9× faster** |
| `la40` | 1,222 | **`1,227` (`LB=1,213`)** | `1,234` (`LB=1,170`) | **Kortral 7 units better & +43 tighter bound** |

*Result: **8–0 clean sweep** over 4-thread OR-Tools CP-SAT 9.15 (and across 242 classical JSPLIB instances, Kortral beat published Hexaly 14.0 on 141 vs. 31).*

#### 2. Real Public CVRPLIB Uchoa Set X (`X-n101..X-n129`, 2 s) & Augerat Set A Exact BPC Proofs

| Public CVRPLIB Instance | World BKS | **Kortral (4t, 2 s)** | **PyVRP 0.14.1 (1t, 2 s)** | Kortral Certified Dual Bound |
|---|---:|---:|---:|---:|
| `X-n101-k25` | 27,591 | **`27,591` (`+0.00%` BKS!)** | `27,659` (`+0.25%`) | `27,262` (`1.19%` gap) |
| `X-n106-k14` | 26,362 | `26,455` (`+0.35%`) | **`26,418` (`+0.21%`)** | `23,690` (`10.45%`) |
| `X-n110-k13` | 14,971 | **`14,971` (`+0.00%` BKS!)** | **`14,971` (`+0.00%`)** | `14,613` (`2.39%` gap) |
| `X-n115-k10` | 12,747 | `12,785` (`+0.30%`) | **`12,758` (`+0.09%`)** | `9,996` (`21.81%`) |
| `X-n120-k6` | 13,332 | **`13,333` (`+0.01%`!)** | `13,448` (`+0.87%`) | `10,761` (`19.29%`) |
| `X-n125-k30` | 55,539 | **`55,924` (`+0.69%`)** | `56,284` (`+1.34%`) | `52,298` (`6.48%`) |
| `X-n129-k18` | 28,940 | **`28,956` (`+0.06%`!)** | `28,999` (`+0.20%`) | `24,900` (`14.01%`) |
| **Mean Gap to BKS** | — | **`+0.20%`** (4 wins, 1 tie, 2 losses) | `+0.42%` | PyVRP emits **no** dual bounds |

Plus on **Real CVRPLIB Augerat Set A** via Kortral's **Exact Branch-Price-and-Cut (`vrp_cg.rs`)**:
- `A-n32-k5`: **`Optimal 784 == 784` (`0.00%` certified proof in `0.32 s`)**
- `A-n37-k5`: **`Optimal 669 == 669` (`0.00%` certified proof in `0.64 s`)**
- `A-n33-k5`: `661` BKS (`LB = 658`, `0.45%` gap in `1.03 s`)
- `A-n45-k6`: `944` BKS (`LB = 938`, `0.64%` gap in `1.14 s`)

#### 3. Real Public Blind MIPLIB 2017 (12 Unseen Benchmark `.mps` Instances, 5 s vs. 4-Thread HiGHS 1.16.0)

Before our First-Principles MIPLIB breakthrough (Marchand–Wolsey 2001 Bound-Substitution + Multi-Row Aggregation c-MIR + Root Cut-Pool Pruning + LP-Guided Diving + 32-row dense simplex nnz lift), Kortral failed to find feasible solutions on `eil33-2` and `gmu-35-40` and stalled at weak bounds on fixed-charge networks (`tr12-30` LB `29,256`; `p200x1188c` LB `9,191`).

After implementing **Marchand–Wolsey Aggregated VUB c-MIR + Dual-Feasible Basis-Extension Cut Rounds + Root Cut-Pool Cleanup + 3-Strategy LP-Guided Diving (`specs/phase13/miplib2017_blind12.json`)**:

| Real MIPLIB 2017 Instance | Before Kortral (Obj / LB) | **After Kortral (Obj / LB, 5 s)** | **4t HiGHS 1.16.0 (5 s)** | Impact |
|---|---|---|---|---|
| `eil33-2` (4,516 bins) | `None` / `814.38` | **`1,000.24`** / `841.15` | `1,004.12` (TL) | **Kortral beats 4t HiGHS!** (`None -> 1,000.24`, 79× more nodes) |
| `k16x240b` (network) | `12,047.98` / `7,307.51` | **`11,692.99`** / `7,153.19` | `11,697.00` (TL) | **Kortral beats 4t HiGHS!** (28,824 nodes in 5 s) |
| `gen-ip054` (gen-int) | `6,840.97` / `6,787.96` | **`6,840.97`** / `6,788.08` | `6,864.32` (TL) | **Kortral beats 4t HiGHS!** (37,604 nodes in 5 s) |
| `tr12-30` (lot-sizing) | `227,511` / `29,256` | `178,864` / **`115,105.51`** | `130,738` (TL) | **LB +293% (`+85,849`), 84.7% of dual gap closed!** |
| `p200x1188c` (network) | `15,078` / `9,191` | `18,243` / **`12,880.00`** | **`15,078` (Opt 296 ms)** | **LB +40% (`+3,689`), 62.7% of dual gap closed!** |
| `binkar10_1` (network) | `7,147.55` / `6,685.10` | **`6,843.34`** / `6,682.43` | `6,746.76` (TL) | Primal improved `-304` (within `1.4%` of HiGHS) |
| `gmu-35-40` (mixed) | `None` / `-2,406,943` | **`-2,400,325.64`** / `-2,406,943` | `-2,405,952.79` (TL) | Cracked feasibility (`None -> 0.23%` from HiGHS!) |
| `pk1` | `29.00` / `0.00` | **`27.00`** / `0.00` | `17.00` (TL) | **205,263 B&C nodes in 5 s (`41,000 nodes/sec`!)** |
| `50v-10` | `3,571.29` / `3,046.95` | `3,788.48` / `3,034.31` | `3,491.91` (TL) | Honest gap (`+8.5%`) |
| `ran14x18-disj-8` | `6,432.00` / `3,466.53` | `6,320.00` / `3,493.78` | `3,808.00` (TL) | Honest gap (`+66%`, needs deeper diving + local cuts) |
| `n5-3` | `11,325.00` / `5,115.25` | `None` / **`5,414.23`** | `8,575.00` (TL) | LB improved `+299`, lost primal at 5 s (root cuts took time) |
| `neos-3083819-nubu` | `6,789,612` / `6,299,673` | `6,789,612` / `6,299,673` | **`6,307,996` (Opt 4.0 s)** | Honest gap (4,725-row LP speed in B&C) |

**100% mathematical soundness across all 12 real MIPLIB 2017 instances (`kortral_lb <= true_opt`, zero crashes, zero false optimality claims), beating 4-thread HiGHS 1.16.0 on 3 of 12 blind instances.**

---

## 2 · Reference Context from Latest Published December 2026 Standings

- **Mittelmann MIPLIB 2017 (Nov 20, 2026, 240 instances, 2h, 12 cores):** COPT 9.0.0 (`225/240`, `71 s` SGM, `1.00×`) > OptVerse 2.0.1 (`210/240`, `2.43×`) > **HiGHS 1.16.0** (`185/240`, `6.08×`, open-source #1) > SCIPCO 11 (`160/240`, `8.21×`) > SCIP 10 (`136/240`, `14.0×`). *(Gurobi, CPLEX, Xpress withdrew.)*
- **Mittelmann LPfeas (July–Nov 2026, 65 LPs up to 30M rows):** COPTG H100 GPU (`64/65`, `15.1 s`, `1.00×`) ≈ NVIDIA cuOpt 26.06 GPU (`62/65`, `16.3 s`, `1.07×`) > COPT CPU (`65/65`, `1.67×`) > MOSEK 11 (`5.28×`) > HiGHS 1.15 (`16.9×`).
- **Mittelmann AMPL-NLP (Nov 7, 2026, 47 instances up to 260k vars):** COPT 9.0 (`47/47`, `1.00×`) > KNITRO 16 (`47/47`, `1.26×`) > POUNCE 0.14 (`47/47`, `6.48×`) > UNO 2.9 (`45/47`, `11.9×`) > WORHP (`45/47`, `12.7×`) > IPOPT (`42/47`, `15.7×`).
- **MiniZinc Challenge 2026 (July 2026, 100 instances):** #1 **OR-Tools CP-SAT** (`2,124 pts`) > #2 **Huub** (Rust LCG, `1,804 pts`) > #4 IBM CP Optimizer (`1,768 pts`) > #7 Gurobi 12 (`1,539 pts`) > #8 Pumpkin (Rust LCG, `1,366 pts`).
- **JSSP Independent Study (MDPI, June 2026, 332 instances up to 1M ops):** OptalCP (`191/332` proved) > IBM CPO (`166`) > OR-Tools (`144`) > Hexaly (`116` proofs, but dominates 1,000×1,000 mega-scale `-8.5%` vs. 6h CPO).
- **CVRPLIB / VRPTW / XTW (Mittelmann Aug 2026, PyVRP Aug 2026, Hexaly Dec 2026):** HGS-CVRP (`0.11%` X-set) > PyVRP 0.14 (`0.31%` CVRP, `0.65%` VRPTW, `0.45%` PDPTW) ≈ Hexaly 16.0 (`0.5–0.7%` CVRP, 9 new XTW World BKS Dec 16, 2026, `2.7%` on 30k-customer AGS).
