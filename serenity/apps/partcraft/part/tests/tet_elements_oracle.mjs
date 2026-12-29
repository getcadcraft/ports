// Node oracle for tet-elements.js (0.17.0): the TET10 element, the mesh adapter, the thermal, thermal-stress and buckling studies on tets.
//   node tests/tet_elements_oracle.mjs <partcraft-0.17.0>/app > tests/data/tet_elements_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const TF = await import(url('tetfea.js'));
const FE = await import(url('fea.js'));
const TE = await import(url('tet-elements.js'));
const TH = await import(url('thermal.js'));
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


const tetEl = (curve) => {
  const c = [[0, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 4]];
  const ed = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];
  const X = c.map((p) => [...p]);
  ed.forEach(([i, j], k) => { const m = c[i].map((v, a) => (v + c[j][a]) / 2); if (curve) m[k % 3] += curve; X.push(m); });
  return Float64Array.from(X.flat());
};
for (const [name, curve] of [['straight', 0], ['curved', 0.12]]) {
  K('element', name, { curve }, () => {
    const X = tetEl(curve), el = TE.TET10, A = (n) => new Float64Array(n);
    const dT = Float64Array.from({ length: 10 }, (_, i) => 5 + i * 0.5), ue = Float64Array.from({ length: 30 }, (_, i) => 1e-3 * Math.sin(i * 0.7 + 0.3));
    const sig = Float64Array.from({ length: 24 }, (_, i) => 10 * Math.cos(i * 0.9));
    const Xf = Float64Array.from([0, 0, 0, 2, 0, 0, 0, 3, 0, 1, 0, 0.05, 1, 1.5, 0.05, 0, 1.5, 0.05]);
    return {
      type: el.type, npe: el.npe, nip: el.nip, npf: el.face.npf,
      cond: S(el.conductivity(X, 51.9e-3, A(100))), cap: S(el.capacity(X, 3.8e-3, A(100), false)), capL: S(el.capacity(X, 3.8e-3, A(10), true).subarray(0, 10)), capLarr: Array.from(el.capacity(X, 3.8e-3, A(10), true)),
      heat: Array.from(el.heatLoad(X, 2e-3, A(10))), grad: Array.from(el.gradient(X, Float64Array.from({ length: 10 }, (_, i) => 20 + i * i * 0.3 + (i % 3)), A(3))),
      load: Array.from(el.thermalLoad(X, 200000, 0.3, 1.2e-5, dT, A(30))), stress: Array.from(el.stressPoints(X, 200000, 0.3, ue, A(24))), stressT: Array.from(el.stressPoints(X, 200000, 0.3, ue, A(24), { alpha: 1.2e-5, dT })),
      geo: S(el.geometricStiffness(X, sig, A(100))), geo7: Array.from(el.geometricStiffness(X, sig, A(100)).subarray(0, 12)), fmass: S(el.face.mass(Xf, A(36))), fload: Array.from(el.face.load(Xf, A(6))),
      registered: TH.ELEMENTS.tet10 === el,
    };
  });
}
const base = (mesh, faces, extra = {}) => ({ mesh, faces, h: 2.5, material: 'steel', ...extra });
const adapter = (job) => {
  const m = TF.meshJob(job).model, a = TE.tetMeshAdapter(m), x = new Float64Array(30);
  a.elemX(3, x);
  return { type: a.type, nn: a.nn, ne: a.ne, npe: a.npe, volume: a.volume, area: S(a.facets.area), nodes: S(a.facets.nodes), npf: a.facets.npf, on: Array.from(a.facetsOn([4])).length, on2: S(a.facetsOn([0, 5])), onNone: Array.from(a.facetsOn([99])), active: S(a.active), x: Array.from(x), xyz: S(a.xyz) };
};
K('adapter', 'box', {}, () => adapter(base(boxMesh(10, 6, 4), boxFaces(10, 6, 4))));
K('adapter', 'cylinder', {}, () => adapter(base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3 })));
const flux = (f) => ({ node: S(f.node), elem: S(f.elem), max: f.max, maxElem: f.maxElem });
const thermalOut = (r) => ({
  kind: r.kind, transient: r.transient, summary: r.summary, T: S(r.T), flux: flux(r.flux), minT: r.minT, maxT: r.maxT, maxFlux: r.maxFlux, balance: r.balance, bcAreas: r.bcAreas, iterations: r.iterations, converged: r.residual < 1e-9,
  frames: r.frames.length, times: r.times, frame0: r.frames.length ? S(r.frames[0]) : null, frameLast: r.frames.length ? S(r.frames[r.frames.length - 1]) : null,
  ...(r.err ? { err: S(r.err), errSq: r.errSq, energy: r.energy, errorPct: r.errorPct } : {}) });
