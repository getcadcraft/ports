// Node oracle for thermal.js (0.16.0): the voxel hexahedron, the voxel mesh adapter, solveHeat through heatOnGrid, heat flux,
// thermal load vector, thermalMaterial; inputs good and hostile.
//   node tests/thermal_oracle.mjs /path/to/partcraft-0.16.0/app > tests/data/thermal_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const T = await import(url('thermal.js'));
const VX = await import(url('voxel.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
// long arrays are summarised: count, NaN count, sum / min / max of the finite values, first and last five, a position-weighted sum
const S = (a) => { const v = Array.from(a), f = v.filter((x) => Number.isFinite(x)); let sum = 0, w = 0; v.forEach((x, i) => { if (Number.isFinite(x)) { sum += x; w += x * ((i % 7) + 1); } });
  return { n: v.length, nan: v.length - f.length, sum, wsum: w, min: f.length ? Math.min(...f) : null, max: f.length ? Math.max(...f) : null, first: v.slice(0, 5), last: v.slice(-5) }; };
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });

// ---- the element
const cube = (h, o = [0, 0, 0]) => { const X = []; for (const [a, b, c] of [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]) X.push(o[0] + a * h, o[1] + b * h, o[2] + c * h); return X; };
const Te = [10, 20, 35, 22, 15, 28, 50, 31], dT = [1, 2, 3, 2.5, 0.5, 1.5, 4, 2], ue = Array.from({ length: 24 }, (_, i) => Math.sin(i + 1) * 1e-3);
const sig = Array.from({ length: 48 }, (_, i) => Math.cos(i * 0.7) * 10);
const Xq = [0, 0, 0, 3, 0, 0, 3, 2, 0, 0, 2, 0];
for (const type of ['h8', 'h8i']) for (const nu of [0.3, 0.0, 0.45, 0.5, NaN]) for (const X of [cube(2, [1, 2, 3]), cube(0.5), cube(0), cube(-1), Array(24).fill(NaN)]) {
  if (nu !== 0.3 && (X[0] !== 1 && X[0] !== 0 || X[3] - X[0] <= 0 || X[3] - X[0] === 0.5 && nu !== 0.5)) continue;
  const args = { type, nu, X, k: 3, rc: 7, Q: 5, Te, E: 200000, alpha: 1.2e-5, dT, ue, sig, Xq };
  const el = T.ELEMENTS[type];
  const o = {};
  const f = (n, len, fn) => { o[n] = run(() => { const out = new Float64Array(len); fn(out); return out; }); };
  f('conductivity', 64, (out) => el.conductivity(X, args.k, out));
  f('capacity_lumped', 8, (out) => el.capacity(X, args.rc, out, true));
  f('capacity', 64, (out) => el.capacity(X, args.rc, out, false));
  f('heatLoad', 8, (out) => el.heatLoad(X, args.Q, out));
  f('gradient', 3, (out) => el.gradient(X, Te, out));
  f('thermalLoad', 24, (out) => el.thermalLoad(X, args.E, nu, args.alpha, dT, out));
  f('stress', 48, (out) => el.stressPoints(X, args.E, nu, ue, out));
  f('stress_th', 48, (out) => el.stressPoints(X, args.E, nu, ue, out, { alpha: args.alpha, dT }));
  f('geometric', 64, (out) => el.geometricStiffness(X, sig, out));
  f('face_mass', 16, (out) => el.face.mass(Xq.concat([]).length === 12 ? Xq : Xq, out));
  f('face_load', 4, (out) => el.face.load(Xq, out));
  cases.push({ op: 'hex', args: J(args), out: { ok: o } });
}
for (const type of ['h8i', 'h8', 'tet10']) for (const nu of [0.3, 0, 0.49, 0.5]) K('stressCorrection', { type, nu }, () => T.stressCorrection(type, nu));

