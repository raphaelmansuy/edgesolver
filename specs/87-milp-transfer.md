# Experiment 87 · How far do the MILP improvements transfer?

**Decision.** Keep the new methods available for further evaluation. Withhold a general performance claim. On 12 fresh models across three seeds the mean capped primal error fell from 77.02% to 74.49%. Removing one family reverses that result. Dual error worsened from 34.36% to 34.45%. Neither build found more than five plans in any held-out pass. The strongest dual gain occurred on a development model and has an independent rational certificate.

[December assessment](86-december-assessment.md) · [Protocol and replay](transfer87/README.md) · [All calls](transfer87/runs.csv) · [Repeats](transfer87/repeat.csv) · [Scores](transfer87/results.txt) · [Sensitivity](transfer87/effects.txt)

## Start from the two obligations

For minimization a feasible point x supplies an upper bound U. A lower bound L must hold for every feasible integer assignment. The useful output at a deadline is the pair (U,L). A solver can discover an excellent plan and still have no useful proof of its quality. A score that only counts optima or the final relative gap hides which obligation failed.

The previous assessment identifies three failure modes. Kortral can spend its time without finding a first plan. An approximate LP solution can carry useful information while failing to certify a bound. A point can pass tolerance checks yet fail after a consumer rounds the discrete decisions. The engineering plan separated these effects and tested each with different evidence.

| TRIZ principle and contradiction | Experiment and acceptance criterion | Decision |
|---|---|---|
| Inversion. Improving an approximate multiplier can still leave a wrong sign on a single open column | Construct locally affordable prices from above. Reprice every column conservatively and check the biggest gain independently | Implemented |
| Local quality. Finding the best global exchange wastes work when many separate changes pay | Commit short improving repairs as soon as found, preserving the existing work limit. Compare on identical starts and recheck all rows | Implemented |
| Separation in time. Tolerant search helps numerical progress while consumers need literal integers | Fix discrete values after reconstruction, solve only continuous recourse when necessary, then check closure again | Implemented |
| Separation of state. Additional root cuts may help a proof and hurt branching | Save the original basis and probe three extra marginal rounds. Measure the final answer | Rejected. A two-second qnet1 trial went from 16,029.69 at optimality to 17,658.42. Extra root gains did not justify that risk |
| Segmentation. Fixing many columns saves LP solves and risks infeasible combinations | Halve a tentative batch after failure. Test first feasibility on mixed models | Rejected. arki001 and ci-s4 remained without points |

The last two rows describe exploratory observations. They are excluded from the locked comparison. No production rule reads an instance identifier, reference value or benchmark file.

## Mechanics and limits

### Dual feasibility through local inequalities

For rows l ≤ Ax ≤ u and variable bounds a ≤ x ≤ b, any price vector y yields the Lagrangian lower bound

    D(y) = c₀ + Σᵢ min(lᵢ yᵢ, uᵢ yᵢ) + Σⱼ min(aⱼ rⱼ, bⱼ rⱼ)
    r = c − Aᵀy

Use only finite sides for nonzero prices in the appropriate direction. A negative residual with infinite upper bound sends D to negative infinity. If cⱼ = 0 and Aⱼᵀy > 0, multiplying y by any positive scalar preserves the violation. This explains why a small global perturbation can fail even near a good LP solution.

[The price routine](../src/search/mip/dual_sweep.rs) applies to nonnegative objectives with finite lower bounds and at least one open upper bound. For a column, let P sum positive terms Aᵢⱼyᵢ and N sum the magnitudes of negative terms. The condition P ≤ cⱼ + N is sufficient for a nonnegative residual. Shrink only the positive terms when that inequality is tight or violated. With one positive term this propagates a price ceiling along a path. With several it allocates the available credit proportionally. A price reduction can remove credit elsewhere. Repeated sweeps address those dependencies, with two balance orientations, up to 24 sweeps each and at most 20 ms of intended time. Cycles and early termination can leave an unusable proposal.

