// Oracle for flow.js (0.17.0): the lattice build, the state, the kernels (plain and eddy), boundary bookkeeping, run, scaling, fields.
//   node tests/flow_oracle.mjs <app dir> tests/data/flow_oracle.json
import { setup, withExports } from './fp19b/common.mjs';
const S0 = await setup(process.argv);
const { run, imp } = S0;
const F = await imp('flow.js');
const FX = await withExports(S0.appDir, 'flow.js', ['findDir', 'lowerBound']);
const arr = (x) => (x === null || x === undefined ? null : Array.from(x));

// ---- domains as plain data: { nx, ny, nz, kind, periodic, groups, walls: {"cell:dir": hit}, prof: {"g:x:y:z": [..]} }
const box = (nx, ny, nz, { solid = [], periodic = [false, false, false], groups = [null] } = {}) => {
  const kind = new Array(nx * ny * nz).fill(0);
  for (let k = 0; k < nz; k++) for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const c = i + nx * (j + ny * k);
    if ((solid.includes('y') && (j === 0 || j === ny - 1)) || (solid.includes('z') && (k === 0 || k === nz - 1)) || (solid.includes('x') && (i === 0 || i === nx - 1))) kind[c] = -1;
  }
  return { nx, ny, nz, kind, periodic, groups, walls: {}, prof: {} };
};
const setCells = (d, f, g) => { for (let k = 0; k < d.nz; k++) for (let j = 0; j < d.ny; j++) for (let i = 0; i < d.nx; i++) if (f(i, j, k)) d.kind[i + d.nx * (j + d.ny * k)] = g; };
const mkDom = (d) => ({
  nx: d.nx, ny: d.ny, nz: d.nz, kind: Int32Array.from(d.kind), periodic: d.periodic, groups: d.groups,
  wallGroup: Object.keys(d.walls).length || d.useWalls ? (c, i) => d.walls[c + ':' + i] ?? null : undefined,
  profile: Object.keys(d.prof).length ? (g, x, y, z) => d.prof[[g, x, y, z].join(':')] ?? null : undefined,
});
// wall hits of a sphere (centre, radius) for every fluid-cell link that ends in a solid cell (the solid being the sphere's cells)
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
      // the link x → x + c_q hits the sphere at fraction t of its length
      const p = [i + 0.5 - cx, j + 0.5 - cy, k + 0.5 - cz], v = [F.CX[q], F.CY[q], F.CZ[q]];
      const A = v[0] ** 2 + v[1] ** 2 + v[2] ** 2, B = 2 * (p[0] * v[0] + p[1] * v[1] + p[2] * v[2]), C = p[0] ** 2 + p[1] ** 2 + p[2] ** 2 - r * r;
      const disc = B * B - 4 * A * C;
      if (disc < 0) continue;
      const t = (-B - Math.sqrt(disc)) / (2 * A);
      if (!(t > 0 && t <= 1)) continue;
      const n = [p[0] + t * v[0], p[1] + t * v[1], p[2] + t * v[2]];
      const nl = Math.hypot(...n);
      d.walls[c + ':' + q] = { q: t, d: t, n: [-n[0] / nl, -n[1] / nl, -n[2] / nl] };
    }
  }
};
// a long array as its length, the number of NaN entries, sums over the others (plain, weighted by position, squares), and its ends
const digest = (a, keep = 10) => {
  if (a === null || a === undefined) return null;
  const x = Array.from(a);
  let s = 0, w = 0, q = 0, nan = 0;
  for (let i = 0; i < x.length; i++) { if (Number.isNaN(x[i])) { nan++; continue; } s += x[i]; w += x[i] * (1 + (i % 13)); q += x[i] * x[i]; }
  return { n: x.length, nan, sum: s, wsum: w, sq: q, head: x.slice(0, keep), tail: x.slice(-keep) };
};
const snap = (S) => ({
  step: S.step, ux: digest(S.ux), uy: digest(S.uy), uz: digest(S.uz), rho: digest(S.rho), src: digest(S.src), corr: digest(S.corr),
  nueff: digest(S.nueff), wallStress: digest(S.wallStress),
});
const latOut = (L) => ({
  nx: L.nx, ny: L.ny, nz: L.nz, nf: L.nf, ncell: L.ncell, cells: digest(L.cells), index: digest(L.index), nbo: digest(L.nbo), bulk: digest(L.bulk), periodic: L.periodic, groups: L.groups.length,
  links: { n: L.links.n, kind: digest(L.links.kind), cell: digest(L.links.cell), dir: digest(L.links.dir), a: digest(L.links.a), src: digest(L.links.src), g: digest(L.links.g), force: digest(L.links.force), wd: digest(L.links.wd), wn: digest(L.links.wn) },
});
const stateOut = (S) => ({
  tau: S.tau, tauMinus: S.tauMinus, wp: S.wp, wm: S.wm, magic: S.magic, step: S.step, whole: S.whole, force: arr(S.force), nut: digest(S.nut),
  bz: { k: digest(S.bz.k), cell: digest(S.bz.cell), own: digest(S.bz.own) }, prs: digest(S.prs), prsCell: digest(S.prsCell),
  lin: { k: digest(S.lin.k), cell: digest(S.lin.cell), o1: digest(S.lin.o1), o2: digest(S.lin.o2), c1: digest(S.lin.c1), c2: digest(S.lin.c2), a: digest(S.lin.a) },
  ux: digest(S.ux), rho: digest(S.rho), src: digest(S.src),
});
const GW = { type: 'wall', force: true }, GWN = { type: 'wall', force: false };
const GV = (u) => ({ type: 'velocity', u }), GP = (rho) => ({ type: 'pressure', rho }), GS = (axis) => ({ type: 'slip', axis });

