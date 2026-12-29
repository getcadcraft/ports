// Node oracle for thermal-history.js (0.17.0) on tetrahedra (mesher 'tet'): the stress history of a transient heat run.
//   node tests/thermal_history_tet_oracle.mjs <partcraft-0.17.0>/app > tests/data/thermal_history_tet_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const TF = await import(url('tetfea.js'));
const FE = await import(url('fea.js'));
const TH = await import(url('thermal-history.js'));
const ENV = await import(url('env/env.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const S = (a) => { const v = Array.from(a), f = v.filter((x) => Number.isFinite(x)); let sum = 0, w = 0; v.forEach((x, i) => { if (Number.isFinite(x)) { sum += x; w += x * ((i % 7) + 1); } });
  return { n: v.length, nan: v.length - f.length, sum, wsum: w, min: f.length ? f.reduce((a, b) => Math.min(a, b)) : null, max: f.length ? f.reduce((a, b) => Math.max(a, b)) : null, first: v.slice(0, 5), last: v.slice(-5) }; };
const cases = [];
const K = (op, name, input, fn) => cases.push({ op, name, input: J(input), out: run(fn) });

// ---- meshes (as tetmesh_oracle): a box and a cylinder
const boxMesh = (a, b, c) => {
  const P = [], I = [], TF = [];
  const v = [[0, 0, 0], [a, 0, 0], [a, b, 0], [0, b, 0], [0, 0, c], [a, 0, c], [a, b, c], [0, b, c]];
  const quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [3, 0, 4, 7]];
  v.forEach((p) => P.push(...p));
  quads.forEach((q, f) => { I.push(q[0], q[1], q[2], q[0], q[2], q[3]); TF.push(f, f); });
  const segs = []; [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]].forEach(([i, j]) => segs.push(...v[i], ...v[j]));
  return { positions: P, indices: I, triFace: TF, edgeSegs: segs };
};
const boxFaces = (a, b, c) => [
  { type: 'plane', n: [0, 0, -1], o: [0, 0, 0], area: a * b }, { type: 'plane', n: [0, 0, 1], o: [0, 0, c], area: a * b }, { type: 'plane', n: [0, -1, 0], o: [0, 0, 0], area: a * c },
  { type: 'plane', n: [0, 1, 0], o: [0, b, 0], area: a * c }, { type: 'plane', n: [1, 0, 0], o: [a, 0, 0], area: b * c }, { type: 'plane', n: [-1, 0, 0], o: [0, 0, 0], area: b * c }];
const cylMesh = (r, hgt, n) => {
  const P = [], I = [], TF = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; P.push(r * Math.cos(a), r * Math.sin(a), 0, r * Math.cos(a), r * Math.sin(a), hgt); }
  P.push(0, 0, 0, 0, 0, hgt);
  const c0 = 2 * n, c1 = 2 * n + 1;
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    I.push(2 * i, 2 * j, 2 * j + 1, 2 * i, 2 * j + 1, 2 * i + 1); TF.push(0, 0);
    I.push(c0, 2 * j, 2 * i); TF.push(1);
    I.push(c1, 2 * i + 1, 2 * j + 1); TF.push(2);
  }
  return { positions: P, indices: I, triFace: TF };
};
const cylFaces = (r, hgt) => [{ type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r, area: 2 * Math.PI * r * hgt }, { type: 'plane', n: [0, 0, -1], o: [0, 0, 0], area: Math.PI * r * r }, { type: 'plane', n: [0, 0, 1], o: [0, 0, hgt], area: Math.PI * r * r }];
const sphMesh = (r, nu, nv) => {
  const P = [], I = [], TF = [];
  P.push(0, 0, -r);
  for (let j = 1; j < nv; j++) for (let i = 0; i < nu; i++) { const th = Math.PI * j / nv, ph = 2 * Math.PI * i / nu; P.push(r * Math.sin(th) * Math.cos(ph), r * Math.sin(th) * Math.sin(ph), -r * Math.cos(th)); }
  P.push(0, 0, r);
  const top = P.length / 3 - 1, ring = (j, i) => 1 + (j - 1) * nu + (i % nu);
  for (let i = 0; i < nu; i++) { I.push(0, ring(1, i + 1), ring(1, i)); TF.push(0); }
  for (let j = 1; j < nv - 1; j++) for (let i = 0; i < nu; i++) { I.push(ring(j, i), ring(j, i + 1), ring(j + 1, i + 1), ring(j, i), ring(j + 1, i + 1), ring(j + 1, i)); TF.push(0, 0); }
  for (let i = 0; i < nu; i++) { I.push(top, ring(nv - 1, i), ring(nv - 1, i + 1)); TF.push(0); }
  return { positions: P, indices: I, triFace: TF };
};
const sphFaces = (r) => [{ type: 'sphere', area: 4 * Math.PI * r * r, surf: { type: 'sphere', c: [0, 0, 0], r, range: [0, 6.283185307179586, -1.5707963267948966, 1.5707963267948966] } }];


