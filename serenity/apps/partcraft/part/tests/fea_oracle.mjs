// Node oracle for fea.js, buckling.js (0.17.0): static and modal studies on the voxel grid, thermal stress, linear buckling.
//   node tests/fea_oracle.mjs <partcraft-0.17.0>/app > tests/data/fea_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const FE = await import(url('fea.js'));
const ENV = await import(url('env/env.js'));
const BK = await import(url('buckling.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const S = (a) => { const v = Array.from(a), f = v.filter((x) => Number.isFinite(x)); let sum = 0, w = 0; v.forEach((x, i) => { if (Number.isFinite(x)) { sum += x; w += x * ((i % 7) + 1); } });
  return { n: v.length, nan: v.length - f.length, sum, wsum: w, min: f.length ? Math.min(...f) : null, max: f.length ? Math.max(...f) : null, first: v.slice(0, 5), last: v.slice(-5) }; };
const box = (x0, y0, z0, x1, y1, z1) => {
  const positions = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const q = [[0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]];
  const indices = [], triFace = [];
  q.forEach(([a, b, c, d], f) => { indices.push(a, b, c, a, c, d); triFace.push(f, f); });
  return { positions, indices, triFace };
};
const live = (job) => ({ ...job, mesh: { positions: Float64Array.from(job.mesh.positions), indices: Uint32Array.from(job.mesh.indices), triFace: Int32Array.from(job.mesh.triFace) } });
const post = (r) => ({ maxVm: r.maxVm, maxVmElem: r.maxVmElem, maxDisp: r.maxDisp, minSafety: Number.isFinite(r.minSafety) ? r.minSafety : null, reaction: r.reaction, groupReactions: r.groupReactions, compliance: r.compliance,
  vmNode: S(r.vmNode), vmElem: S(r.vmElem), disp: S(r.disp) });
const sumOf = (r) => ({ kind: r.kind, summary: r.summary });
const studyOut = (r) => r.kind === 'modal' ? { ...sumOf(r), freqs: r.freqs, shape0: S(r.shapes[0]) }
  : { ...sumOf(r), iterations: r.iterations, converged: r.residual < 1e-7, u: S(r.u), loadTotal: r.loadTotal, groups: { constraints: r.groups.constraints.map((g) => ({ type: g.type, nodes: S(g.nodes) })), loads: r.groups.loads.map((g) => ({ type: g.type, nodes: S(g.nodes) })) }, ...post(r) };
const cases = [];
const K = (op, job, fn, name) => cases.push({ op, name, job: J(job), out: run(() => fn(live(job))) });

const base = (extra = {}) => ({ mesh: box(0, 0, 0, 6, 2, 2), h: 1, material: 'steel', bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'force', faces: [1], total: 100, dir: [0, -1, 0] }] }, ...extra });
const withBcs = (bcs, extra = {}) => base({ bcs, ...extra });
const faces6 = Array.from({ length: 6 }, () => ({ area: 4 }));
const studies = [
  ['h8i force', base()],
  ['h8 force', base({ elem: 'h8' })],
  ['normal force', withBcs({ constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'force', faces: [1], total: 50, dir: 'normal' }] })],
  ['pressure exact area', withBcs({ constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'pressure', faces: [1], p: 2 }] }, { faces: faces6 })],
  ['pressure mesh area', withBcs({ constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'pressure', faces: [3], p: 1.5 }] })],
  ['gravity', withBcs({ constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'gravity', dir: [0, -1, 0] }] })],
  ['gravity g', withBcs({ constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'gravity', g: 4000 }, { type: 'force', faces: [1], total: 10, dir: [0, 0, 1] }] }, { material: 'al6061' })],
  ['frictionless x3', withBcs({ constraints: [{ type: 'frictionless', faces: [0] }, { type: 'frictionless', faces: [2] }, { type: 'frictionless', faces: [4] }], loads: [{ type: 'force', faces: [1], total: 30, dir: [1, 0, 0] }] })],
  ['fixed axes', withBcs({ constraints: [{ type: 'fixed', faces: [0], axes: [0, 1, 2] }, { type: 'fixed', faces: [1], axes: [1] }], loads: [{ type: 'force', faces: [3], total: 20, dir: [0, 0, -1] }] })],
  ['h 0.5', base({ h: 0.5, material: 'ti64' })],
  ['odd box', base({ mesh: box(0.2, -1, 0.5, 5.7, 1.3, 2.9), h: 0.8 })],
  ['not held', withBcs({ constraints: [{ type: 'frictionless', faces: [0] }], loads: [{ type: 'force', faces: [1], total: 30, dir: [1, 0, 0] }] })],
  ['no constraint nodes', withBcs({ constraints: [{ type: 'fixed', faces: [99] }], loads: [{ type: 'force', faces: [1], total: 30 }] })],
  ['no load nodes', withBcs({ constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'force', faces: [77], total: 30 }] })],
  ['no elements', base({ mesh: box(0, 0, 0, 0.1, 0.1, 0.1), h: 5 })],
  ['env gravity', base({ env: ENV.newEnv('moon'), bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'gravity' }] } })],
  ['modal', base({ kind: 'modal', modes: 3 })],
  ['modal h8', base({ kind: 'modal', modes: 2, elem: 'h8', mesh: box(0, 0, 0, 4, 2, 1) })],
  ['multigrid', base({ mesh: box(0, 0, 0, 12, 6, 6), h: 0.5, material: 'al6061' })],
  ['multigrid hole', base({ mesh: box(0, 0, 0, 14, 7, 5), h: 0.5 })],
];
for (const [name, job] of studies) K('study', job, (j) => studyOut(FE.solveStudy(j)), name);
// load sets: one grid, two solves
{
  const job = base({ loadSets: [{ loads: [{ type: 'force', faces: [1], total: 100, dir: [0, -1, 0] }] }, { loads: [{ type: 'pressure', faces: [3], p: 1 }, { type: 'gravity' }] }] });
  K('cases', job, (j) => FE.solveStudyCases(j).map(studyOut), 'two load sets');
}
// buckling and thermal stress
const col = (extra = {}) => ({ mesh: box(0, 0, 0, 2, 2, 10), h: 1, material: 'steel', bcs: { constraints: [{ type: 'fixed', faces: [4] }], loads: [{ type: 'force', faces: [5], total: 1000, dir: [0, 0, -1] }] }, ...extra });
const buckOut = (r) => ({ summary: r.summary, factors: r.factors, shapes: r.shapes.map(S), converged: r.converged, negative: r.negative, loadTotal: r.loadTotal, loadMagnitude: r.loadMagnitude, preMaxVm: r.preMaxVm, preMaxDisp: r.preMaxDisp, reaction: r.reaction, thermal: r.thermal });
K('buckling', col(), (j) => buckOut(BK.solveBuckling(j)), 'column');
K('buckling', col({ modes: 2, elem: 'h8' }), (j) => buckOut(BK.solveBuckling(j)), 'column h8');
K('buckling', col({ bcs: { constraints: [{ type: 'fixed', faces: [4] }], loads: [{ type: 'force', faces: [5], total: -1000, dir: [0, 0, -1] }] } }), (j) => buckOut(BK.solveBuckling(j)), 'reversed');
K('buckling', col({ thermalLoad: { mode: 'uniform', dT: 40 } }), (j) => buckOut(BK.solveBuckling(j)), 'uniform dT');
const tsOut = (r) => ({ kind: r.kind, summary: r.summary, iterations: r.iterations, u: S(r.u), loadTotal: r.loadTotal, thermal: r.thermal, dT: r.dT ? S(r.dT) : null, ...post(r) });
const tbase = (tl, extra = {}) => base({ bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [] }, thermalLoad: tl, ...extra });
K('thermoStatic', tbase({ mode: 'uniform', dT: 100 }), (j) => tsOut(BK.solveThermoStatic(j)), 'uniform');
K('thermoStatic', tbase({ mode: 'uniform', dT: 100 }, { elem: 'h8' }), (j) => tsOut(BK.solveThermoStatic(j)), 'uniform h8');
K('thermoStatic', tbase({ mode: 'field', Tref: 20 }, { heat: [{ type: 'temperature', faces: [0], T: 20 }, { type: 'temperature', faces: [1], T: 120 }] }), (j) => tsOut(BK.solveThermoStatic(j)), 'field');
K('thermoStatic', tbase({ mode: 'transient', time: 50, Tref: 20 }, { transient: { T0: 20, t: 100, steps: 10, theta: 1 }, heat: [{ type: 'temperature', faces: [1], T: 120 }] }), (j) => tsOut(BK.solveThermoStatic(j)), 'transient');
K('thermoStatic', tbase({ mode: 'transient', time: 50 }), (j) => tsOut(BK.solveThermoStatic(j)), 'transient without run');
K('thermoStatic', tbase({ mode: 'uniform', dT: 10 }, { material: { E: 1000, nu: 0.3, density: 1000, yield: 10 } }), (j) => tsOut(BK.solveThermoStatic(j)), 'no alpha');
K('thermoStatic', tbase({ mode: 'uniform', dT: 100 }, { bcs: { constraints: [{ type: 'fixed', faces: [0] }, { type: 'fixed', faces: [1] }], loads: [] } }), (j) => tsOut(BK.solveThermoStatic(j)), 'both ends');
// small helpers
const T = { fixed: FE.typeWord('fixed'), unknown: FE.typeWord('zzz') };
cases.push({ op: 'typeWord', job: null, out: { ok: T } });
cases.push({ op: 'symEig', job: null, out: { ok: (() => { const A = [4, 1, 0.5, 1, 3, 0.2, 0.5, 0.2, 2]; const r = FE.symEig(A, 3); return { values: r.values, vectors: Array.from(r.vectors) }; })() } });
cases.push({ op: 'faceIndex', job: null, out: { ok: [FE.faceIndex([{ name: 'a', at: [0, 0, 0] }, { name: 'b' }, { name: 'a', at: [5, 0, 0] }], { name: 'a', at: [4, 0, 0] }), FE.faceIndex([{ name: 'a' }], { name: 'z' })] } });
cases.push({ op: 'vonMises', job: null, out: { ok: [FE.vonMises([1, 2, 3, 4, 5, 6]), FE.vonMises([0, 0, 0, 0, 0, 0])] } });
console.log(JSON.stringify({ cases }));
