// Node oracle for tetfea.js (0.17.0): the T10 element, the model, the solver, boundary conditions, stresses, modes.
//   node tests/tet_fea_oracle.mjs <partcraft-0.17.0>/app > tests/data/tet_fea_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const TF = await import(url('tetfea.js'));
const FE = await import(url('fea.js'));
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
const modelSummary = (job) => {
  const mj = TF.meshJob(live(job)), m = mj.model;
  const asm = TF.assemble(m, 200000, 0.3, { rho: 7.85e-9, mass: true });
  const x = Float64Array.from({ length: m.N }, (_, i) => Math.sin(i * 0.37) + 0.1 * Math.cos(i * 1.3)), y = new Float64Array(m.N), y2 = new Float64Array(m.N);
  TF.symMul(m, asm.K, x, y); TF.massMul(m, asm.M, x, y2);
  const ents = [[5, 0, 5, 0], [5, 2, 5, 1], [5, 1, m.nodeAdj[m.nodePtr[5]], 2], [m.n - 1, 2, m.nodeAdj[m.nodePtr[m.n - 1]], 0]].map(([a, i, b, j]) => TF.entry(m, a, i, b, j));
  const nes = [[7, 7], [7, m.nodeAdj[m.nodePtr[7]]], [m.n - 1, m.nodeAdj[m.nodePtr[m.n - 1] + 1]]].map(([a, b]) => TF.nodeEntry(m, a, b));
  const rho = 7.85e-9;
  return { n: m.n, N: m.N, ne: m.tets10.length / 10, corners: m.corners, perm: S(m.perm), X: S(m.X), tets10: S(m.tets10), rp: S(m.rp), col: S(m.col), nodePtr: S(m.nodePtr), nodeAdj: S(m.nodeAdj),
    btri6: S(m.btri6), bface: S(m.bface), K: S(asm.K), vol: asm.vol, M: S(asm.M), nodeVolN: S(asm.nodeVolN), Kx: { ...S(y), sum: null }, Mx: S(y2), ents, nes, summary: TF.meshSummary(mj.tm, mj.t10, m, rho),
    scatter: (() => { const K2 = new Float64Array(m.col.length), Ke = new Float64Array(900).fill(1), el = Int32Array.from(m.tets10.subarray(0, 10)); TF.scatterKe(m, K2, el, Ke); return S(K2); })() };
};
K('model', 'box', { job: boxJob() }, () => modelSummary(boxJob()));
K('model', 'cylinder', { job: base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3 }) }, () => modelSummary(base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3 })));
K('model', 'sphere', { job: base(sphMesh(4, 16, 9), sphFaces(4), { h: 3 }) }, () => modelSummary(base(sphMesh(4, 16, 9), sphFaces(4), { h: 3 })));
K('model', 'no exact surfaces', { job: boxJob({ exactSurfaces: false }) }, () => modelSummary(boxJob({ exactSurfaces: false })));

// ---- whole studies
const post = (r) => ({ vm: S(r.vm), s1: S(r.s1), s3: S(r.s3), strain: S(r.strain), disp: S(r.disp), vmElem: S(r.vmElem), err: S(r.err), sigN: S(r.sigN), epsN: S(r.epsN), reaction: r.reaction, groupReactions: r.groupReactions, compliance: r.compliance,
  errorPct: r.errorPct, errSq: r.errSq, energy: r.energy, maxVm: r.maxVm, maxVmElem: r.maxVmElem, maxDisp: r.maxDisp, maxS1: r.maxS1, minS3: r.minS3, minSafety: Number.isFinite(r.minSafety) ? r.minSafety : null });
const groups = (g) => ({ constraints: g.constraints.map((x) => ({ type: x.type, nodes: S(x.nodes) })), loads: g.loads.map((x) => ({ type: x.type, nodes: S(x.nodes), area: x.area ?? null, exactArea: x.exactArea ?? null })) });
const studyOut = (r) => (r.kind === 'modal'
  ? { kind: 'modal', summary: r.summary, freqs: r.freqs, shape0: S(r.shapes[0]), shapeLast: S(r.shapes[r.shapes.length - 1]), iterations: r.iterations, residuals: r.residuals, ...(r.errorPct !== undefined ? { errorPct: r.errorPct, errSq: r.errSq, energy: r.energy, errorParts: r.errorParts, err: S(r.err) } : {}) }
  : { kind: 'static', summary: r.summary, iterations: r.iterations, converged: r.residual < 1e-7, u: S(r.u), loadTotal: r.loadTotal, groups: groups(r.groups), ...post(r) });