const base = (extra = {}) => ({ mesh: boxMesh(10, 6, 4), faces: boxFaces(10, 6, 4), h: 2.5, material: 'steel', mesher: 'tet', ...extra });
const hist = (tl, extra = {}) => base({ bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [] }, transient: { T0: 20, t: 100, steps: 10, theta: 1 }, heat: [{ type: 'temperature', faces: [4], T: 120 }], thermalLoad: { mode: 'transient', Tref: 20, ...tl }, ...extra });
const histOut = (r, frames) => ({ summary: r.summary, iterations: r.iterations, converged: r.residual < 1e-7, loadTotal: r.loadTotal, u: S(r.u), maxVm: r.maxVm, maxVmElem: r.maxVmElem, maxDisp: r.maxDisp, minSafety: Number.isFinite(r.minSafety) ? r.minSafety : null,
  reaction: r.reaction, groupReactions: r.groupReactions, vm: S(r.vm), s1: S(r.s1), err: S(r.err), thermal: r.thermal, dT: S(r.dT), history: r.history, groups: { constraints: r.groups.constraints.map((x) => ({ type: x.type, nodes: S(x.nodes) })), loads: r.groups.loads.map((x) => ({ type: x.type, nodes: S(x.nodes) })) }, frames });
const H = (name, job) => K('history', name, { job }, () => { const fr = []; const r = TH.solveThermoHistory({ ...job }, () => {}, null, { onFrame: (i, f) => fr.push({ i, time: f.time, maxVm: f.res.maxVm.value, dT: S(f.dT), n: f.u.length }) }); return histOut(r, fr); });
H('worst 4', hist({ at: 'worst', solves: 4 }));
H('worst default', hist({ at: 'worst' }));
H('at time', hist({ at: 'time', time: 40 }));
H('with a load and gravity', hist({ at: 'worst', solves: 3 }, { bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'gravity' }, { type: 'pressure', faces: [3], p: 1 }] } }));
H('convection and Tref', hist({ at: 'worst', solves: 3, Tref: 25 }, { heat: [{ type: 'temperature', faces: [5], T: 90 }, { type: 'convection', faces: [4], h: 30, Tamb: 20 }] }));
H('no transient', hist({ at: 'worst', solves: 4 }, { transient: undefined }));
H('not transient mode', hist({ mode: 'uniform', dT: 5 }));
H('no alpha', hist({ at: 'worst', solves: 3 }, { material: { name: 'x', E: 1000, nu: 0.3, density: 1000, yield: 10, k: 10, cp: 500 } }));
H('not held', hist({ at: 'worst', solves: 3 }, { bcs: { constraints: [], loads: [] } }));
H('heat on no face', hist({ at: 'worst', solves: 3 }, { heat: [{ type: 'temperature', faces: [9], T: 120 }] }));
console.log(JSON.stringify({ cases }));