Only the existing outward-rounded full-matrix calculation can supply a finite bound. [The caller](../src/search/mip.rs) retains it separately after search. It never pairs the new value with old reduced costs or uses it to prune. This improves the reported certificate when successful. It cannot accelerate tree search in the current integration.

### Primal progress per unit of work

A cost-improving unit step on an integer variable can violate a tight row. Any successful repair must change another term of that row in the opposite direction. [Exchange search](../src/search/mip/exchange.rs) already identified blocking rows and searched short chains. Previously it could exhaust the allowance comparing repairs before committing enough of them. The first pass now commits profitable one- and two-variable changes per column, updating activities immediately. Deeper and later passes retain best-move selection. The final vector must improve the objective and satisfy the entire working model. Local choices can steer subsequent search away from a stronger bound. The held-out results provide a concrete example.

[Literal rounding](../src/search/mip/trail.rs) reuses the continuous completion of a reversible dive. With time left, it tries fixing all discrete values, allows up to 30 ms for completion and rechecks the original model. An accepted repair may raise the objective by up to 10⁻⁷ times max(1, |U|). The previous bound is retained and the reporting tolerance is tested again. Failed or late repairs leave the tolerance-feasible incumbent unchanged. Early specialized returns can bypass this path. Exact integrality across all API outputs remains open.

## What transferred?