const hbox = (heat, extra = {}) => base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { kind: 'thermal', heat, ...extra });
const thermal = (name, job) => K('thermal', name, { job }, () => thermalOut(TE.solveTetThermal({ ...job })));
thermal('temperature and convection', hbox([{ type: 'temperature', faces: [5], T: 100 }, { type: 'convection', faces: [4], h: 50, Tamb: 20 }]));
thermal('flux and generation', hbox([{ type: 'temperature', faces: [0], T: 20 }, { type: 'flux', faces: [1], q: 5000 }], { gen: 1e6 }));
thermal('power', hbox([{ type: 'temperature', faces: [5], T: 20 }, { type: 'power', faces: [4], P: 3 }, { type: 'convection', faces: [2, 3], h: 10, Tamb: 25 }]));
thermal('cylinder', base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3, kind: 'thermal', heat: [{ type: 'temperature', faces: [1], T: 80 }, { type: 'convection', faces: [0, 2], h: 20, Tamb: 20 }] }));
thermal('transient', hbox([{ type: 'temperature', faces: [5], T: 100 }, { type: 'convection', faces: [4], h: 50, Tamb: 20 }], { transient: { T0: 20, t: 200, steps: 8, theta: 1 } }));
thermal('transient crank-nicolson', hbox([{ type: 'temperature', faces: [5], T: 100 }], { transient: { T0: 20, t: 100, steps: 6, theta: 0.5 } }));
thermal('env ambient', hbox([{ type: 'temperature', faces: [5], T: 100 }, { type: 'convection', faces: [4], h: 50 }], { env: ENV.newEnv('moon') }));
thermal('no faces', hbox([{ type: 'temperature', faces: [9], T: 100 }]));
thermal('no conductivity', hbox([{ type: 'temperature', faces: [5], T: 100 }], { material: { name: 'x', E: 1000, nu: 0.3, density: 1000, yield: 10 } }));
thermal('transient without cp', hbox([{ type: 'temperature', faces: [5], T: 100 }], { material: { name: 'x', E: 1000, nu: 0.3, density: 1000, yield: 10, k: 1 }, transient: { T0: 20, t: 10, steps: 2 } }));
// ---- thermal stress
const staticOut = (r) => ({ kind: r.kind, summary: r.summary, iterations: r.iterations, u: S(r.u), loadTotal: r.loadTotal, groups: { constraints: r.groups.constraints.map((x) => ({ type: x.type, nodes: S(x.nodes) })), loads: r.groups.loads.map((x) => ({ type: x.type, nodes: S(x.nodes), area: x.area ?? null, exactArea: x.exactArea ?? null })) },
  vm: S(r.vm), s1: S(r.s1), s3: S(r.s3), strain: S(r.strain), disp: S(r.disp), vmElem: S(r.vmElem), err: S(r.err), reaction: r.reaction, groupReactions: r.groupReactions, compliance: r.compliance, errorPct: r.errorPct, maxVm: r.maxVm, maxVmElem: r.maxVmElem, maxDisp: r.maxDisp,
  maxS1: r.maxS1, minS3: r.minS3, thermal: r.thermal, dT: r.dT ? S(r.dT) : null });
