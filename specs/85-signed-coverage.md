# Experiment 85 · What generalizes when a MILP is much smaller than it looks?

**Kortral proved three additional optima. They account for the entire increase in solved count.** All three encode a binary coverage problem. The mechanism transfers across sizes, coefficient multiplicities, aliases and permutations in that class. The evidence for broader progress is in input processing. Across 87 MILPs the median parser speedup was 1.67×. On the other 84 models the number solved was unchanged and incumbent coverage fell by one in the primary comparison.

[Starting report](84-priced-columns.md) · [Reproduction and artifacts](transfer85/README.md) · [Final scores](transfer85/proved.txt) · [Exclude the three gains](transfer85/effects.txt) · [Independent proof](transfer85/proof.txt)

## What was measured

The test order matters. First freeze five previously unused MIPLIB prefix names in the next size band, 1.56–2.00 million nonzeros. Measure the parent, HiGHS and SCIP. Test general changes to loading, LP setup and cancellation. Then inspect the failures and develop a binary projection. Repeat the comparison with the heuristic alone and with proof enabled. Finally check the original matrices, equivalent formulations, generated models and the losses.

The initial five were fresh for the first stage. They became development cases when inspected. In particular, two names in the five and one earlier name share structure. Counting them as three independent demonstrations of cross-family transfer would be misleading.

| Nominal two-second comparison | Feasible assignments | Reported optimal | Finite bounds | Calls above 2.2 s |
|---|---:|---:|---:|---:|
| Parent f013cf9 on 87 | 61 | 16 | 86 | 33 |
| Final Kortral on 87 | 63 | 19 | 86 | 28 |
| Parent on the other 84 | 61 | 16 | 83 | 31 |
| Final Kortral on the other 84 | 60 | 16 | 83 | 28 |

For each side of the gap separately, score the absolute distance from the catalog objective divided by max(1, absolute reference), capped at one, with missing results scored one. Mean primal and dual errors improved from 0.5271 and 0.3874 to 0.4930 and 0.3736. Excluding the three gains, they moved from 0.5102 and 0.3856 to 0.5106 and 0.3869. An average alone hides the concentration of the gains. The [serial AB/BA reruns](transfer85/losses.txt) did not reproduce the losses on nursesched-sprint02, graphdraw-domain or toll-like. Keep the original losses in the accounting. Two retests cannot establish absence of regressions.

| Common cohort | Build | Feasible | Reported optimal | Finite bounds |
|---|---|---:|---:|---:|
| 23 large models, 2 s | Kortral | 11 | 4 | 22 |
| | HiGHS 1.16.1 | 3 | 0 | 3 |
| | SCIP 10.0.2 | 4 | 0 | 4 |
| 11 selected models, 10 s | Kortral | 6 | 4 | 11 |
| | HiGHS | 5 | 1 | 6 |
| | SCIP | 4 | 1 | 7 |

[Long results](transfer85/long.txt) · [Raw peer calls](transfer85/peers.csv) · [Final short calls](transfer85/proved.csv) · [Final long calls](transfer85/long.csv)

The comparison describes these runs. Kortral CLI time includes input and output. Peer native times start after input loading. Peers had four threads, while Kortral can use eight for sparse products. Paired Kortral builds shared the host and some calls overlapped compilation, checks or other runs. Peer results were reused across ablations. The two-second setting was soft and 19 of the 23 large Kortral calls exceeded 2.2 seconds. Finite bounds include weak box bounds. These data support neither an equal-resource speed ranking nor a general SOTA claim.

## Derivation from first principles

The question behind experiment 84 was how to avoid optimizing every column while still paying for all of them in the proof. Here the analogous question is which binary variables actually carry independent information.

Consider minimizing a sum of signed costs times binary outputs. An optional equality first exposes the costs hidden behind a single objective variable. An output can often be read as the complement of an OR over a set of binary choices. A covering row alone establishes only one direction. When all its alternatives are off, the output must be on. A packing row with the output coefficient equal to its positive upper bound establishes the opposite direction. Any active positive alternative then forces the output off. **One direction per priced output suffices for a lower bound.** A negative-cost output needs an exclusion implication. A positive-cost output needs a covering implication. The two supports can differ.

This separates three operations that otherwise get conflated.

1. **Construct.** Transpose the candidate incidence into bit masks. Start with all outputs active. A choice removes the outputs in its mask. The marginal saving is the signed cost of the live bits it removes. Try a greedy pass and multiple initial choices. Add every choice that preserves all retained beneficial outputs. Under the hypothesized OR relation this can only remove penalties. Restore zero-price outputs, equality aliases and the objective variable. Validate every original bound, integer and row before accepting the point. The first prototype reached −394 while violating two rows on splice1k1. Reconstruction of zero-net-cost outputs fixed that failure.
2. **Prove.** Independently read the necessary implications. At a search node, let L be outputs whose masks have not been hit by a selected choice and R the union of all still available masks. A lower bound is the sum of negative costs in L plus positive costs in L outside R. The first sum grants every possible reward. The second charges only penalties that no remaining move can remove. Discarding other constraints enlarges the attainable set, which preserves the direction of this bound. A move unable to remove any remaining penalty can only lose rewards, so its inclusion branch is dominated in this relaxation. Prune when the bound reaches the checked incumbent. Only a complete exclusion of all cheaper patterns exports a finite proof bound.
3. **Verify by another route.** The [Python verifier](transfer85/proof.py) loads the original MPS with HiGHS and makes no optimization calls. It checks integer activities and objectives on the six layout witnesses and three additional witnesses per model. It enumerates **sets of retained rewards**, merging all paths to the same set. For each set it gives away every penalty removable without losing a retained reward. This upper-bounds achievable net benefit for exactly that set. Exhaustion proves the claimed minimum. This differs from the Rust include/exclude tree and its suffix bound.

