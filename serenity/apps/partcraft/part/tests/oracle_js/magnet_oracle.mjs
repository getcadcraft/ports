// Node oracle for magnet.js (0.17.0): grids, B–H materials, the banded Cholesky solve (through the solver), forces.
//   node tests/oracle_js/magnet_oracle.mjs <partcraft-0.17.0>/app > tests/data/magnet_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const M = await import(pathToFileURL(path.join(appDir, 'magnet.js')).href);
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? { $n: String(v) } : v instanceof Float64Array || v instanceof Int32Array ? Array.from(v) : v)));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const mat = (d) => d.kind === 'linear' ? M.linear(d.mur) : d.kind === 'brauer' ? M.brauer(d) : M.table(d.points);
const inRect = (r, x, y) => x >= r[0] && x <= r[1] && y >= r[2] && y <= r[3];
// grids
for (const a of [[0, 10, 5, 1], [0, 10, 5, 0.5, 1.3, 2], [-3, 3, 0, 0.25, 1.15], [0, 1, 0.5, 0.1, 1.5, 0.2], [2, 4, 3, 5]]) cases.push({ op: 'gradedAxis', args: a, out: run(() => M.gradedAxis(...a)) });
for (const a of [[0, 10, 4, 6, 0.5, 1.2, 3], [0, 10, 4, 6, 0.7], [0, 5, 1, 1, 1], [-2, 2, -0.5, 0.5, 0.25, 1.1, 0.5], [0, 10, 4, 6, 3]]) cases.push({ op: 'gradedZone', args: a, out: run(() => M.gradedZone(...a)) });
for (const [xs, ys] of [[[0, 1, 2], [0, 1]], [[0, 1, 2, 3], [0, 1, 2, 3]], [[0, 1], [0, 1]], [[0], [0, 1]]]) cases.push({ op: 'gridMesh', args: [xs, ys], out: run(() => { const g = M.gridMesh(xs, ys); return { nodes: g.nodes, tris: g.tris, nx: g.nx, ny: g.ny }; }) });
// materials
const matsD = [{ kind: 'linear', mur: 1 }, { kind: 'linear', mur: 1000 }, { kind: 'brauer', k1: 49.4, k2: 2.46, k3: 520 }, { kind: 'table', points: [[0.5, 150], [1.0, 400], [1.5, 2500], [1.8, 20000], [2.1, 80000]] }, { kind: 'table', points: [[1, 100], [0.5, 50], [2, 1000]] }, { kind: 'table', points: [[0.5, 100], [1, 100]] }, { kind: 'table', points: [[0.3, 100], [0.6, 200], [0.9, 300]] }, { kind: 'table', points: [] }, { kind: 'table', points: [[-1, 5]] }];
const b2s = [0, 1e-20, 1e-6, 0.04, 0.25, 0.5, 1, 1.5, 2.25, 3.24, 4, 5, 9, 100];
for (const d of matsD) cases.push({ op: 'material', args: [d], out: run(() => { const q = mat(d); return { nu: b2s.map((b) => q.nu(b)), dnu: b2s.map((b) => q.dnu(b)), H: q.H ? [0, 0.1, 0.5, 0.75, 1, 1.4, 1.8, 2, 2.1, 3].map((b) => q.H(b)) : null, mu0: q.mu0 ?? null, nu0: q.nu0 ?? null, mur: q.mur ?? null }; }) });
// solve
const linAir = { 0: { kind: 'linear', mur: 1 }, 1: { kind: 'linear', mur: 1 }, 2: { kind: 'linear', mur: 1 } };
const sat = { 0: { kind: 'linear', mur: 1 }, 1: { kind: 'brauer', k1: 49.4, k2: 2.46, k3: 520 }, 2: { kind: 'linear', mur: 1.05 }, 3: { kind: 'table', points: [[0.5, 150], [1.0, 400], [1.5, 2500], [1.8, 20000], [2.1, 80000]] } };
const grids = {
  small: [[0, 1, 2, 3, 4, 5, 6], [0, 1, 2, 3, 4, 5, 6]],
  graded: [M.gradedAxis(-4, 4, 0, 0.5, 1.4), M.gradedZone(-3, 3, -1, 1, 0.5, 1.3, 1.5)],
  coarse: [[0, 2, 4, 6, 8], [0, 3, 6, 9]],
};
const specs = [
  { name: 'wire linear', grid: 'small', mats: linAir, rects: [[[1.5, 4.5, 1.5, 4.5], 1]], cur: { 1: 1e5 }, br: {}, inside: [2, 4, 2, 4] },
  { name: 'magnet linear', grid: 'small', mats: linAir, rects: [[[2, 4, 2, 4], 2]], cur: {}, br: { 2: [0, 1.2] }, inside: [1.9, 4.1, 1.9, 4.1] },
  { name: 'magnet in steel sat', grid: 'graded', mats: sat, rects: [[[-0.5, 0.5, -0.5, 0.5], 2], [[-2, 2, -1, 1], 1]], cur: {}, br: { 2: [1.1, 0.3] }, inside: [-0.4, 0.4, -0.4, 0.4] },
  { name: 'coil table steel', grid: 'graded', mats: sat, rects: [[[-1, 1, -0.4, 0.4], 2], [[-3, 3, -1.2, 1.2], 3]], cur: { 2: 4e6 }, br: {}, inside: [-0.5, 0.5, -0.5, 0.5] },
  { name: 'coarse steel+current', grid: 'coarse', mats: sat, rects: [[[3, 5, 4, 5], 2], [[2, 6, 3, 6], 1]], cur: { 2: 3e5 }, br: {}, inside: [3, 5, 3, 6] },
  { name: 'iterations capped', grid: 'graded', mats: sat, rects: [[[-1, 1, -0.4, 0.4], 2], [[-3, 3, -1.2, 1.2], 1]], cur: { 2: 4e6 }, br: {}, inside: [-0.5, 0.5, -0.5, 0.5], maxIter: 2 },
  { name: 'tol loose', grid: 'graded', mats: sat, rects: [[[-1, 1, -0.4, 0.4], 2], [[-3, 3, -1.2, 1.2], 1]], cur: { 2: 4e6 }, br: {}, inside: [-0.5, 0.5, -0.5, 0.5], tol: 1e-3 },
  { name: 'fixed explicit', grid: 'small', mats: linAir, rects: [[[1.5, 4.5, 1.5, 4.5], 1]], cur: { 1: 1e5 }, br: {}, fixed: { 0: 0, 6: 0.0001, 48: 0 }, inside: [2, 4, 2, 4] },
  { name: 'no material', grid: 'small', mats: { 0: { kind: 'linear', mur: 1 } }, rects: [[[1.5, 4.5, 1.5, 4.5], 1]], cur: { 1: 1e5 }, br: {}, inside: [2, 4, 2, 4] },
  { name: 'floating', grid: 'small', mats: linAir, rects: [], cur: {}, br: {}, fixed: {}, inside: [2, 4, 2, 4] },
];
for (const s of specs) {
  const [xs, ys] = grids[s.grid];
  const mesh = M.gridMesh(xs, ys), G = M.elementGeometry(mesh);
  const m = mesh.tris.length / 3;
  const region = Int32Array.from({ length: m }, (_, e) => { for (const [r, id] of s.rects) if (inRect(r, G.cx[e], G.cy[e])) return id; return 0; });
  const spec = { region, materials: Object.fromEntries(Object.entries(s.mats).map(([k, d]) => [k, mat(d)])), current: s.cur, br: s.br, ...(s.fixed ? { fixed: s.fixed } : {}), ...(s.maxIter ? { maxIter: s.maxIter } : {}), ...(s.tol ? { tol: s.tol } : {}) };
  const out = run(() => { const r = M.solveMagnetostatic(mesh, spec); const f = M.maxwell(mesh, r, (x, y) => inRect(s.inside, x, y)); return { A: r.A, Bx: r.Bx, By: r.By, Bmag: r.Bmag, energy: r.energy, iterations: r.iterations, change: r.change, converged: r.converged, force: f, area: r.geom.area, gx: r.geom.gx, gy: r.geom.gy, cx: r.geom.cx, cy: r.geom.cy }; });
  cases.push({ op: 'solve', name: s.name, xs, ys, mats: s.mats, region: Array.from(region), cur: s.cur, br: s.br, fixed: s.fixed ?? null, maxIter: s.maxIter ?? 0, tol: s.tol ?? 0, inside: s.inside, out });
}
process.stdout.write(JSON.stringify({ cases }));