// ---- the cases: [name, domain, opts]
const cases = [];
const add = (name, d, o = {}) => cases.push({ name, d, o });
{ const d = box(5, 5, 5, { solid: ['y', 'z'], periodic: [true, false, false] }); add('channel', d, { tau: 0.8, force: [1e-5, 0, 0], steps: 30 }); }
{ const d = box(6, 5, 5, { solid: ['y', 'z'], groups: [null, GV([0.02, 0, 0]), GP(1)] }); setCells(d, (i) => i === 0, 1); setCells(d, (i) => i === 5, 2); for (let k = 0; k < 5; k++) for (let j = 0; j < 5; j++) { if (j === 0 || j === 4 || k === 0 || k === 4) { d.kind[0 + 6 * (j + 5 * k)] = -1; d.kind[5 + 6 * (j + 5 * k)] = -1; } } add('duct', d, { tau: 0.7, steps: 25 }); }
{ const d = box(6, 4, 4, { groups: [null, GV([0.03, 0, 0]), GP(1.0)] }); setCells(d, (i) => i === 0, 1); setCells(d, (i) => i === 5, 2); add('offgrid', d, { tau: 0.9, steps: 20 }); }
{ const d = box(8, 6, 6, { solid: ['y', 'z'], periodic: [true, false, false] }); sphere(d, 4, 3, 3, 1.6); add('sphere', d, { tau: 0.75, force: [2e-5, 0, 0], steps: 25, uInit: [0.01, 0, 0] }); }
{ const d = box(8, 6, 6, { solid: ['y', 'z'], periodic: [true, false, false] }); sphere(d, 3.3, 2.8, 3.1, 1.2); add('sphere2', d, { tau: 0.62, force: [1e-5, 1e-6, 0], steps: 20, magic: 0.25 }); }
{ const d = box(6, 5, 4, { solid: ['z'], periodic: [true, false, false], groups: [null, null, null, GS(1)] }); setCells(d, (i, j) => j === 0 || j === 4, 3); add('slip', d, { tau: 0.8, force: [1e-5, 0, 0], steps: 20 }); }
{ const d = box(6, 5, 4, { periodic: [true, false, false], groups: [null, GW, GWN] }); setCells(d, (i, j, k) => k === 0, 1); setCells(d, (i, j, k) => k === 3, 2); setCells(d, (i, j) => j === 0 || j === 4, -1); add('wallgroups', d, { tau: 0.8, force: [1e-5, 0, 0], steps: 15 }); }
{ const d = box(7, 5, 5, { solid: ['y', 'z'], groups: [null, GV([0.02, 0, 0]), GP(1.01), GW] });
  d.useWalls = true; for (let k = 1; k < 4; k++) for (let j = 1; j < 4; j++) { d.kind[0 + 7 * (j + 5 * k)] = -1; d.walls[1 + 7 * (j + 5 * k) + ':' + 2] = { g: 1, q: 0.5 }; d.kind[6 + 7 * (j + 5 * k)] = -1; d.walls[5 + 7 * (j + 5 * k) + ':' + 1] = { g: 2, q: 0.5 }; }
  add('wallhit-groups', d, { tau: 0.8, steps: 20 }); }
{ const d = box(6, 4, 4, { solid: ['y', 'z'], groups: [null, GV([0.02, 0, 0]), GP(1)] }); setCells(d, (i, j, k) => i === 0 && j > 0 && j < 3 && k > 0 && k < 3, 1); setCells(d, (i, j, k) => i === 5 && j > 0 && j < 3 && k > 0 && k < 3, 2);
  for (let k = 1; k < 3; k++) for (let j = 1; j < 3; j++) { d.prof[`1:0:${j}:${k}`] = [0.04 * j * (3 - j) / 2, 0, 0]; d.prof[`1:-1:${j}:${k}`] = [0.04 * j * (3 - j) / 2, 0, 0]; d.prof[`1:1:${j}:${k}`] = [0.04, 0, 0]; }
  add('profile', d, { tau: 0.8, steps: 15 }); }
{ const d = box(6, 5, 5, { solid: ['y', 'z'], periodic: [true, false, false] }); add('nomassfix', d, { tau: 0.8, force: [1e-5, 0, 0], steps: 10, massFix: false }); }
{ const d = box(8, 6, 6, { solid: ['y', 'z'], periodic: [true, false, false] }); sphere(d, 4, 3, 3, 1.6); add('nomassfix-sphere', d, { tau: 0.75, force: [2e-5, 0, 0], steps: 10, massFix: false }); }
{ const d = box(8, 6, 6, { solid: ['y', 'z'], periodic: [true, false, false] }); sphere(d, 4, 3, 3, 1.6); add('eddy-sphere', d, { tau: 0.55, force: [2e-5, 0, 0], steps: 20, eddy: true, nut: 0.01, smag: 0.17, wall: true }); }
{ const d = box(6, 5, 5, { solid: ['y', 'z'], periodic: [true, false, false] }); add('eddy-channel', d, { tau: 0.52, force: [1e-5, 0, 0], steps: 20, eddy: true, nut: 0.002, smag: 0, wall: false }); }
{ const d = box(6, 5, 5, { solid: ['y', 'z'], periodic: [true, false, false] }); add('eddy-nofroce', d, { tau: 0.6, steps: 12, eddy: true, nut: 0.02, smag: 0.2, wall: true, uInit: [0.02, 0.005, -0.003] }); }