// ---- a grid
const box = (x0, y0, z0, x1, y1, z1) => {
  const positions = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const q = [[0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]];   // x-, x+, y-, y+, z-, z+
  const indices = [], triFace = [];
  q.forEach(([a, b, c, d], f) => { indices.push(a, b, c, a, c, d); triFace.push(f, f); });
  return { positions: Float64Array.from(positions), indices: Uint32Array.from(indices), triFace: Int32Array.from(triFace) };
};
const gridJson = (g) => ({ nx: g.nx, ny: g.ny, nz: g.nz, h: g.h, origin: Array.from(g.origin), solid: Array.from(g.solid), surf: g.surf ? { quads: Array.from(g.surf.quads), nodes: Array.from(g.surf.nodes), faces: g.surf.faces } : null });
const gA = VX.voxelize(box(0, 0, 0, 6, 4, 3), { h: 1 });
const gB = VX.voxelize(box(1, -2, 0.5, 5.2, 2.1, 3.3), { h: 0.7 });
const gN = VX.voxelize(box(0, 0, 0, 3, 3, 3), { h: 1, surface: false });
const GR = { A: gA, B: gB, N: gN };
const sumArr = (a) => { const v = Array.from(a); return { n: v.length, sum: v.reduce((s, x) => s + (Number.isFinite(x) ? x : 0), 0), nan: v.filter((x) => !Number.isFinite(x)).length }; };
for (const [name, g] of Object.entries(GR)) for (const type of ['h8i', 'h8']) for (const holes of [[], [5, 17]]) {
  const solid = (e) => g.solid[e] === 1 && !holes.includes(e);
  const sets = [[0], [1, 5], [2, 3, 4], [99], []];
  K('mesh', { grid: gridJson(g), type, holes, sets }, () => {
    const m = T.voxelMesh(g, { type, isSolid: holes.length ? solid : null });
    const X = new Float64Array(24);
    return { ne: m.ne, nn: m.nn, npe: m.npe, volume: m.volume, elems: S(m.elems), conn: S(m.conn), xyz: sumArr(m.xyz), active: S(m.active), facets: { npf: m.facets.npf, nodes: S(m.facets.nodes), area: S(m.facets.area) },
      on: sets.map((s) => Array.from(m.facetsOn(s))), elemX: m.ne ? Array.from(m.elemX(m.ne - 1, X)) : null, areas: sets.map((s) => T.facetsArea(m, Array.from(m.facetsOn(s)))) };
  });
}

