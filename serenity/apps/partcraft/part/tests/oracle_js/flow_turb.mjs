// Node oracle for flow-turb.js (0.17.0): Spalding's law and its inverse, the model attached to small lattices (channels, a sphere with
// known wall normals, an inflow / outflow duct) and stepped with flow.js `step`; long arrays are saved as digests (length, sums, ends).
//   node tests/oracle_js/flow_turb.mjs <partcraft-0.17.0>/app > tests/data/flow_turb_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import { readFileSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const F = await import(url('flow.js'));
const FT = await import(url('flow-turb.js'));
// a copy of flow-turb.js with its private helpers exported (the module itself is unchanged)
let src = readFileSync(path.join(appDir, 'flow-turb.js'), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${url(f)}'`);
src += '\nexport { fv1, minmod, grad, dSpalding, wallDistance };\n';
const tmp = path.join(mkdtempSync(path.join(tmpdir(), 'flowturb-')), 'flow-turb-copy.mjs');
writeFileSync(tmp, src);
const FX = await import(pathToFileURL(tmp).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const digest = (a, keep = 6) => {
  if (a === null || a === undefined) return null;
  const x = Array.from(a);
  let s = 0, w = 0, q = 0, nan = 0;
  for (let i = 0; i < x.length; i++) { if (Number.isNaN(x[i])) { nan++; continue; } s += x[i]; w += x[i] * (1 + (i % 13)); q += x[i] * x[i]; }
  return { n: x.length, nan, sum: s, wsum: w, sq: q, head: x.slice(0, keep), tail: x.slice(-keep) };
};

// ---- domains as plain data
const box = (nx, ny, nz, { solid = ['y'], periodic = [true, false, true], groups = [null] } = {}) => {
  const kind = new Array(nx * ny * nz).fill(0);
  for (let k = 0; k < nz; k++) for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    if ((solid.includes('y') && (j === 0 || j === ny - 1)) || (solid.includes('z') && (k === 0 || k === nz - 1))) kind[i + nx * (j + ny * k)] = -1;
  }
  return { nx, ny, nz, kind, periodic, groups, walls: {} };
};
const setCells = (d, f, g) => { for (let k = 0; k < d.nz; k++) for (let j = 0; j < d.ny; j++) for (let i = 0; i < d.nx; i++) if (f(i, j, k)) d.kind[i + d.nx * (j + d.ny * k)] = g; };
const mkDom = (d) => ({ nx: d.nx, ny: d.ny, nz: d.nz, kind: Int32Array.from(d.kind), periodic: d.periodic, groups: d.groups, wallGroup: Object.keys(d.walls).length ? (c, i) => d.walls[c + ':' + i] ?? null : undefined });
const sphere = (d, cx, cy, cz, r) => {
  setCells(d, (i, j, k) => (i + 0.5 - cx) ** 2 + (j + 0.5 - cy) ** 2 + (k + 0.5 - cz) ** 2 < r * r, -1);
  const { nx, ny, nz } = d;
  for (let k = 0; k < nz; k++) for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const c = i + nx * (j + ny * k);
    if (d.kind[c] !== 0) continue;
    for (let q = 1; q < 19; q++) {
      const ii = i + F.CX[q], jj = j + F.CY[q], kk = k + F.CZ[q];
      if (ii < 0 || jj < 0 || kk < 0 || ii >= nx || jj >= ny || kk >= nz) continue;
      if (d.kind[ii + nx * (jj + ny * kk)] !== -1) continue;
      const p = [i + 0.5 - cx, j + 0.5 - cy, k + 0.5 - cz], v = [F.CX[q], F.CY[q], F.CZ[q]];
      const A = v[0] ** 2 + v[1] ** 2 + v[2] ** 2, B = 2 * (p[0] * v[0] + p[1] * v[1] + p[2] * v[2]), C = p[0] ** 2 + p[1] ** 2 + p[2] ** 2 - r * r;
      const disc = B * B - 4 * A * C;
      if (disc < 0) continue;
      const t = (-B - Math.sqrt(disc)) / (2 * A);
      if (!(t > 0 && t <= 1)) continue;
      const n = [p[0] + t * v[0], p[1] + t * v[1], p[2] + t * v[2]], nl = Math.hypot(...n);
      d.walls[c + ':' + q] = { q: t, d: t, n: [-n[0] / nl, -n[1] / nl, -n[2] / nl] };
    }
  }
};
const GV = (u) => ({ type: 'velocity', u }), GP = (rho) => ({ type: 'pressure', rho });
const nuOf = 2e-4, tauOf = 0.5 + 3 * nuOf;
const channel = () => box(12, 10, 3);
const duct = () => { const d = box(14, 8, 7, { solid: ['y', 'z'], periodic: [false, false, false], groups: [null, GV([0.04, 0, 0]), GP(1)] }); setCells(d, (i, j, k) => i === 0 && d.kind[i + 14 * (j + 8 * k)] === 0, 1); setCells(d, (i, j, k) => i === 13 && d.kind[i + 14 * (j + 8 * k)] === 0, 2); return d; };
const withSphere = () => { const d = box(14, 10, 10, { solid: ['y', 'z'] }); sphere(d, 7, 5, 5, 2.2); return d; };
const nfOf = (d) => F.buildLattice(mkDom(d)).nf;
const scenarios = [
  { name: 'channel', dom: channel(), st: { tau: tauOf, force: [2e-6, 0, 0], eddy: true, smagorinsky: FT.STABILIZER }, sa: { nu: nuOf }, steps: [1, 2, 3, 6, 25, 60] },
  { name: 'channel-nofeedback', dom: channel(), st: { tau: tauOf, force: [2e-6, 0, 0], eddy: true, smagorinsky: FT.STABILIZER }, sa: { nu: nuOf, feedback: false }, steps: [2, 11, 40] },
  { name: 'channel-ref', dom: channel(), st: { tau: tauOf, force: [2e-6, 0, 0], eddy: true, smagorinsky: FT.STABILIZER, u0: [0.01, 0, 0] }, sa: { nu: nuOf, ref: true }, steps: [2, 11, 40] },
  { name: 'channel-opts', dom: channel(), st: { tau: tauOf, force: [3e-6, 0, 0], eddy: true, smagorinsky: 0.1, u0: [0.02, 0, 0] }, sa: { nu: nuOf, nuIn: 1e-3, nt0: 2e-3, every: 3, relax: 0.5 }, steps: [3, 9, 45] },
  { name: 'channel-every1', dom: channel(), st: { tau: tauOf, force: [2e-6, 0, 0], eddy: true }, sa: { nu: nuOf, every: 1 }, steps: [1, 4, 25] },
  { name: 'sphere', dom: withSphere(), st: { tau: tauOf, force: [1e-6, 0, 0], eddy: true, smagorinsky: FT.STABILIZER, u0: [0.03, 0, 0] }, sa: { nu: nuOf }, steps: [2, 8, 30] },
  { name: 'duct', dom: duct(), st: { tau: tauOf, eddy: true, smagorinsky: FT.STABILIZER, u0: [0.04, 0, 0] }, sa: { nu: nuOf }, steps: [2, 8, 40] },
  { name: 'duct-inflow', dom: duct(), st: { tau: tauOf, eddy: true, smagorinsky: FT.STABILIZER, u0: [0.04, 0, 0] }, sa: { nu: nuOf, inflowOf: 'ramp' }, steps: [2, 8, 40] },
];
const snap = (S, T) => ({
  step: S.step, updates: T.updates, dt: T.dt, nt: digest(T.nt), ntNew: digest(T.ntNew), nut: digest(S.nut), nueff: digest(S.nueff), ux: digest(S.ux), uy: digest(S.uy), uz: digest(S.uz), rho: digest(S.rho),
  utau: digest(T.wall.utau), yplus: digest(T.wall.yplus), us: digest(T.wall.us), uw: digest(T.wall.uw), linA: digest(S.lin.a), wallStress: digest(S.wallStress),
});
const out = [];
for (const sc of scenarios) {
  const S = F.makeState(F.buildLattice(mkDom(sc.dom)), sc.st);
  const nf = S.lat.nf;
  const saOpts = { ...sc.sa };
  if (saOpts.inflowOf === 'ramp') { saOpts.inflow = Float64Array.from({ length: nf }, (_, i) => 1e-3 * (1 + (i % 7) / 7)); delete saOpts.inflowOf; }
  const T = FT.attachSA(S, saOpts);
  const init = { nb6: digest(T.nb6), wallOf: digest(T.wallOf), dist: digest(T.dist), wall: { cell: digest(T.wall.cell), n: digest(T.wall.n), d: digest(T.wall.d), part: digest(T.wall.part), start: digest(T.wall.start), lin: digest(T.wall.lin), c: digest(T.wall.c), fac: digest(T.wall.fac), refIdx: digest(T.wall.refIdx), refW: digest(T.wall.refW) }, ...snap(S, T), wallSlot: digest(S.wallSlot), dt0: T.dt };
  const shots = [];
  let s = 0;
  for (const target of sc.steps) { while (s < target) { F.step(S); s++; } shots.push({ at: target, ...snap(S, T) }); }
  out.push({ name: sc.name, dom: sc.dom, st: sc.st, sa: { ...sc.sa }, inflow: saOpts.inflow ? Array.from(saOpts.inflow) : null, steps: sc.steps, init: jn(init), shots: jn(shots), stats: jn(FT.wallStats(T)), force: jn(FT.wallForceCorrection(T, S)) });
}
// a state without an eddy viscosity
let noEddy;
try { FT.attachSA(F.makeState(F.buildLattice(mkDom(channel())), { tau: tauOf }), { nu: nuOf }); noEddy = 'no error'; } catch (e) { noEddy = e.message; }
// the pure functions
const ups = [0, -1, 0.5, 1, 3, 8, 15, 22.5, 30, 50, NaN];
const spald = ups.map((u) => ({ u, s: FT.spalding(u), d: FX.dSpalding(u), fv: FX.fv1(u) }));
const upl = [0, -3, 0.1, 1, 5, 11, 30, 100, 400, 3000, 1e5, NaN].map((y) => ({ y, u: FT.uPlus(y) }));
const fric = [];
for (const [U, y, nu, guess] of [[0.05, 1, 2e-4, 0], [0.05, 0.5, 2e-4, 0], [0.2, 3, 1e-3, 0.01], [0.001, 1, 1e-2, 0], [1, 1, 1e-6, 0], [0, 1, 1e-3, 0], [0.1, 0, 1e-3, 0], [-1, 1, 1e-3, 0], [0.1, 1, 1e-3, 5], [0.1, 1, 1e-3, 1e-9], [NaN, 1, 1e-3, 0], [5, 0.2, 1e-5, 0.3], [0.05, 1, 2e-4, undefined]]) fric.push({ args: [U, y, nu, guess ?? null], v: FT.frictionVelocity(U, y, nu, guess) });
const mm = [[1, 2], [-1, 2], [2, 1], [-3, -1], [0, 1], [1, 0], [-1, -2], [NaN, 1], [1, NaN], [0.5, 0.5]].map(([a, b]) => ({ a, b, v: FX.minmod(a, b) }));
const gr = [];
{ const a = [1, 4, 9, 16, 25]; for (const [n, p, m] of [[2, 3, 1], [2, 3, -1], [2, -2, 1], [2, -1, -3], [0, 1, -1], [4, -3, 3]]) gr.push({ n, p, m, v: FX.grad(a, n, p, m) }); }
const consts = { SA: FT.SA, WALL_LAW: FT.WALL_LAW, YPLUS_RANGE: FT.YPLUS_RANGE, STABILIZER: FT.STABILIZER };
process.stdout.write(JSON.stringify(jn({ scenarios: out, noEddy, spald, upl, fric, mm, gr, consts })));