for (const { name, d, o } of cases) {
  const mk = () => { const L = F.buildLattice(mkDom(d)); if (o.massFix === false) L.massFix = false; return L; };
  { const L = mk(); const h = {}; for (const k of L.links.kind) h[k] = (h[k] || 0) + 1; console.error(name, JSON.stringify(h), 'nf', L.nf); }
  run('buildLattice', { name, d, massFix: o.massFix }, () => latOut(mk()));
  const mkS = () => {
    const L = mk();
    const S = F.makeState(L, { tau: o.tau, u0: o.uInit || [0, 0, 0], magic: o.magic ?? F.MAGIC, eddy: !!o.eddy, force: o.force || null, smagorinsky: o.smag || 0 });
    if (o.eddy) { S.nut.fill(o.nut); S.nueff = new Float64Array(S.lat.nf); if (o.wall) { S.wallSlot = new Int32Array(S.lat.nf).fill(-1); let w = 0; for (let n = 0; n < S.lat.nf; n += 3) S.wallSlot[n] = w++; S.wallStress = new Float64Array(6 * w); } }
    return S;
  };
  run('makeState', { name, o }, () => stateOut(mkS()));
  run('steps', { name, o }, () => {
    const S = mkS(); const snaps = [];
    for (let s = 0; s < o.steps; s++) { F.step(S); if (s === 0 || s === 4 || s === o.steps - 1) snaps.push(snap(S)); }
    return { snaps, stats: (() => { const b = F.boundaryStats(S); return { mass: arr(b.mass), links: arr(b.links), force: b.force }; })() };
  });
  run('slabSteps', { name, o }, () => {
    const S = mkS(); const sl = F.slabs(S, 3); const snaps = [];
    for (let s = 0; s < 4; s++) { for (const x of sl) F.stepSlab(S, x); F.endStep(S); }
    snaps.push(snap(S));
    return { slabs: sl, snaps };
  });
  run('boundaryStats', { name, o }, () => {
    const S = mkS(); for (let s = 0; s < 3; s++) F.step(S);
    const b = F.boundaryStats(S); return { mass: arr(b.mass), links: arr(b.links), force: b.force };
  });
}
// slabs of different part counts
{ const d = box(8, 6, 6, { solid: ['y', 'z'], periodic: [true, false, false] }); sphere(d, 4, 3, 3, 1.6);
  run('domain', { name: 'sphere-slabs', d }, () => null);
  for (const parts of [1, 2, 4, 7, 40]) run('slabs', { name: 'sphere-slabs', parts }, () => { const S = F.makeState(F.buildLattice(mkDom(d)), { tau: 0.8 }); return F.slabs(S, parts); }); }
