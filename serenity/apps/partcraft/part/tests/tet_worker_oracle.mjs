// Node oracle for tet-worker.js (0.17.0): the plot mesh of a T10 model, the vertex values of a result, the mode shapes, adaptiveApplies, and the load-case jobs.
//   node tests/tet_worker_oracle.mjs <partcraft-0.17.0>/app > tests/data/tet_worker_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const TF = await import(url('tetfea.js'));
const FE = await import(url('fea.js'));
const WK = await import(url('tet-worker.js'));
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

// ---- pure functions
K('pure', 'rules', {}, () => ({
  rule64: S(TF.RULE64.flat()), n64: TF.RULE64.length, rule3: S(TF.tetRule([[-0.5773502691896257, 1], [0.5773502691896257, 1]]).flat()), gp4: TF.GP4,
  sh4: TF.SH4.map((s) => ({ N: s.N, dN: s.dN.flat() })), shape: [[0, 0, 0], [0.3, 0.2, 0.1], [1, 0, 0], [0.25, 0.25, 0.25]].map(([x, y, z]) => { const s = TF.t10Shape(x, y, z); return { N: s.N, dN: s.dN.flat() }; }),
  t6: [[0, 0], [0.5, 0.25], [1, 0], [0.2, 0.7]].map(([a, b]) => TF.t6(a, b)), tri6: TF.TRI6,
  principal: [[1, 2, 3, 0, 0, 0], [10, -5, 2, 3, 1, -2], [4, 4, 4, 0, 0, 0], [0, 0, 0, 5, 0, 0], [1, 1, 1, 1e-20, 0, 0], [3, 1, 2, 0.5, 0.25, 0.125]].map((s) => TF.principal(s)),
  eqStrain: [[1e-3, 0, 0, 0, 0, 0], [1e-3, -3e-4, -3e-4, 2e-4, 1e-4, 5e-5], [0, 0, 0, 0, 0, 0]].map((e) => TF.eqStrain(e)),
}));
const tetEl = (curve) => {
  const c = [[0, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 4]];
  const ed = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];
  const X = c.map((p) => [...p]);
  ed.forEach(([i, j], k) => { const m = c[i].map((v, a) => (v + c[j][a]) / 2); if (curve) m[a0(k)] += curve; X.push(m); });
  return Float64Array.from(X.flat());
};
const a0 = (k) => k % 3;
for (const [name, curve] of [['straight', 0], ['curved', 0.12]]) {
  K('element', name, { curve }, () => {
    const X = tetEl(curve), el = Int32Array.from({ length: 10 }, (_, i) => i), D = FE.elasticD(0.3), Ke = new Float64Array(900), Me = new Float64Array(100), Ni = new Float64Array(10);
    const vol = TF.t10Stiffness(X, el, 200000, D, Ke);
    TF.t10Mass(X, el, 7.85e-9, Me, Ni);
    const g = new Float64Array(30), det = TF.jac(X, el, TF.SH4[1].dN, g);
    const ue = Float64Array.from({ length: 30 }, (_, i) => 1e-3 * Math.sin(i * 0.7 + 0.3)), sig = new Float64Array(6), eps = new Float64Array(6), sig2 = new Float64Array(6), eps2 = new Float64Array(6);
    TF.gpStress(X, el, 2, ue, 200000, D, sig, eps, g);
    TF.gpStress(X, el, 2, ue, 200000, D, sig2, eps2, g, { alpha: 1.2e-5, dT: Float64Array.from({ length: 10 }, (_, i) => 5 + i) });
    return { vol, Ke: S(Ke), Ke00: Ke[0], Ke31: Ke[3 * 30 + 1], Me: S(Me), Ni: Array.from(Ni), det, g: Array.from(g), sig: Array.from(sig), eps: Array.from(eps), sigT: Array.from(sig2), epsT: Array.from(eps2) };
  });
}
K('element', 'inverted', {}, () => { const X = tetEl(0); X[3] = -5; return TF.t10Stiffness(X, Int32Array.from({ length: 10 }, (_, i) => i), 1, FE.elasticD(0.3), new Float64Array(900)); });
K('rcm', 'path and star', {}, () => {
  const adjOf = (n, edges) => { const s = Array.from({ length: n }, (_, i) => new Set([i])); edges.forEach(([a, b]) => { s[a].add(b); s[b].add(a); }); const ptr = [0], adj = []; s.forEach((x) => { const u = [...x].sort((a, b) => a - b); adj.push(...u); ptr.push(adj.length); }); return { ptr: Int32Array.from(ptr), adj: Int32Array.from(adj) }; };
  const a = adjOf(8, [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 6], [6, 7]]), b = adjOf(9, [[0, 1], [0, 2], [0, 3], [0, 4], [5, 6], [6, 7]]), c = adjOf(3, []);
  return [TF.rcm(8, a.ptr, a.adj), TF.rcm(9, b.ptr, b.adj), TF.rcm(3, c.ptr, c.adj)].map((p) => Array.from(p));
});