| Model | Priced outputs | Choices in independent proof | Objective | Kortral nodes | Independent reward sets | CLI seconds |
|---|---:|---:|---:|---:|---:|---:|
| k1mushroom | 8,123 | 86 | −3,288 | 347 | 404 | 0.284 |
| splice1k1 | 3,003 | 248 | −394 | 44,357 | 27,629 | 0.381 |
| hypothyroid-k1 | 2,503 | 84 | −2,851 | 217 | 3,823 | 0.104 |

The node counts and seconds are from the final paired CLI run. The independent counts are distinct reward sets. The earlier development checker also traversed choice subsets, with 347, 44,355 and 226 states. The published verifier deliberately uses a different enumeration. The [primal-only stage](transfer85/release.txt) found all three points. The proof stage closed all three gaps. Under a strict two-second external cutoff and one internal second, [all 18 runs](transfer85/final-layout.csv) returned the same certified optima in 0.074–0.334 seconds. On the other layout controls, nw04 returned 16,862 on every layout but only the original proved optimal within that setting. eilA101-2 returned six feasible assignments with costs from 2,974.27 to 3,327.17 and no proof.

[Construction](../src/search/mip/construction/closure.rs) · [Integer proof](../src/search/mip/construction/closure/bound.rs) · [Integration](../src/search/mip.rs)

The search uses no model name, reference value or expected dimensions. It conservatively restricts proof to exact integer prices with bounded total absolute value, up to 16 distinct nonzero prices, 512 choices and 250,000 proof nodes, subject to caller limits. It charges visited nodes and leaves a node for fallback. Unsupported data, a promising cheaper relaxed assignment or interruption yield no new proof. Complexity can still be exponential. Exhaustive small tests covered 128 generated systems, two scalings and orderings each, with 64 possible input assignments per system. All 256 constructions matched the oracle and proved optimal. Tests also reject an incorrect target, missing exclusion, nonintegral price and expired budget. These are within-class tests. They do not establish that this structure is common elsewhere.

## TRIZ and the physical cost of solving

| Contradiction | Principle used | Experiment and result |
|---|---|---|
| Sparse matrices need sorted rows and columns, yet sorting every MPS triple wastes work | Prior action and inversion | Exploit existing column order. Counting and scattering by row preserves column order within buckets. Repeated coordinates fall back to the old floating-point reduction order. Median 1.12× at the assembly stage measured through parsing. |
| Parsing must retain full semantics while moving fewer bytes | Eliminate repeated work | Borrow symbol keys, cache the current column and reuse token storage. Preserve Unicode and vertical-tab handling. A further median 1.50×. All 87 fingerprints matched across builds, including both sparse layouts and floating-point bits. |
| Stable first-order steps need scale information but estimating it consumes the short budget | Use an existing resource | Diagonal scaling already provides a norm bound. Skip 40 sparse products when sign structure makes it tight. Four of 23 original LPs qualified, with a median 1.36× speedup through 40 iterations. |
| The user needs an answer early but a useful dual iterate takes time | Feedback and separation in time | Reject the experimental interruption policy. Faster polling improved delivery but lost too much bound quality. |
| Search fewer decisions while proving a statement over the full model | Segmentation and separation of functions | Search masks for points and validate the lift. For proofs use only logically necessary implications with the correct sign. |

[Kernel and timing measurements](transfer85/effects.txt) · [MPS code](../src/mps.rs) · [LP code](../src/search/lp.rs)

For the last diagonal scaling let A be the already equilibrated matrix, r and c its absolute row and column sums. Weighted Cauchy–Schwarz gives

    (sum_j A_ij x_j / sqrt(c_j))² <= r_i sum_j |A_ij| x_j² / c_j.

Divide by r_i, sum over rows and omit empty rows and columns. The operator norm is at most one. Equality holds under full scaling when a row or column sign flip makes the matrix nonnegative, using a suitably signed vector sqrt(c). Leaving tiny sums unscaled only reduces the upper bound. On matched work, the largest absolute change in reported lower bound was below 7×10⁻⁸. The other 19 LPs had identical recorded residuals and bounds. The shortcut is limited to large sign-consistent matrices. The mixed-sign path still uses a power estimate.

