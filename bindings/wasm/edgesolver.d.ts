export interface SolveOptions {
  timeLimitMs?: number;
  seed?: number | bigint;
  inputData?: string;
}

export interface JsonLpModel {
  maximize?: boolean;
  c0?: number;
  c: number[];
  lx: number[];
  ux: number[];
  lc?: number[];
  uc?: number[];
  is_int?: boolean[];
  names?: string[];
  triplets?: [number, number, number][];
}

export interface JsonVrpInput {
  coords: [number, number][];
  demands: number[];
  capacity: number;
}

export class EdgeSolver {
  static load(
    source: string | URL | Response | BufferSource | WebAssembly.Module
  ): Promise<EdgeSolver>;
  version(): { name: string; version: string; target: string; formats: string[] };
  solveHxm(source: string, options?: SolveOptions): Record<string, unknown>;
  solveMps(mpsText: string, options?: SolveOptions): Record<string, unknown>;
  solveLp(lpText: string, options?: SolveOptions): Record<string, unknown>;
  solveNl(nlText: string, options?: SolveOptions): Record<string, unknown>;
  solveFzn(fznText: string, options?: { timeLimitMs?: number }): Record<string, unknown>;
  solveModel(model: JsonLpModel | string, options?: SolveOptions): Record<string, unknown>;
  computeIis(model: JsonLpModel | string, options?: { timeLimitMs?: number }): Record<string, unknown>;
  solveVrp(vrpInput: JsonVrpInput | string, options?: { timeLimitMs?: number }): Record<string, unknown>;
}

export default EdgeSolver;