// ---- the model of a meshed job
const base = (mesh, faces, extra = {}) => ({ mesh, faces, h: 2.5, material: 'steel', ...extra });
const boxJob = (extra = {}, bcs = null) => base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { bcs: bcs || { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 1000, dir: [0, 0, -1] }] }, ...extra });
const live = (job) => ({ ...job });

cases.length = 0;   // (the head above is shared with tet_fea_oracle.mjs)
const ctx = () => ({ progress() {}, transfer() {} });
const pmS = (p) => ({ positions: S(p.positions), indices: S(p.indices), triFace: S(p.triFace), lines: S(p.lines) });
const vert = (v) => { const o = {}; for (const k of Object.keys(v)) o[k] = S(v[k]); return o; };
const yes = (job) => ({ ...job });
// the plot mesh of a model
K('plotMesh', 'box', { job: boxJob() }, () => { const m = TF.meshJob(boxJob()).model, pm = WK.tetPlotMesh(m); return { ...pmS(pm), node: S(pm.node), btri: m.btri6.length / 6 }; });
K('plotMesh', 'fine box', { job: boxJob({ h: 1.6 }) }, () => { const m = TF.meshJob(boxJob({ h: 1.6 })).model, pm = WK.tetPlotMesh(m); return { ...pmS(pm), node: S(pm.node), btri: m.btri6.length / 6 }; });
// a whole tetSolve per kind: vertex values, shapes, frames and the plot mesh through the real worker op
const solveOut = (r) => (r.caseResults ? { kind: r.kind, cases: r.caseResults.map(solveOut) } : { kind: r.kind, mesher: r.mesher, vertex: r.vertex ? vert(r.vertex) : null, plotMesh: pmS(r.plotMesh), shapes: r.shapes ? r.shapes.map(S) : null, frames: r.frames ? r.frames.map(S) : null,
  freqs: r.freqs || null, factors: r.factors || null, maxVm: r.maxVm || null, maxDisp: r.maxDisp || null, minT: r.minT || null, maxT: r.maxT || null, maxFlux: r.maxFlux ?? null, errorPct: r.errorPct ?? null,
  adaptive: r.adaptive ?? null, loadAreas: r.loadAreas || null, elements: r.elements ? { centre: S(r.elements.centre), size: S(r.elements.size), vm: S(r.elements.vm) } : null, thermal: r.thermal || null, bcAreas: r.bcAreas || null, times: r.times || null });
const ts = (name, job) => K('tetSolve', name, { job }, () => solveOut(WK.tetSolve(job, ctx())));
ts('static', boxJob());
ts('static with elements', boxJob({ elements: true }));
ts('static thermal load', boxJob({ thermalLoad: { mode: 'uniform', dT: 40 } }));
ts('modal', base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { kind: 'modal', modes: 3, bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [] } }));
ts('thermal steady', base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { kind: 'thermal', heat: [{ type: 'temperature', faces: [5], T: 100 }, { type: 'temperature', faces: [4], T: 0 }] }));
ts('thermal transient', base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { kind: 'thermal', transient: { T0: 20, t: 50, steps: 5, theta: 1 }, heat: [{ type: 'temperature', faces: [4], T: 100 }] }));
ts('buckling', base(boxMesh(12, 2, 2), boxFaces(12, 2, 2), { h: 1, kind: 'buckling', modes: 2, bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 100, dir: [-1, 0, 0] }] } }));
ts('load cases', boxJob({ kind: 'static', loadSets: [{ loads: [{ type: 'force', faces: [4], total: 1000, dir: [0, 0, -1] }] }, { loads: [{ type: 'force', faces: [4], total: 500, dir: [0, 1, 0] }] }] }));
// which jobs are refined
const ap = (name, job) => K('adaptiveApplies', name, { job }, () => WK.adaptiveApplies(job));
ap('no adaptive', { kind: 'static' }); ap('static', { kind: 'static', adaptive: {} }); ap('static thermal none', { kind: 'static', adaptive: { target: 5 }, thermalLoad: { mode: 'none' } });
ap('static thermal uniform', { kind: 'static', adaptive: {}, thermalLoad: { mode: 'uniform' } }); ap('static thermalLoad no mode', { kind: 'static', adaptive: {}, thermalLoad: {} });
ap('buckling', { kind: 'buckling', adaptive: {} }); ap('buckling thermal', { kind: 'buckling', adaptive: {}, thermalLoad: { mode: 'transient' } }); ap('modal', { kind: 'modal', adaptive: {}, thermalLoad: { mode: 'uniform' } });
ap('thermal steady', { kind: 'thermal', adaptive: {} }); ap('thermal transient', { kind: 'thermal', adaptive: {}, transient: { t: 1 } }); ap('other', { kind: 'heat', adaptive: {} }); ap('adaptive 0', { kind: 'static', adaptive: 0 });
console.log(JSON.stringify({ cases }));
