# 17 · How Kortral compares with Hexaly on job shops

19 December 2026 · [Every comparison](hexaly/comparison.csv) · [Local experiment](16-wide.md) · [Published data](https://github.com/fjyuraszeck/CP-Benchmark) · [Study design](https://www.mdpi.com/2227-7390/14/12/2179)

[Spec 18](18-bottleneck.md) follows up on TA73 with a new Rust portfolio, a fresh paired benchmark, ten additional seeds and 50 large shops. The figures below describe the earlier build.

## The size of the advantage

For a factory that already knows which machines each job must visit and how long each step takes, Kortral is competitive. Its short runs beat the published Hexaly 14.0 schedules more often than they lost. The average advantage in actual finishing time was **0.74%**. For 138 of the 242 cases the two schedules finished within 1% of one another. Twenty-six cases had a Kortral proof alone, eight a Hexaly proof alone, and 58 both.

| Cases | Kortral shorter / tie / Hexaly shorter | Mean excess over reference, Kortral / Hexaly | Proofs, Kortral / Hexaly |
|---|---:|---:|---:|
| All 242 | 141 / 70 / 31 | 2.19% / 2.97% | 84 / 66 |
| Original 53 | 15 / 38 / 0 | 0.03% / 0.38% | 45 / 28 |
| Other 189 | 126 / 32 / 31 | 2.80% / 3.70% | 39 / 38 |
| Equal numbers of jobs and machines, 58 | 42 / 15 / 1 | 0.99% / 2.14% | 22 / 5 |
| More than 32 jobs, 80 | 38 / 29 / 13 | 2.60% / 3.32% | 34 / 37 |
| Largest ten, 100 jobs on 20 machines | 0 / 5 / 5 | 0.85% / 0.00% | 5 / 10 |
| Open reference bounds, 60 | 45 / 0 / 15 | 6.24% / 7.34% | 0 / 0 |

The last four groups overlap. Each case has equal weight. For finishing times Z and H, the direct advantage averages 100(H−Z)/H. Excess averages 100(Z−B)/B or 100(H−B)/B, with B the [December best recorded schedule](15-frontier.md) for that case. A 26% reduction in this excess means removing about a quarter of the distance to the reference. It would be wrong to promise a 26% shorter production day. The reference is proven optimal on 182 cases. On those, mean excess was 0.85% versus 1.54%.

The local experiment used the [Hexaly job-shop model](https://www.hexaly.com/templates/job-shop-scheduling-problem-jssp) unchanged, four workers on an M4 Max, seed 1 and a one-second solve limit. The published study used Hexaly 14.0 with its official example formulation, all threads on an Intel i7-10750H and up to 600 seconds. The workbook reports 600 seconds on 176 of these 242 cases. The [joined file](hexaly/comparison.csv) keeps reported times separate. They are neither matched measurements nor times to reach a common target. There was no local licensed run. The suite also informed Kortral development. Neither a 600× speed claim nor a conclusion about [Hexaly 15.0](https://www.hexaly.com/announcements/hexaly-optimizer-15-0) follows.

## Why the proof results differ

A schedule supplies a time the factory can achieve. A lower bound is a time it cannot beat. Matching the two proves optimality. Kortral reported a higher bound on 104 instances, the same on 136 and a lower one on two. Its 18-proof lead depends heavily on the original 53, which account for 17 of those 18. On the other 189 the schedule advantage remained, while the proof counts were nearly tied.

All eight instances proved only by Hexaly were Taillard cases. Kortral's one-second lower bound already equaled the optimum on each one. A stronger bound could save search effort but could never raise that number. The missing piece was a schedule that attained it.

I reran the [largest ten](hexaly/ta.csv) plus the [other three misses](hexaly/ta-extra.csv) with the same release adapter, seed 1, four workers, three lanes and a 60-second ceiling. These were fresh starts. The two batches briefly overlapped. The largest ten went from five to nine proofs, and all three other misses closed. The [ten machine orders](hexaly/ta-orders.json) and [three more](hexaly/ta-extra-orders.json) were checked against start and finish decisions and independently reconstructed. These selected retests do not replace any row in the 242-case comparison.

**TA73 shows the scheduling problem in miniature.** On machine 9, counting from one, 99 operations take 5,500 time units in total. Every one of their jobs still needs at least 68 units after leaving that machine. Whichever of the 99 finishes last cannot finish before 5,500. The whole schedule therefore takes at least 5,568. The remaining operation on that machine is a final 52-unit step with no downstream work.

In the 60-second run the machine never sat idle. The last of those 99 operations finished at 5,500 and left 73 units of work. The schedule ended at 5,573. The [seed 2 order](wide/ablation/2/orders.jsonl) from the one-second experiment kept the same machine continuously busy and left only 68 units, reaching 5,568. In both schedules the last 52-unit step fit before the rest of the factory finished. The difference was the order in which work left the machine. Seeds 2 and 3 closed this case within one second, while seed 1 missed it even with a minute. That makes diverse restarts and testing the last few positions on a bottleneck especially interesting. It does not establish that swapping two operations alone would be feasible.

## Where I would use each solver

Kortral is a credible candidate for fast rescheduling of fixed routes and durations. It can change a machine queue and update the affected times directly. On a regular shop one order per machine suffices to reconstruct the earliest schedule. [Hexaly also uses compact lists and intervals](https://www.hexaly.com/docs/last/tutorials/schedulingtutorial.html). The 45× compiler gain measured in [spec 16](16-wide.md) compares Kortral to its own earlier representation. There are no comparable Hexaly allocation measurements here.

For flexible assignments, a million operations or a mix of production constraints, Hexaly has much stronger evidence. The independent study included 90 further instances up to one million operations. The largest classical cases tested here have 2,000. Kortral also failed the unchanged [flexible job-shop example](15-frontier.md#a-real-failure-at-the-hxm-boundary) before solving. Hexaly 15 introduced scheduling bound improvements. Its reported 2.9% flexible-shop optimality gap measures another task and another quantity.

For a procurement or deployment decision, run both current binaries on the same machine with equal worker limits, multiple seeds and unseen production jobs. Measure time to first usable schedule, quality at 1, 10, 60 and 600 seconds, time to prove optimality, peak memory, and the worst tenth of results. Keep modeling and output time visible. The current evidence supports a specialist use case and leaves the general product comparison open.