const study = (name, job) => K('study', name, { job }, () => studyOut(TF.solveTetStudy(live(job))));
study('force', boxJob());
study('normal force', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 600, dir: 'normal' }] }));
study('pressure', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'pressure', faces: [3], p: 2.5 }] }));
study('gravity', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'gravity' }] }));
study('gravity dir g', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'gravity', dir: [1, 0, -1], g: 3000 }] }));
study('frictionless', boxJob({}, { constraints: [{ type: 'frictionless', faces: [5] }, { type: 'fixed', faces: [0], axes: [2] }, { type: 'frictionless', faces: [2] }], loads: [{ type: 'force', faces: [4], total: -800, dir: [1, 0, 0] }] }));
study('fixed axes', boxJob({}, { constraints: [{ type: 'fixed', faces: [5], axes: [0, 1, 2] }, { type: 'fixed', faces: [4], axes: [2] }], loads: [{ type: 'pressure', faces: [1], p: 1 }] }));
study('two loads', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 300, dir: [0, 1, 0] }, { type: 'pressure', faces: [1], p: 0.5 }, { type: 'gravity' }] }));
study('node constraint', boxJob({}, { constraints: [{ type: 'fixed', nodes: [0, 1, 2, 3, 4, 5] }], loads: [{ type: 'force', faces: [4], total: 100, dir: [0, 0, -1] }] }));
study('cylinder', base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3, bcs: { constraints: [{ type: 'fixed', faces: [1] }], loads: [{ type: 'pressure', faces: [2], p: 5 }, { type: 'force', faces: [0], total: 50, dir: 'normal' }] } }));
study('cylinder frictionless', base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3, bcs: { constraints: [{ type: 'frictionless', faces: [0] }, { type: 'fixed', faces: [1], axes: [2] }, { type: 'fixed', nodes: [0], axes: [0, 1] }], loads: [{ type: 'pressure', faces: [2], p: 5 }] } }));
study('sphere', base(sphMesh(4, 16, 9), sphFaces(4), { h: 3, bcs: { constraints: [{ type: 'fixed', nodes: [0, 1, 2, 3, 4, 5] }, { type: 'frictionless', faces: [0] }], loads: [{ type: 'gravity' }] } }));
study('aluminium tol', boxJob({ material: 'al6061', tol: 1e-6 }));
study('env moon', boxJob({ env: ENV.newEnv('moon') }, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'gravity' }] }));
study('refineCurved false, levels 1', base(cylMesh(4, 7, 20), cylFaces(4, 7), { h: 3, refineCurved: false, levels: 1, bcs: { constraints: [{ type: 'fixed', faces: [1] }], loads: [{ type: 'pressure', faces: [2], p: 5 }] } }));
study('modal', boxJob({ kind: 'modal', modes: 3 }));
study('modal adaptive flag', boxJob({ kind: 'modal', modes: 2, adaptive: { target: 5 } }));
study('modal default modes', base(boxMesh(12, 3, 2), boxFaces(12, 3, 2), { h: 1.5, kind: 'modal', bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [] } }));
// ---- the refusals
study('not held', boxJob({}, { constraints: [], loads: [{ type: 'force', faces: [4], total: 1, dir: [0, 0, 1] }] }));
study('held on one point', boxJob({}, { constraints: [{ type: 'fixed', nodes: [3] }], loads: [{ type: 'force', faces: [4], total: 1, dir: [0, 0, 1] }] }));
study('support on no face', boxJob({}, { constraints: [{ type: 'fixed', faces: [9] }], loads: [{ type: 'force', faces: [4], total: 1, dir: [0, 0, 1] }] }));
study('load on no face', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [9], total: 1, dir: [0, 0, 1] }] }));
study('load without faces', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'pressure', p: 1 }] }));
study('unknown material', boxJob({ material: 'nope' }));
study('empty mesh', base({ positions: [], indices: [], triFace: [] }, [], { bcs: { constraints: [], loads: [] } }));
study('no load (zero solution)', boxJob({}, { constraints: [{ type: 'fixed', faces: [5] }], loads: [] }));