const fixedBox = (tl, extra = {}) => base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [] }, thermalLoad: tl, ...extra });
const tstatic = (name, job) => K('thermoStatic', name, { job }, () => staticOut(TE.solveTetThermoStatic({ ...job })));
tstatic('uniform', fixedBox({ mode: 'uniform', dT: 80 }));
tstatic('uniform with Tref and a load', fixedBox({ mode: 'uniform', dT: 30, Tref: 10 }, { bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'pressure', faces: [4], p: 5 }] } }));
tstatic('field', fixedBox({ mode: 'field', Tref: 20 }, { heat: [{ type: 'temperature', faces: [5], T: 20 }, { type: 'temperature', faces: [4], T: 120 }] }));
tstatic('transient', fixedBox({ mode: 'transient', Tref: 20, time: 60 }, { heat: [{ type: 'temperature', faces: [4], T: 120 }], transient: { T0: 20, t: 100, steps: 5, theta: 1 } }));
tstatic('transient default time', fixedBox({ mode: 'transient' }, { heat: [{ type: 'temperature', faces: [4], T: 120 }], transient: { T0: 20, t: 100, steps: 5, theta: 1 } }));
tstatic('given temperatures', fixedBox({ mode: 'field', Tref: 20 }, { temperatures: Array.from({ length: 5000 }, (_, i) => 20 + (i % 17)) }));
tstatic('no thermal load', fixedBox(undefined, { bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 100, dir: [0, 0, -1] }] } }));
tstatic('mode none', fixedBox({ mode: 'none' }, { bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 100, dir: [0, 0, -1] }] } }));
tstatic('no alpha', fixedBox({ mode: 'uniform', dT: 10 }, { material: { name: 'x', E: 1000, nu: 0.3, density: 1000, yield: 10 } }));
tstatic('transient mode without a run', fixedBox({ mode: 'transient' }, { heat: [{ type: 'temperature', faces: [4], T: 120 }] }));
tstatic('not held', fixedBox({ mode: 'uniform', dT: 10 }, { bcs: { constraints: [], loads: [] } }));
tstatic('cylinder uniform', base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3, bcs: { constraints: [{ type: 'fixed', faces: [1] }], loads: [] }, thermalLoad: { mode: 'uniform', dT: 40 } }));
// ---- buckling
const bout = (r) => ({ summary: r.summary, factors: r.factors, shapes: r.shapes.map(S), converged: r.converged, eigIterations: r.eigIterations, solves: r.solves, solveResidual: r.solveResidual < 1e-8, negative: r.negative ?? null, loadTotal: r.loadTotal,
  loadMagnitude: r.loadMagnitude, preMaxVm: r.preMaxVm, preMaxDisp: r.preMaxDisp, reaction: r.reaction, preIterations: r.preIterations, thermal: r.thermal, ...(r.errorPct !== undefined ? { err: S(r.err), errSq: r.errSq, energy: r.energy, errorPct: r.errorPct, errorParts: r.errorParts } : {}) });
const colJob = (extra = {}, bcs = null) => base(boxMesh(12, 2, 2), boxFaces(12, 2, 2), { h: 1, modes: 2, bcs: bcs || { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 100, dir: [-1, 0, 0] }] }, ...extra });
const buckle = (name, job) => K('buckling', name, { job }, () => bout(TE.solveTetBuckling({ ...job })));
buckle('column', colJob());
buckle('modes default', colJob({ modes: undefined }));
buckle('reversed load', colJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 100, dir: [1, 0, 0] }] }));
buckle('pressure cap', colJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'pressure', faces: [4], p: 20 }] }));
buckle('thermal uniform', colJob({ thermalLoad: { mode: 'uniform', dT: 30 } }, { constraints: [{ type: 'fixed', faces: [5] }, { type: 'fixed', faces: [4], axes: [0] }], loads: [{ type: 'force', faces: [4], total: 1, dir: [-1, 0, 0] }] }));
buckle('adaptive flag', colJob({ adaptive: { target: 5 } }));
buckle('no load', colJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [] }));
buckle('no alpha', colJob({ thermalLoad: { mode: 'uniform', dT: 30 }, material: { name: 'x', E: 1000, nu: 0.3, density: 1000, yield: 10 } }));
K('buckling', 'on given mesh', {}, () => { const job = colJob(), mj = TF.meshJob({ ...job }); return bout(TE.solveTetBucklingOnMesh({ ...job }, mj)); });
K('thermal', 'on given mesh', {}, () => { const job = hbox([{ type: 'temperature', faces: [5], T: 100 }]), mj = TF.meshJob({ ...job }); return thermalOut(TE.solveTetThermalOnMesh({ ...job }, mj)); });
K('heatZZ', 'direct', {}, () => {
  const job = hbox([{ type: 'temperature', faces: [5], T: 100 }, { type: 'temperature', faces: [4], T: 0 }]), mj = TF.meshJob({ ...job });
  const h = TE.heatOnTets({ ...job }, mj.model), r = TE.heatErrorZZ(mj.model, h.res.T, 51.9e-3);
  return { err: S(r.err), errSq: r.errSq, energy: r.energy, errorPct: r.errorPct, T: S(h.res.T), summary: h.summary, nfree: h.res.nfree };
});
console.log(JSON.stringify({ cases }));
