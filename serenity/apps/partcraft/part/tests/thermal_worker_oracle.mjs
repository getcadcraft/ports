// Node oracle for thermal-history.js and thermal-worker.js (0.17.0): thermal stress over a transient run, the worker ops
// thermoStaticSolve, bucklingSolve, thermoHistorySolve (voxel mesh).
//   node tests/thermal_worker_oracle.mjs <partcraft-0.17.0>/app > tests/data/thermal_worker_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const W = await import(url('thermal-worker.js'));
const TH = await import(url('thermal-history.js'));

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
const post = (r) => ({ maxVm: r.maxVm, maxVmElem: r.maxVmElem, maxDisp: r.maxDisp, minSafety: Number.isFinite(r.minSafety) ? r.minSafety : null, reaction: r.reaction, groupReactions: r.groupReactions });
const vert = (v) => { const o = {}; for (const k of Object.keys(v)) o[k] = S(v[k]); return o; };
const pmS = (p) => ({ positions: S(p.positions), indices: S(p.indices), triFace: S(p.triFace) });
const cases = [];
const K = (op, job, fn, name) => cases.push({ op, name, job: J(job), out: run(() => fn(live(job))) });
const base = (extra = {}) => ({ mesh: box(0, 0, 0, 6, 2, 2), h: 1, material: 'steel', bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'force', faces: [1], total: 100, dir: [0, -1, 0] }] }, ...extra });
const hist = (tl, extra = {}) => base({ bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [] }, transient: { T0: 20, t: 100, steps: 20, theta: 1 }, heat: [{ type: 'temperature', faces: [1], T: 120 }], thermalLoad: { mode: 'transient', Tref: 20, ...tl }, ...extra });
const histOut = (r) => ({ summary: r.summary, iterations: r.iterations, converged: r.residual < 1e-7, loadTotal: r.loadTotal, u: S(r.u), ...post(r), thermal: r.thermal, dT: S(r.dT), history: r.history });
K('history', hist({ at: 'worst', solves: 5 }), (j) => histOut(TH.solveThermoHistory(j)), 'worst 5');
K('history', hist({ at: 'worst' }), (j) => histOut(TH.solveThermoHistory(j)), 'worst default');
K('history', hist({ at: 'time', time: 40 }), (j) => histOut(TH.solveThermoHistory(j)), 'at time');
K('history', hist({ at: 'worst', solves: 3 }, { elem: 'h8' }), (j) => histOut(TH.solveThermoHistory(j)), 'h8');
K('history', hist({ at: 'worst', solves: 4 }, { bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [{ type: 'gravity', g: 9810 }] } }), (j) => histOut(TH.solveThermoHistory(j)), 'with gravity');
K('history', hist({ at: 'worst', solves: 4 }, { transient: undefined }), (j) => histOut(TH.solveThermoHistory(j)), 'no transient');
K('history', hist({ mode: 'uniform', dT: 5 }), (j) => histOut(TH.solveThermoHistory(j)), 'not transient mode');
K('history', hist({ at: 'worst', solves: 3 }, { material: { E: 1000, nu: 0.3, density: 1000, yield: 10, k: 10, cp: 500 } }), (j) => histOut(TH.solveThermoHistory(j)), 'no alpha');
K('history', hist({ at: 'worst', solves: 3 }, { mesh: box(0, 0, 0, 0.1, 0.1, 0.1), h: 5 }), (j) => histOut(TH.solveThermoHistory(j)), 'no elements');
// worker ops
const ctx = () => ({ progress() {}, transfer() {} });
const staticOut = (r) => ({ kind: r.kind, summary: r.summary, iterations: r.iterations, converged: r.residual < 1e-7, maxVm: r.maxVm, maxVmElem: r.maxVmElem, maxDisp: r.maxDisp, minSafety: Number.isFinite(r.minSafety) ? r.minSafety : null, reaction: r.reaction, groupReactions: r.groupReactions, loadTotal: r.loadTotal, thermal: r.thermal, vertex: vert(r.vertex), plotMesh: pmS(r.plotMesh) });
const tb = (tl, extra = {}) => base({ bcs: { constraints: [{ type: 'fixed', faces: [0] }], loads: [] }, thermalLoad: tl, ...extra });
K('thermoStaticSolve', tb({ mode: 'uniform', dT: 100 }), (j) => staticOut(W.thermoStaticSolve(j, ctx())), 'uniform');
K('thermoStaticSolve', base(), (j) => staticOut(W.thermoStaticSolve(j, ctx())), 'no thermal load');
K('thermoStaticSolve', tb({ mode: 'field', Tref: 20 }, { heat: [{ type: 'temperature', faces: [0], T: 20 }, { type: 'temperature', faces: [1], T: 120 }], mesh: box(0, 0, 0, 3, 3, 1.5), h: 0.75 }), (j) => staticOut(W.thermoStaticSolve(j, ctx())), 'field');
const col = (extra = {}) => ({ mesh: box(0, 0, 0, 2, 2, 10), h: 1, material: 'steel', bcs: { constraints: [{ type: 'fixed', faces: [4] }], loads: [{ type: 'force', faces: [5], total: 1000, dir: [0, 0, -1] }] }, ...extra });
const buckOut = (r) => ({ summary: r.summary, factors: r.factors, converged: r.converged, negative: r.negative, loadTotal: r.loadTotal, loadMagnitude: r.loadMagnitude, preMaxVm: r.preMaxVm, preMaxDisp: r.preMaxDisp, reaction: r.reaction, thermal: r.thermal, shapes: r.shapes.map(S), plotMesh: pmS(r.plotMesh) });
K('bucklingSolve', col(), (j) => buckOut(W.bucklingSolve(j, ctx())), 'column');
K('bucklingSolve', col({ modes: 2 }), (j) => buckOut(W.bucklingSolve(j, ctx())), 'two modes');
const hsOut = (r) => ({ kind: r.kind, summary: r.summary, iterations: r.iterations, maxVm: r.maxVm, maxDisp: r.maxDisp, minSafety: Number.isFinite(r.minSafety) ? r.minSafety : null, reaction: r.reaction, loadTotal: r.loadTotal, thermal: r.thermal, history: r.history, vertex: vert(r.vertex), frames: r.frames.map(vert), plotMesh: pmS(r.plotMesh) });
K('thermoHistorySolve', hist({ at: 'worst', solves: 4 }), (j) => hsOut(W.thermoHistorySolve(j, ctx())), 'worst 4');
K('thermoHistorySolve', hist({ at: 'time', time: 60 }, { mesh: box(0, 0, 0, 3, 3, 1.5), h: 0.75 }), (j) => hsOut(W.thermoHistorySolve(j, ctx())), 'at time');
console.log(JSON.stringify({ cases }));