// run
{ const d = box(5, 5, 6, { solid: ['y', 'z'], periodic: [true, false, false] });
  const mkS = () => F.makeState(F.buildLattice(mkDom(d)), { tau: 0.9, force: [3e-5, 0, 0] });
  run('domain', { name: 'ch', d }, () => null);
  for (const o of [{ maxSteps: 400, tol: 1e-6, every: 20 }, { maxSteps: 60, tol: 1e-12, every: 7 }, { maxSteps: 300, tol: 1e-4, every: 10, minSteps: 150 }, { maxSteps: 200, tol: 1e-5, every: 25, ramp: 40 }, { maxSteps: 100, tol: 1e-3, every: 10, stopAfter: 3 }, { maxSteps: 120, tol: 1e-2, every: 10, acceptNever: true }, { maxSteps: 5, every: 3 }, { maxSteps: 1 }]) {
    run('run', { name: 'ch', o }, () => {
      const S = mkS(); const opts = { ...o }; let n = 0;
      if (o.stopAfter) opts.onCheck = () => ++n >= o.stopAfter;
      if (o.acceptNever) opts.accept = () => false;
      const r = F.run(S, opts); return { ...r, state: snap(S) };
    });
  }
  const dv = box(6, 5, 5, { solid: ['y', 'z'], groups: [null, GV([0.03, 0, 0]), GP(1)] }); setCells(dv, (i) => i === 0, 1); setCells(dv, (i) => i === 5, 2);
  for (let k = 0; k < 5; k++) for (let j = 0; j < 5; j++) if (j === 0 || j === 4 || k === 0 || k === 4) { dv.kind[6 * (j + 5 * k)] = -1; dv.kind[5 + 6 * (j + 5 * k)] = -1; }
  run('domain', { name: 'duct-v', d: dv }, () => null);
  for (const ramp of [0, 30, 80]) run('run', { name: 'duct-v', o: { maxSteps: 150, tol: 1e-9, every: 15, ramp } }, () => { const S = F.makeState(F.buildLattice(mkDom(dv)), { tau: 0.7 }); const r = F.run(S, { maxSteps: 150, tol: 1e-9, every: 15, ramp }); return { ...r, state: snap(S) }; });
  // a run that blows up: a force far too large at tau near 0.5
  run('run', { name: 'ch', o: { blow: true } }, () => { const S = F.makeState(F.buildLattice(mkDom(d)), { tau: 0.5001, force: [5, 0, 0] }); const r = F.run(S, { maxSteps: 400, every: 20 }); return { ...r, state: { step: S.step } }; });
}
// errors
{ const d = box(3, 3, 3, {}); d.kind.fill(-1); run('buildLattice', { name: 'nofluid', d }, () => latOut(F.buildLattice(mkDom(d)))); }
{ const d = box(4, 3, 3, { solid: ['y', 'z'], groups: [null] }); setCells(d, (i, j, k) => i === 0, 5); run('buildLattice', { name: 'nogroup', d }, () => latOut(F.buildLattice(mkDom(d)))); }
{ const d = box(4, 3, 3, { solid: ['y', 'z'], groups: [null, null] }); setCells(d, (i, j, k) => i === 0, 1); run('buildLattice', { name: 'nullgroup', d }, () => latOut(F.buildLattice(mkDom(d)))); }
for (const tau of [0.5, 0.4, NaN, 0.5000001]) run('makeState', { name: 'tau', d: box(3, 3, 3), o: { tau } }, () => stateOut(F.makeState(F.buildLattice(mkDom(box(3, 3, 3))), { tau })));
// scaling
for (const o of [{ dx: 1e-3, U: 1, nu: 1.5e-5 }, { dx: 1e-3, U: 1, nu: 1e-6 }, { dx: 2e-3, U: 0.05, nu: 1.5e-5, Lc: 80, Dc: 12 }, { dx: 1e-4, U: 5, nu: 1.5e-5, turbulent: true }, { dx: 1e-2, U: 30, nu: 1e-6, turbulent: true }, { dx: 1e-3, U: 10, nu: 1.5e-5, internal: false }, { dx: 5e-4, U: 0.2, nu: 1e-3, uMax: 0.1, nuMax: 0.2, drho: 0.01 }, { dx: 1e-3, U: 100, nu: 1e-7 }, { dx: 1e-3, U: 1e-6, nu: 1.5e-5 }, { dx: 1e-3, U: 1, nu: 1.5e-5, Lc: 5, Dc: 50 }, { dx: 3e-2, U: 3, nu: 1e-6, turbulent: true, internal: false }, { dx: 1e-3, U: 0, nu: 1e-5 }])
  run('scaling', o, () => F.scaling(o));
