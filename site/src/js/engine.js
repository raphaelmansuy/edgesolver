// One place that knows how to ask Kortral for each kind of model. Used by the web worker, the build and the tests.
export function ask(solver, { action, source, timeLimitMs = 2000 }) {
  const options = { timeLimitMs, seed: 0 };
  const calls = {
    lp: () => solver.solveLp(source, options),
    hxm: () => solver.solveHxm(source, options),
    mps: () => solver.solveMps(source, options),
    nl: () => solver.solveNl(source, options),
    fzn: () => solver.solveFzn(source, options),
    "json-model": () => solver.solveModel(source, options),
    "vrp-json": () => solver.solveVrp(source, options),
    iis: () => solver.computeIis(source, options),
  };
  if (!calls[action]) throw new Error(`Unknown model type: ${action}`);
  const result = calls[action]();
  if (result.error) throw new Error(result.error);
  return result;
}

/** Solve one game scenario. `run` is any function that takes a request and returns (a promise of) a result. */
export async function solveGame(game, scenario, run) {
  const request = game.request(scenario);
  const result = await run(request);
  let plan = null;
  let status = result.status ?? (result.verified ? "Feasible" : result.verified_minimal ? "Optimal" : "Unknown");
  if (!["Infeasible", "Unknown", "NoIisFound", "Unbounded"].includes(status)) plan = game.decode(scenario, result);
  const answer = { request, result, plan, status, ms: result.wall_ms };
  if (game.proof) {
    const proofRequest = game.proof(scenario);
    const proofResult = await run(proofRequest);
    answer.proof = { request: proofRequest, result: proofResult, quickPlan: plan };
    if (["Optimal", "Feasible"].includes(proofResult.status)) answer.plan = game.decodeProof(scenario, proofResult);
    answer.status = proofResult.status;
    answer.ms = (answer.ms ?? 0) + proofResult.wall_ms;
  }
  return answer;
}