I froze 12 further MIPLIB collection models before testing. I used the eight supported models from assessment 86 for development. The [source hashes](transfer87/lock.txt) and [executable hashes](transfer87/binaries.txt) identify the candidate and baseline. The baseline is b3df7de. I checked the new reference values against individual instance pages. The frozen collection entry for [maxgasflow](https://miplib.zib.de/instance_details_maxgasflow.html) gave −44,565,819,157.51. The individual page gives −44,565,819.31886, consistent with the objective scale observed by all three engines. I applied the individual value uniformly and preserved the original row. No model was dropped.

For each objective or dual value v, error is min(1, |v − reference| / max(1, |reference|)). A missing result scores one. Lower is better. References measure distance to the catalog, including best-known values on open models. They do not establish optimality. Each family proxy contributes one model. The first comparison used seed zero, nominal two-second limits, serial calls and rotated solver order on one M4 Max.

| Panel | Solver | Plans | Reported optima at common gap tolerance | Primal error | Dual error |
|---|---|---:|---:|---:|---:|
| Development | Parent | 6/8 | 2 | 32.59% | 34.87% |
| Development | Candidate | 6/8 | 2 | 31.87% | 23.29% |
| Development | HiGHS | 7/8 | 1 | 28.68% | 25.01% |
| Development | SCIP | 5/8 | 1 | 41.74% | 25.85% |
| Held out | Parent | 5/12 | 0 | 78.88% | 34.36% |
| Held out | Candidate | 5/12 | 0 | 75.27% | 34.51% |
| Held out | HiGHS | 4/12 | 0 | 68.80% | 25.28% |
| Held out | SCIP | 7/12 | 0 | 74.33% | 43.03% |

HiGHS stopped beavma at a native relative gap of 0.000096, outside the common 10⁻⁶ comparison tolerance. On the four new cases with both an Kortral and HiGHS incumbent, HiGHS won all four. Kortral beat SCIP on four of five shared plans. SCIP returned two additional plans. HiGHS had nine strictly stronger dual bounds versus one for Kortral among eleven comparable values. No Kortral plan on the fresh panel reached 10% of the reference.

### Which changes survive controls?

* **Open columns.** On ger50_17_trans, the parent returned 9,913.9294 with bound zero at seed zero. The candidate returned 9,492.3234 with bound 6,850.536154. At the other two seeds it found 9,425.9264 and 9,709.7498 with the same bound. The parent missed one plan. SCIP reached a bound of 6,850.628623 and HiGHS 7,054.46716 at seed zero. Removing this model leaves identical development primal scores to seven decimal places and a dual difference around 0.0005 percentage points.
* **Exchange.** On ab69-40-100 the seed-zero objective improved from −2.764 billion to −8.837 billion. Yet the dual fell from −652.578 billion to −733.334 billion. Both dual errors are clipped to one. This tradeoff persisted on all three seeds. On 2club200v15p5scn the first plan worsened from −53 to −45 and on nsrand-ipx from 128,160 to 133,280. Both tied on repeats. Core2536-691 lost about ten dual units in two runs. The tests cannot assign every final change to a single cause because timing and incumbents affect the tree.
* **Transfer sensitivity.** Across all 36 paired fresh runs, both builds returned 15 plans. Removing ab69-40-100 changes the primal result to 78.57% parent versus 78.90% candidate. The loss is small but reverses the claim. No positive general dual effect appeared.
* **Rounding.** All three beavma parent plans violated a row by 0.00139078 after literal rounding. The repaired plans had zero rounded row error, cost 383,285 and bound 383,284.999096. This remains a tolerance-based optimum.
* **Time.** On the fresh panel, driver time exceeded 2.2 seconds in one candidate and two parent runs. Treating late results as absent favors the candidate on both metrics but the dual comparison reverses when dropping core2536-691. Every ger50_17_trans driver call for both Kortral builds exceeded 2.2 seconds. That improvement cannot be claimed as a hard two-second result.

### Independent checks and attribution

All 72 returned assignments from 136 calls passed SCIP on original constraints and a separate NumPy check using the HiGHS matrix. The [archived points](transfer87/points.json.gz) support replay. Finite bounds were tested for consistency with references and observed feasible points. Most bounds have no independent proof. The [rational certificate](transfer87/dual.json) for ger50_17_trans is stronger. With x ≥ 0, y ≤ 0 and Aᵀy ≤ c, weak duality gives cᵀx ≥ yᵀAx ≥ yᵀu. The [independent checker](transfer87/proof.py) reconstructs its own prices and verifies all 22,414 columns against the imported data, including zero-cost columns. Its exact value 85,632,857,791,548,241 / 12,500,000,000,000 exceeds the three reported bounds. This proves those lower bounds on the checked model, leaving the optimality gap open.

[Same-start replay](transfer87/kernel.txt) isolated the exchange change from the tree and clock. It won 11 times, tied 61 and lost zero on the 72 archived starts. Wins occurred on three models. The [older archive](transfer87/history.txt) gave one win on opm2-z10-s4, one loss on reblock115 and 61 ties. On reblock115 both passes improved the input. The old pass reached −32,998,204.87 against −32,864,197.65 for the new pass. These are local improvements on previously returned points. The samples include duplicates and already optimal points. They establish neither statistical significance nor an end-to-end speedup.

The [new Rust tests](../src/search/mip/oracles.rs) include exhaustive small covering optima, zero-cost flow under reversed column order, deadline behavior, equality exchanges and literal rounding. The release suite passed 378 tests with three benchmark tests ignored. Strict Clippy, formatting and source-hash checks passed.

## Next decision

1. **First feasible plan.** Seven of twelve fresh cases still have no plan across all three seeds. Record the last successful propagation, number of unresolved discrete decisions and continuous completion status at each dive exit. Test a repair that frees the variables responsible for infeasible recourse. Require more checked first plans at fixed driver times.
2. **Separate primal and dual feedback.** Compare publishing a repaired incumbent immediately with retaining the same candidate privately until the current root bound completes. Hold node work fixed as well as measuring wall time. Record raw bounds before and after incumbent-driven restarts. This directly tests the mechanism suggested by ab69-40-100.
3. **Set a release criterion before opening another panel.** Require no additional invalid outputs, equal or better on-time coverage, and lower primal and dual errors after dropping each family in turn. Use fresh groups, multiple seeds, longer time limits and deterministic work counters. Archive independent price witnesses for every new pricing gain. Experiment 87 fails the proposed generalization criterion.