// ---- the solver pieces on a finer mesh: AMG, IC(0), warm start, postprocess with a thermal term
const fine = () => base(boxMesh(10, 6, 4), boxFaces(10, 6, 4), { h: 1.1, bcs: { constraints: [{ type: 'fixed', faces: [5] }], loads: [{ type: 'force', faces: [4], total: 1000, dir: [0, 0, -1] }] } });
for (const prec of ['ic0', 'amg', undefined]) {
  K('pcg', String(prec), { prec }, () => {
    const job = fine(), mj = TF.meshJob(job), m = mj.model, asm = TF.assemble(m, 200000, 0.3, { rho: 7.85e-9 });
    const bc = TF.tetBoundaryConditions(m, job.bcs, { density: 7.85e-9, exactArea: job.faces.map((f) => f.area), nodeVolN: asm.nodeVolN, faces: TF.jobFaces(job) });
    const sys = TF.system(m, asm.K, bc.cons, prec === undefined ? {} : { prec });
    const sol = TF.tetPCG(m, sys, bc.f, { tol: 1e-8 });
    const warm = TF.tetPCG(m, sys, bc.f, { tol: 1e-10, x0: sol.u, maxIter: 5 });
    const r = TF.tetPostprocess(m, asm.K, sol.u, bc.f, bc.cons, { E: 200000, nu: 0.3, yieldStress: 250, groups: bc.groups.constraints });
    return { n: m.n, N: m.N, kind: sys.kind, info: sys.info.shift !== undefined ? { shift: sys.info.shift } : { levels: sys.info.levels }, alpha: sys.alpha, iterations: sol.iterations, residual: sol.residual < 1e-7, u: S(sol.u), warm: { iterations: warm.iterations, converged: warm.converged }, post: post(r), loadTotal: bc.loadTotal,
      rigid: TF.tetRigidCheck(m, bc.cons) };
  });
}
K('post', 'thermal term', {}, () => {
  const job = boxJob(), mj = TF.meshJob(job), m = mj.model, asm = TF.assemble(m, 200000, 0.3, { rho: 7.85e-9 });
  const bc = TF.tetBoundaryConditions(m, job.bcs, { density: 7.85e-9, faces: TF.jobFaces(job) });
  const sys = TF.system(m, asm.K, bc.cons, { prec: 'ic0' }), sol = TF.tetPCG(m, sys, bc.f, { tol: 1e-9 });
  const dT = Float64Array.from({ length: m.n }, (_, i) => 0.01 * m.X[3 * i] + 0.02 * m.X[3 * i + 1] + 1);
  const r = TF.tetPostprocess(m, asm.K, sol.u, bc.f, bc.cons, { E: 200000, nu: 0.3, yieldStress: 250, thermal: { alpha: 1.2e-5, dT } });
  const c = TF.combineEstimates([r, TF.tetPostprocess(m, asm.K, sol.u, bc.f, bc.cons, { E: 200000, nu: 0.3 })]);
  return { post: post(r), combined: { err: S(c.err), errSq: c.errSq, energy: c.energy, errorPct: c.errorPct, errorParts: c.errorParts } };
});
K('rigid', 'free motions', {}, () => {
  const job = boxJob(), m = TF.meshJob(job).model;
  const fixedOne = TF.tetBoundaryConditions(m, { constraints: [{ type: 'fixed', nodes: [0] }], loads: [] }, {}).cons;
  const axis = TF.tetBoundaryConditions(m, { constraints: [{ type: 'fixed', faces: [5], axes: [0] }], loads: [] }, { faces: TF.jobFaces(job) }).cons;
  return [TF.tetRigidCheck(m, fixedOne), TF.tetRigidCheck(m, axis), TF.tetRigidCheck(m, TF.tetBoundaryConditions(m, { constraints: [{ type: 'fixed', faces: [5] }], loads: [] }, { faces: TF.jobFaces(job) }).cons)];
});
K('jobFaces', 'bad surface dropped', {}, () => {
  const job = { faces: [{ type: 'sphere', surf: { type: 'sphere', c: [0, 0, 0], r: -1, range: [0, 1, 0, 1] } }, { type: 'plane', n: [0, 0, 1], o: [0, 0, 0] }, null, { type: 'sphere', surf: { type: 'sphere', c: [0, 0, 0], r: 2, range: [0, 6.283185307179586, -1.5, 1.5] } }] };
  const f = TF.jobFaces(job);
  return { n: f.length, hasSurf: f.map((x) => !!(x && x.surf)), none: TF.jobFaces({ ...job, _faces: undefined, exactSurfaces: false }).map((x) => !!(x && x.surf)) };
});
console.log(JSON.stringify({ cases }));