// ---- heat jobs through heatOnGrid
const mat = (k, cp, extra = {}) => ({ E: 70000, nu: 0.33, density: 2700, yield: 200, k, cp, alpha: 23e-6, ...extra });
const areaOf = { 0: 12, 1: 12, 2: 18, 3: 18, 4: 24, 5: 24 };
const faces6 = Object.keys(areaOf).map((i) => ({ area: areaOf[i] }));
const jobs = [
  ['steady fixed + convection', { material: mat(167, 896), faces: faces6, heat: [{ type: 'temperature', faces: [0], T: 100 }, { type: 'convection', faces: [1, 2, 3], h: 25, Tamb: 20 }] }],
  ['steady fixed + flux, no area', { material: mat(50, 500), heat: [{ type: 'temperature', faces: [1], T: 20 }, { type: 'flux', faces: [0], q: 5000 }] }],
  ['steady power + convection + gen', { material: mat(0.2, 1400), faces: faces6, gen: 2e5, heat: [{ type: 'power', faces: [5], P: 3 }, { type: 'convection', faces: [0, 1, 2, 3, 4], h: 10, Tamb: 25 }] }],
  ['steady radiation + fixed', { material: mat(120, 900), faces: faces6, heat: [{ type: 'temperature', faces: [4], T: 300 }, { type: 'radiation', faces: [1, 2, 3, 5], eps: 0.8, Tamb: 20 }] }],
  ['steady radiation only + power', { material: mat(120, 900), heat: [{ type: 'power', faces: [4], P: 0.05 }, { type: 'radiation', faces: [0, 1, 2, 3, 5], eps: 0.9, Tamb: 20 }] }],
  ['steady two temperature faces', { material: mat(200, 900), heat: [{ type: 'temperature', faces: [0], T: 10 }, { type: 'temperature', faces: [0, 1], T: 30 }, { type: 'flux', faces: [5], q: 100 }] }],
  ['transient implicit', { material: mat(167, 896), faces: faces6, transient: { T0: 20, t: 200, steps: 10, theta: 1 }, heat: [{ type: 'temperature', faces: [0], T: 100 }, { type: 'convection', faces: [1, 2, 3], h: 25, Tamb: 20 }] }],
  ['transient crank-nicolson radiation', { material: mat(167, 896), faces: faces6, transient: { T0: 50, t: 100, steps: 8, theta: 0.5 }, heat: [{ type: 'flux', faces: [0], q: 20000 }, { type: 'radiation', faces: [1, 2, 3, 4, 5], eps: 0.5, Tamb: 20 }] }],
  ['transient no sink', { material: mat(167, 896), transient: { T0: 20, t: 10, steps: 5, theta: 1 }, heat: [{ type: 'power', faces: [0], P: 1 }] }],
  ['transient many steps frames cap', { material: mat(30, 800), transient: { T0: 0, t: 60, steps: 120 }, heat: [{ type: 'temperature', faces: [0], T: 80 }, { type: 'convection', faces: [1], h: 5, Tamb: 10 }] }],
  ['no sink (steady)', { material: mat(167, 896), heat: [{ type: 'flux', faces: [0], q: 1000 }] }],
  ['no faces', { material: mat(167, 896), heat: [{ type: 'temperature', faces: [77], T: 1 }] }],
  ['no faces convection', { material: mat(167, 896), heat: [{ type: 'convection', faces: [], h: 1, Tamb: 1 }] }],
  ['missing k', { material: { E: 70000, nu: 0.33, density: 2700, yield: 200 }, heat: [{ type: 'temperature', faces: [0], T: 1 }] }],
  ['missing cp transient', { material: { E: 70000, nu: 0.33, density: 2700, yield: 200, k: 10 }, transient: { T0: 0, t: 1, steps: 2 }, heat: [{ type: 'temperature', faces: [0], T: 1 }] }],
  ['hostile NaN value', { material: mat(100, 500), heat: [{ type: 'temperature', faces: [0], T: NaN }, { type: 'convection', faces: [1], h: 1, Tamb: 1 }] }],
  ['hostile unknown type', { material: mat(100, 500), heat: [{ type: 'bogus', faces: [0] }, { type: 'temperature', faces: [1], T: 5 }] }],
];
for (const [name, job] of jobs) for (const gname of ['A', 'B']) {
  if (gname === 'B' && !/fixed \+ conv|radiation|crank|many/.test(name)) continue;
  for (const elem of ['h8i', 'h8']) {
    if (elem === 'h8' && gname === 'B') continue;
    const j = { ...job, elem };
    const fs = name.includes('frames') ? null : (name === 'transient implicit' ? [0, 3, 10] : null);
    K('heat', { name, grid: gridJson(GR[gname]), job: j, frameSteps: fs, steadyOnly: false }, () => {
      const r = T.heatOnGrid(j, GR[gname], null, null, { steadyOnly: false, frameSteps: fs });
      const k = r.mat.k * 1e-3;
      return { k, T: S(r.res.T), iterations: r.res.iterations, residual: r.res.residual, converged: r.res.converged, radiation: r.res.radiation, balance: r.res.balance, frames: r.res.frames.map(S), times: r.res.times, fixedNodes: S(r.res.fixedNodes), nfree: r.res.nfree,
        bcs: r.bcs.map((b) => ({ type: b.type, facets: Array.from(b.facets), scale: b.scale, meshArea: b.meshArea, area: b.area, T: b.T, q: b.q, P: b.P, h: b.h, Tamb: b.Tamb, eps: b.eps })),
        fluxElem: S(r.flux.elem), fluxNode: S(r.flux.node), fluxMax: r.flux.max, fluxMaxElem: r.flux.maxElem, summary: r.summary };
    });
  }
}
// steady-only run of a transient job
K('heat', { name: 'steadyOnly', grid: gridJson(gA), job: { ...jobs[6][1], elem: 'h8i' }, frameSteps: null, steadyOnly: true }, () => { const j = { ...jobs[6][1], elem: 'h8i' }; const r = T.heatOnGrid(j, gA, null, null, { steadyOnly: true }); return { T: S(r.res.T), iterations: r.res.iterations, frames: r.res.frames.length }; });

// ---- thermal load vector
for (const type of ['h8i', 'h8']) for (const scaled of [false, true]) {
  const m = T.voxelMesh(gA, { type });
  const dTn = Float64Array.from({ length: m.nn }, (_, n) => (n % 7) * 3 + 0.5);
  const scale = scaled ? Float64Array.from({ length: m.ne }, (_, e) => 0.5 + (e % 3) * 0.25) : null;
  K('loadvec', { grid: gridJson(gA), type, E: 70000, nu: 0.33, alpha: 23e-6, scaled }, () => S(T.thermalLoadVector(m, { E: 70000, nu: 0.33, alpha: 23e-6 }, dTn, scale)));
}
// ---- thermalMaterial
for (const [m, o] of [[mat(10, 500), {}], [mat(10, 500), { transient: true }], [mat(10, 500), { expansion: true }], [{ ...mat(0.01, 1), alpha: 0 }, { transient: true, expansion: true }],
  [{ E: 1, nu: 0.3, density: 100, yield: 1 }, { transient: true, expansion: true }], [{ E: 1, nu: 0.3, density: 100, yield: 1, k: 3 }, { transient: true, expansion: true }], [{ E: 1, nu: 0.3, density: 100, yield: 1, k: 3, cp: 4 }, { expansion: true }], [{ E: 1, nu: 0.3, density: 100, yield: 1, cp: 4 }, { transient: true }]]) {
  K('material', { m, o }, () => { const r = T.thermalMaterial(m, o); return { k: r.k, rc: r.rc }; });
}
process.stdout.write(JSON.stringify({ cases }));