// fluids
for (const T of [200, 250, 273.15, 293.15, 300, 400, 1000]) run('sutherlandAir', { T }, () => F.sutherlandAir(T));
run('fluids', {}, () => F.FLUIDS.map((f) => ({ id: f.id, name: f.name, density: f.density, viscosity: f.viscosity })));
for (const id of ['air', 'water', 'oil', '']) run('fluidById', { id }, () => { const f = F.fluidById(id); return f ? { id: f.id, density: f.density, viscosity: f.viscosity } : null; });
for (const [x, y, z] of [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 0, 1], [-1, 0, 0], [1, 1, 1], [0, 0, -1], [2, 0, 0], [1, -1, 0], [0, 1, -1]]) run('findDir', { x, y, z }, () => FX.findDir(x, y, z));
for (const [arr2, v] of [[[], 0], [[1, 2, 3], 0], [[1, 2, 3], 2], [[1, 2, 2, 2, 5], 2], [[1, 2, 2, 2, 5], 3], [[1, 2, 2, 2, 5], 9], [[1, 2, 2, 2, 5], -4], [[0, 4, 8, 8, 9, 20, 21], 8]]) run('lowerBound', { arr: arr2, v }, () => FX.lowerBound(Int32Array.from(arr2), v));
// fields
{
  const nx = 6, ny = 5, nz = 4, n = nx * ny * nz;
  const mask = new Uint8Array(n).fill(1), vx = new Float64Array(n), vy = new Float64Array(n), vz = new Float64Array(n);
  for (let k = 0; k < nz; k++) for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const e = i + nx * (j + ny * k);
    vx[e] = 1 + 0.2 * j - 0.1 * k; vy[e] = 0.15 * Math.sin(i * 0.7 + k); vz[e] = 0.05 * (i - 2) * 0.1;
    if (i === 0 || j === 0 || j === ny - 1 || k === 0 || k === nz - 1) mask[e] = 0;
  }
  mask[3 + nx * (2 + ny * 2)] = 0;
  const Fd = { nx, ny, nz, h: 0.5, origin: [-1, 2, 0.5], mask: Array.from(mask), vx: Array.from(vx), vy: Array.from(vy), vz: Array.from(vz) };
  run('fieldDef', { F: Fd }, () => null);
  const mkF = () => ({ ...Fd, origin: Fd.origin, mask: Uint8Array.from(Fd.mask), vx: Float64Array.from(Fd.vx), vy: Float64Array.from(Fd.vy), vz: Float64Array.from(Fd.vz) });
  const pts = [[2.5, 2.5, 2], [1.5, 1.5, 1.5], [0.2, 0.3, 0.1], [5.9, 4.9, 3.9], [-1, 2, 0], [3.5, 2.5, 2.5], [6.5, 2, 2], [2.01, 2.99, 1.2], [0, 0, 0], [3.5, 2.7, 2.2], [4.4, 3.3, 1.7]];
  for (const [x, y, z] of pts) { run('sampleVelocity', { x, y, z }, () => { const out = [9, 9, 9]; const w = F.sampleVelocity(mkF(), x, y, z, out); return { w, out }; }); run('isFluidAt', { x, y, z }, () => F.isFluidAt(mkF(), x, y, z)); }
  const seeds = [[0.5, 4, 1.5], [0.2, 4.2, 1.8], [1.5, 4.5, 2], [0.1, 3.5, 1.1], [-3, 0, 0], [1, 4.5, 2.3]];
  for (const o of [{}, { ds: 0.2 }, { ds: 0.4, maxSteps: 5 }, { both: true }, { both: true, ds: 0.3, maxSteps: 40 }, { ds: 1.5 }]) run('streamlines', { seeds, o }, () => F.streamlines(mkF(), seeds, o).map((s) => ({ points: arr(s.points), speed: arr(s.speed) })));
  run('streamlines', { seeds: [[0.5, 4, 1.5]], o: { zero: true } }, () => { const G = mkF(); G.vx.fill(0); G.vy.fill(0); G.vz.fill(0); return F.streamlines(G, [[0.5, 4, 1.5]], {}).map((s) => ({ points: arr(s.points), speed: arr(s.speed) })); });
  const vals = Array.from(vx);
  for (const [axis, at] of [[0, 1], [1, 4], [2, 1.2], [0, -5], [2, 100], [1, 3.01], [0, 0.6]]) run('slice', { axis, at }, () => { const r = F.slice(mkF(), Float64Array.from(vals), axis, at); return { ...r, values: arr(r.values) }; });
}
S0.save();