The physical advantage is less traffic through the memory hierarchy. CSR and CSC sparse products repeatedly read coefficients and indices with indirect vector accesses. A bit mask packs 64 binary states per word. The important savings are eliminated passes and compressed state. No hardware counter, energy or GPU speedup was measured. Recent [GPU LP preprocessing research](https://arxiv.org/abs/2610.19840) addresses sparse mutation dependencies. [Algorithm hedging](https://arxiv.org/abs/2611.41845) batches LP and QP variants to reduce sensitivity to the choice of method. These are reasons to test resident batches with transfer costs included. The tiny proof trees here give little reason to offload them.

The rejected [clock experiment](transfer85/paired.txt) improved median time on a 100 ms LP request from 543 to 119 ms but returned zero iterations on eight models. In the [external deadline test](transfer85/strict.txt), 37 of 46 processes returned versus 25 for the parent, with 15 versus 14 witnesses. Paired dual error rose from 0.3667 to 0.3896 and ten dual losses repeated. The clock was rolled back. It ran alongside the parser and norm changes, so the precise causal contribution of cancellation remains uncertain. The current search limit remains cooperative.

## Why established solvers still win

**An incumbent, a useful bound and a proof are three different products.** On highschool1-aigio, Kortral already had a lower bound of zero and no assignment. HiGHS found 14,928. On savsched1 it found 44,016.1 while Kortral had a stronger bound of 219.40 versus 58.80. Improving an LP tolerance cannot by itself make a fractional schedule integral. A solver needs a mechanism to make coordinated commitments, infer their consequences, recover from contradictions and retain feasible assignments. [Kempke and Koch, 2026](https://link.springer.com/article/10.1007/s12532-026-00312-7) show how low-accuracy first-order solutions can guide fix-and-propagate. Their evidence concerns primal guidance. It gives no permission to prune using unverified LP objectives.

**The ability to reuse a relaxation compounds.** On physiciansched6-2, HiGHS proved 49,324 in its reported 6.98 seconds. SCIP reached 46,624 as a bound. Kortral had 13,070.5 and no point. The [HiGHS separation loop](https://github.com/ERGO-Code/HiGHS/blob/v1.16.1/highs/mip/HighsSeparation.cpp) interleaves changes to domains, separation and reoptimization. [SCIP 10](https://scipopt.org/doc/html/RN10.php) can learn linear constraints by generalized resolution. The [earlier controlled experiment](transfer83/controls.csv) on lotsize moved SCIP’s root bound from 352,485 with separation disabled to 1,139,455 under defaults. That establishes leverage on lotsize. Attributing the physiciansched difference to a particular cut would require another control. Kortral already has warm starts, branching, propagation and cuts. Its sequential dispatch can still spend the available time before these components exchange useful information.

**A matching structure changes the economics.** Closure in [constraint-based pattern mining](https://ojs.aaai.org/index.php/AAAI/article/download/7707/7568) has a long history. The useful contribution here is recognizing and checking signed implications in an ordinary MPS, including mixed multiplicities and reformulations. On these three models the projected search replaces thousands of dependent decisions. On co-100 Kortral still had no point and a bound of 913,577 against a reference near 2.64 million at ten seconds. Another recognizer would risk repeating the concentration seen here.

**Budget allocation needs its own experiment.** A [2026 HiGHS research implementation](https://arxiv.org/abs/2609.22938) compares several primal heuristics under explicit budgets and patience limits. It is a separate research build. Its reported gain on untuned instances is smaller than the overall gain. The [MIPfeas benchmark](https://gams.com/blog/2026/03/expanding-the-focus-introducing-the-mipfeas-benchmark/) also motivates measuring incumbent quality throughout a run. A final score omits how long users waited for their first useful point.

## Decision and next experiments

1. Retain the parser, guarded norm shortcut and independently checked coverage method. The [audit](transfer85/audit.txt) spans 973 recorded calls and 629 saved assignments. SCIP checks original-space feasibility and a separate NumPy calculation checks the HiGHS-parsed matrix and objective. The independent checker proves the three new optima and repeats the earlier nw04 proof. Other general dual checks are consistency tests. The historical istanbul-no-cutoff reference differs by 0.00004223. The [repeated exact calculation](transfer85/istanbul.txt) supports Kortral’s result. Keep the frozen reference for comparisons.
2. Next measure time to first feasible point and primal integral on untouched scheduling and network families. Compare low-precision fixing with propagation and reversible repair against the existing schedule, holding CPU resources and wall time fixed. Use 2, 10 and 60 seconds and multiple seeds. Report every family and repeat after removing the largest contributor.
3. For proof progress, log bound gain per reoptimization and per second, propagation fixings, useful cuts, basis reuse and time to first verified LP bound. On physiciansched-like models toggle one component at a time. For cancellation, reserve time for validation and output and checkpoint the best iterate before switching phases. Require improved deadline delivery without lower witness coverage or weaker aggregate bounds in repeated isolated runs.
4. Freeze the next screen by structural signatures before inspection. Group variants under permutations, row scaling and auxiliary-variable insertion. Use grouped holdouts and equal family weights. Keep separate unseen families until the scheduling policy is frozen. A credible broad claim requires gains after removing the strongest family and under matched external limits.
