// Node oracle for voxel.js, env/env.js, materials.js (readMaterial), thermal.js solveThermalStudy and the stepAt / stressSteps pair (0.17.0).
//   node tests/voxel_env_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/voxel_env_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const VX = await import(url('voxel.js'));
const EV = await import(url('env/env.js'));
const MT = await import(url('materials.js'));
const TH = await import(url('thermal.js'));
const BK = await import(url('buckling.js'));
const HI = await import(url('thermal-history.js'));
const FEA = await import(url('fea.js'));
const TW = await import(url('thermal-worker.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const S = (a) => { const v = Array.from(a), f = v.filter((x) => Number.isFinite(x)); let sum = 0, w = 0; v.forEach((x, i) => { if (Number.isFinite(x)) { sum += x; w += x * ((i % 7) + 1); } });
  return { n: v.length, nan: v.length - f.length, sum, wsum: w, min: f.length ? Math.min(...f) : null, max: f.length ? Math.max(...f) : null, first: v.slice(0, 5), last: v.slice(-5) }; };

// ---------------------------------------------------------------- meshes (positions, indices, triFace)
const mk = (positions, quads, faceOf = (f) => f) => {
  const indices = [], triFace = [];
  quads.forEach((q, f) => { for (let k = 1; k + 1 < q.length; k++) { indices.push(q[0], q[k], q[k + 1]); triFace.push(faceOf(f)); } });
  return { positions, indices, triFace };
};
const box = (x0, y0, z0, x1, y1, z1) => mk([x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1],
  [[0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]]);
// an L-shaped prism: outline (0,0)(6,0)(6,2)(2,2)(2,5)(0,5), z 0..3
const lshape = () => {
  const o = [[0, 0], [6, 0], [6, 2], [2, 2], [2, 5], [0, 5]], P = [];
  for (const z of [0, 3]) for (const [x, y] of o) P.push(x, y, z);
  const q = [];
  for (let i = 0; i < 6; i++) q.push([i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i]);   // sides (outward for a counter-clockwise outline)
  q.push([0, 3, 2, 1], [0, 5, 4, 3]);   // bottom (two rectangles A (0,0)-(6,2) and B (0,2)-(2,5)) facing -z
  q.push([6, 7, 8, 9], [6, 9, 10, 11]);   // top facing +z
  return mk(P, q);
};
const cylinder = (r, h, n) => {
  const P = [], q = [];
  for (const z of [0, h]) for (let i = 0; i < n; i++) P.push(r * Math.cos(2 * Math.PI * i / n), r * Math.sin(2 * Math.PI * i / n), z);
  for (let i = 0; i < n; i++) q.push([i, (i + 1) % n, n + (i + 1) % n, n + i]);
  const bot = [], top = []; for (let i = n - 1; i >= 0; i--) bot.push(i); for (let i = 0; i < n; i++) top.push(n + i);
  q.push(bot, top);
  return mk(P, q, (f) => (f < n ? 0 : f - n + 1));
};
const f32 = (m) => ({ positions: Array.from(Float32Array.from(m.positions)), indices: m.indices, triFace: m.triFace });
const noFace = (m) => ({ positions: m.positions, indices: m.indices });
const dropFace = (m, f) => { const indices = [], triFace = []; m.triFace.forEach((t, i) => { if (t !== f) { indices.push(...m.indices.slice(i * 3, i * 3 + 3)); triFace.push(t); } }); return { positions: m.positions, indices, triFace }; };
const flip = (m) => ({ ...m, indices: m.indices.map((v, i) => m.indices[i - (i % 3) + [0, 2, 1][i % 3]]) });
const shift = (m, d) => ({ ...m, positions: m.positions.map((v, i) => v + d[i % 3]) });
const MESH = {
  box: box(0, 0, 0, 6, 4, 3), boxOff: box(1, -2, 0.5, 5.2, 2.1, 3.3), l: lshape(), cyl: cylinder(2.5, 4, 16), boxF32: f32(box(0.1, 0.2, 0.3, 4.7, 3.3, 2.9)),
  boxNoFace: noFace(box(0, 0, 0, 3, 3, 3)), boxOpen: dropFace(box(0, 0, 0, 4, 4, 4), 5), boxFlip: flip(box(0, 0, 0, 3, 2, 2)), lShift: shift(lshape(), [0.31, -0.17, 0.05]),
  empty: { positions: [], indices: [], triFace: [] }, nan: { positions: [0, 0, 0, 1, NaN, 0, 1, 1, 1], indices: [0, 1, 2], triFace: [0] },
};
const gridSum = (v) => {
  const g = v, o = { nx: g.nx, ny: g.ny, nz: g.nz, h: g.h, origin: g.origin, count: g.count, oddRows: g.oddRows, solid: S(g.solid) };
  if (g.surf) {
    const s = g.surf, flat = [], lens = [];
    s.faces.forEach((f) => { lens.push(f.length); flat.push(...f); });
    o.surf = { quads: S(s.quads), qdir: S(s.qdir), nodes: S(s.nodes), faceLens: S(lens), faces: S(flat), normals: S(s.normals.flat(2)), dist: S(s.dist), nIndex: s.index.size };
  }
  return o;
};
const vox = (name, h, opts = {}) => K('voxelize', { mesh: MESH[name], h, ...opts }, () => gridSum(VX.voxelize(MESH[name], { h, ...(opts.bbox ? { bbox: opts.bbox } : {}), ...(opts.surface === false ? { surface: false } : {}) })));
for (const h of [1, 0.7, 0.5]) for (const n of ['box', 'boxOff', 'l', 'cyl', 'lShift']) vox(n, h);
for (const n of ['boxF32', 'boxNoFace', 'boxOpen', 'boxFlip']) { vox(n, 1); vox(n, 0.6); }
vox('empty', 1); vox('nan', 1);
for (const h of [0, -1, NaN, undefined]) K('voxelize', { mesh: MESH.box, h: h === undefined ? 'undef' : h }, () => VX.voxelize(MESH.box, { h }));
vox('box', 1, { surface: false }); vox('l', 0.5, { surface: false });
vox('box', 1, { bbox: { min: [-1, -1, -1], max: [8, 6, 5] } });
vox('cyl', 0.8, { bbox: { min: [-3, -3, -1], max: [3, 3, 5] } });
K('voxelize', { mesh: MESH.box, h: 1e-3, note: 'too many' }, () => VX.voxelize(MESH.box, { h: 1e-3 }));

// ---- helpers on a grid
const bboxes = [[{ min: [0, 0, 0], max: [6, 4, 3] }, 1], [{ min: [0, 0, 0], max: [6, 4, 3] }, 0.7], [{ min: [-5.5, 2, 0.1], max: [100, 40, 9] }, 2.5], [{ min: [0, 0, 0], max: [1e-9, 1, 1] }, 0.1]];
for (const [bb, h] of bboxes) { K('gridDims', { bb, h }, () => VX.gridDims(bb, h)); for (const vol of [0, 72, 1234.5]) K('estimate', { vol, bb, h }, () => VX.estimate(vol, bb, h)); K('boxGrid', { bb, h }, () => gridSum(VX.boxGrid(bb, h))); }
for (const n of ['box', 'l', 'cyl', 'empty']) K('meshBBox', { mesh: MESH[n] }, () => VX.meshBBox(MESH[n]));
const gl = VX.voxelize(MESH.l, { h: 0.5 }), gb = VX.voxelize(MESH.box, { h: 1 }), gc = VX.voxelize(MESH.cyl, { h: 0.8 }), gbox = VX.boxGrid({ min: [0, 0, 0], max: [4, 3, 2] }, 1);
const G = { l: [gl, MESH.l], box: [gb, MESH.box], cyl: [gc, MESH.cyl] };
for (const [name, [g, m]] of Object.entries(G)) {
  K('nodeXYZ', { name, mesh: m, h: g.h }, () => [0, 1, 7, 33, (g.nx + 1) * (g.ny + 1) * (g.nz + 1) - 1].map((n) => VX.nodeXYZ(g, n)));
  K('elemCentre', { name, mesh: m, h: g.h }, () => [0, 1, 5, g.nx * g.ny * g.nz - 1].map((e) => VX.elemCentre(g, e)));
  K('cornerOffsets', { name, mesh: m, h: g.h }, () => VX.cornerOffsets(g));
  K('activeNodes', { name, mesh: m, h: g.h }, () => S(VX.activeNodes(g)));
  K('exposedQuads', { name, mesh: m, h: g.h }, () => { const r = VX.exposedQuads(g); return { quads: S(r.quads), qdir: S(r.qdir) }; });
}
const fnSum = (r) => ({ nodes: S(r.nodes), weight: S(r.weight), normal: S(r.normal), normals: S(r.normals.flat(2)), nNormals: r.normals.map((x) => x.length), area: r.area, quadArea: r.quadArea });
for (const [name, [g, m]] of Object.entries(G)) {
  const nfaces = Math.max(...m.triFace) + 1;
  const sets = [[0], [1], [0, 1], [nfaces - 1], [2, 3], [], [99], [-1]];
  for (const set of sets) K('faceNodes', { name, mesh: m, h: g.h, set, surfaceOnly: true }, () => fnSum(VX.faceNodes(g, m, set)));
  for (const set of sets.slice(0, 5)) K('elementsNear', { name, mesh: m, h: g.h, set, dist: 0.9 }, () => S(VX.elementsNearFaces(g, m, set, 0.9)));
  K('elementsNear', { name, mesh: m, h: g.h, set: [0, 1], dist: 0.2 }, () => S(VX.elementsNearFaces(g, m, [0, 1], 0.2)));
}
// a box design space: faceNodes inside the grid (surfaceOnly false), faces of a mesh that sits inside it
const inner = box(1, 0.5, 0.5, 3, 2.5, 1.5);
for (const set of [[0], [1], [4], [0, 1, 2], [5], [9]]) K('faceNodes', { name: 'boxGrid', bb: { min: [0, 0, 0], max: [4, 3, 2] }, h: 1, set, surfaceOnly: false, inner }, () => fnSum(VX.faceNodes(gbox, inner, set, { surfaceOnly: false })));
for (const set of [[0, 1], [4]]) K('faceNodes', { name: 'box', mesh: MESH.box, h: 1, set, surfaceOnly: false }, () => fnSum(VX.faceNodes(gb, MESH.box, set, { surfaceOnly: false })));
K('nearestFaces', { mesh: MESH.box }, () => { const r = VX.nearestFaces(MESH.box, [[0, 0, 0], [3, 2, 1.5], [6.4, 2, 1], [-0.0005, 2, 1], [3, 2, 3.2], [100, 0, 0]], 1, 1); return { faces: r.faces, normals: r.normals, dist: Array.from(r.dist) }; });

// ---------------------------------------------------------------- env/env.js
for (const p of ['earth', 'moon', 'mars', 'orbit', 'custom', 'pluto', '', 'x'.repeat(50)]) K('newEnv', { p }, () => EV.newEnv(p));
const raws = [undefined, null, 5, 'earth', [], {}, { preset: 'moon' }, { preset: 'moon', g: 9.8 }, { preset: 'mars', g: 3.71, pressure: 636, temperature: -63 }, { preset: 'custom', g: 2 },
  { preset: 'nope' }, { preset: 5 }, { g: -1 }, { g: 1001 }, { g: '9' }, { g: NaN }, { pressure: 2e9 }, { temperature: -300 }, { temperature: 1e4 + 1 }, { temperature: 1e4, g: 1000, pressure: 1e9 }, { preset: 'orbit', temperature: 20 },
  { preset: 'earth', g: 9.80665 }, { v: 7, preset: 'earth', extra: 1 }, { pressure: null }, { preset: null }];
raws.forEach((raw, i) => K('readEnv', { raw: raw === undefined ? { __undefined: true } : raw, i }, () => EV.readEnv(raw)));
const envs = [EV.newEnv('earth'), EV.newEnv('moon'), EV.newEnv('mars'), EV.newEnv('orbit'), { v: 1, preset: 'custom', g: 1 / 3, pressure: 12345.678912345, temperature: -271.15 }, { v: 1, preset: 'custom', g: 1e-7, pressure: 1e9, temperature: 1e4 }];
for (const env of envs) {
  K('envKey', { env }, () => EV.envKey(env)); K('envUnits', { env }, () => ({ gravityMM: EV.gravityMM(env), pressureMPa: EV.pressureMPa(env), gauge: EV.gaugeMPa(env, 0.5), gauge2: EV.gaugeMPa(env, 0), weight: EV.weightN(env, 12.5) }));
  K('describeEnv', { env }, () => EV.describeEnv(env));
}
K('envKey', { env: null }, () => EV.envKey(null)); K('envKey', { env: { g: 1 } }, () => EV.envKey({ g: 1 })); K('describeEnv', { env: null }, () => EV.describeEnv(null));
const pctx = [{}, { gravityLoads: 2, absolutePressure: 1 }, { gravityLoads: 0, absolutePressure: 0, material: { name: 'ABS', maxService: 80 } }, { material: { maxService: 10 } }, { material: { name: 'Cu', maxService: 'x' } }, { gravityLoads: 1, material: null }];
for (const env of [...envs, { v: 1, preset: 'earth', g: 9.8, pressure: 101325, temperature: 80 }, { v: 1, preset: 'moon', g: 0, pressure: 0, temperature: -200 }, { v: 1, preset: 'mars', g: 3.7, pressure: 0, temperature: 30 }, null])
  for (const ctx of pctx) K('envProblems', { env, ctx }, () => EV.envProblems(env, ctx));
const jobs = [
  { x: 1 }, { env: null, x: 1 }, { env: EV.newEnv('moon'), bcs: { loads: [{ type: 'gravity', dir: [0, 0, -1] }, { type: 'gravity', dir: [0, 0, -1], g: 5 }, { type: 'gravity', g: null }, { type: 'pressure', p: 0.5, absolute: true, faces: [1] }, { type: 'pressure', p: 0.5, faces: [1] }, { type: 'force', f: 3 }] },
    heat: [{ type: 'convection', h: 5 }, { type: 'convection', h: 5, Tamb: 0 }, { type: 'radiation', eps: 0.9, Tamb: null }, { type: 'temperature', T: 1 }, { type: 'flux', q: 2, Tamb: undefined }], thermalLoad: { mode: 'transient' } },
  { env: EV.newEnv('orbit'), thermalLoad: { mode: 'field', Tref: 5 }, heat: 'no' }, { env: EV.newEnv('mars'), bcs: { loads: 'x' }, thermalLoad: null }, { env: EV.newEnv('earth'), envApplied: 'stale', heat: [{ type: 'convection' }] },
  { env: { v: 1, preset: 'custom', g: 3.5, pressure: 1e5, temperature: 33 }, bcs: { loads: [{ type: 'pressure', p: 1, absolute: true }] } }, { env: { g: 1 } }, { env: { g: 'x', pressure: 1, temperature: 1 } }, { env: EV.newEnv('mars'), thermalLoad: 7 },
];
jobs.forEach((job, i) => {
  K('applyEnv', { job, i }, () => EV.applyEnv(job));
  K('applyEnvTwice', { job, i }, () => { const a = EV.applyEnv(job); return EV.applyEnv(a); });
});

// ---------------------------------------------------------------- materials.js
const mats = ['steel', 'ss304', 'al6061', 'ti64', 'abs', 'pla', 'nylon', 'gold', '', null, 5, [], {}, { E: 1e5 }, { E: 1e5, nu: 0.3 }, { E: 1e5, nu: 0.3, density: 5000 }, { E: 1e5, nu: 0.3, density: 5000, yield: 100 },
  { E: 1e5, nu: 0.3, density: 5000, yield: 100, name: 'x'.repeat(80) }, { E: 1e5, nu: 0.3, density: 5000, yield: 100, name: 5 }, { E: 0, nu: 0.3, density: 5000, yield: 100 }, { E: 3e6, nu: 0.3, density: 5000, yield: 100 }, { E: 1e5, nu: 0.5, density: 5000, yield: 100 },
  { E: 1e5, nu: 0.3, density: 0.5, yield: 100 }, { E: 1e5, nu: 0.3, density: 5000, yield: 0 }, { E: 1e5, nu: 0.3, density: 5000, yield: 100, k: 0 }, { E: 1e5, nu: 0.3, density: 5000, yield: 100, k: 20, cp: 0 }, { E: 1e5, nu: 0.3, density: 5000, yield: 100, k: 20, cp: 400, alpha: 1 },
  { E: 1e5, nu: 0.3, density: 5000, yield: 100, k: null, cp: null, alpha: null }, { E: 1e5, nu: 0.3, density: 5000, yield: 100, k: 20, cp: 400, alpha: 12e-6 }, { E: '1e5', nu: 0.3, density: 5000, yield: 100 },
  { id: 'steel', E: 200000, nu: 0.26, density: 7850, yield: 250 }, { id: 'steel', E: 200000, nu: 0.26, density: 7850, yield: 250, k: 40 }, { id: 'steel', E: 200001, nu: 0.26, density: 7850, yield: 250 }, { id: 'pla', E: 3600, nu: 0.36, density: 1240, yield: 60, cp: 9, alpha: 1e-5 }, { id: 'steel', name: 'mine', E: 200000, nu: 0.26, density: 7850, yield: 250, k: null }];
mats.forEach((m, i) => K('readMaterial', { m: m === undefined ? 'undef' : m, i }, () => MT.readMaterial(m)));
K('readMaterial', { m: 'undef' }, () => MT.readMaterial(undefined));
K('materialConsts', {}, () => ({ ids: MT.MATERIALS.map((m) => [m.id, m.E, m.nu, m.density, m.yield, m.k, m.cp, m.alpha]), t: MT.tonnesPerMm3(7850), g: MT.G_MM, byId: MT.materialById('abs').id, none: MT.materialById('x') }));

// ---------------------------------------------------------------- stepAt / stressSteps
const trs = [{ T0: 20, t: 100, steps: 50 }, { T0: 20, t: 7, steps: 3 }, { T0: 0, t: 1, steps: 1000 }, { T0: 0, t: 10, steps: 0 }, { T0: 0, t: 0, steps: 5 }];
for (const tr of trs) for (const time of [undefined, 0, 33, 99.9, 1e9, -5, NaN, 0.01]) K('stepAt', { tr, time: time === undefined ? 'undef' : time }, () => BK.stepAt(tr, time));
for (const tr of trs.slice(0, 3)) for (const tl of [{}, { at: 'worst' }, { at: 'time', time: 12 }, { at: 'time' }, { solves: 5 }, { solves: 1 }, { solves: 0 }, { solves: 100 }, { solves: 21.6 }, { solves: -3 }, { solves: 'x' }, { at: 'other', solves: 3 }, { solves: 51 }, { solves: 2 }])
  K('stressSteps', { tr, tl }, () => HI.stressSteps(tr, tl));

// ---------------------------------------------------------------- solveThermalStudy
const mat = (k, cp) => ({ E: 70000, nu: 0.33, density: 2700, yield: 200, k, cp, alpha: 23e-6 });
const faces6 = [12, 12, 18, 18, 24, 24].map((area) => ({ area }));
const studies = [
  ['steady box', { mesh: MESH.box, h: 1, material: mat(167, 896), faces: faces6, heat: [{ type: 'temperature', faces: [0], T: 100 }, { type: 'convection', faces: [1, 2, 3], h: 25, Tamb: 20 }] }],
  ['steady box h0.7 flux', { mesh: MESH.boxOff, h: 0.7, material: 'al6061', heat: [{ type: 'temperature', faces: [1], T: 20 }, { type: 'flux', faces: [0], q: 5000 }], gen: 1e5 }],
  ['moon env convection', { mesh: MESH.box, h: 1, material: mat(50, 500), env: EV.newEnv('moon'), heat: [{ type: 'temperature', faces: [0], T: 100 }, { type: 'convection', faces: [1, 2], h: 10 }] }],
  ['radiation env', { mesh: MESH.box, h: 1, material: mat(120, 900), env: { v: 1, preset: 'custom', g: 9.8, pressure: 0, temperature: 40 }, heat: [{ type: 'temperature', faces: [4], T: 300 }, { type: 'radiation', faces: [1, 2, 3, 5], eps: 0.8 }] }],
  ['transient L', { mesh: MESH.l, h: 0.75, material: mat(167, 896), transient: { T0: 20, t: 100, steps: 8, theta: 1 }, heat: [{ type: 'temperature', faces: [0], T: 100 }, { type: 'convection', faces: [1, 2, 3], h: 25, Tamb: 20 }] }],
  ['transient cylinder CN', { mesh: MESH.cyl, h: 1, material: 'steel', elem: 'h8', transient: { T0: 10, t: 60, steps: 6, theta: 0.5 }, heat: [{ type: 'flux', faces: [1], q: 20000 }, { type: 'convection', faces: [0], h: 5, Tamb: 10 }] }],
  ['no elements', { mesh: MESH.empty, h: 1, material: mat(167, 896), heat: [] }],
  ['one element', { mesh: MESH.box, h: 100, material: mat(167, 896), heat: [{ type: 'temperature', faces: [0], T: 1 }] }],
  ['h zero', { mesh: MESH.box, h: 0, material: mat(167, 896), heat: [] }],
  ['material missing', { mesh: MESH.box, h: 1, heat: [{ type: 'temperature', faces: [0], T: 1 }] }],
  ['material unknown', { mesh: MESH.box, h: 1, material: 'unobtainium', heat: [{ type: 'temperature', faces: [0], T: 1 }] }],
  ['material no k', { mesh: MESH.box, h: 1, material: { E: 1e5, nu: 0.3, density: 5000, yield: 100 }, heat: [{ type: 'temperature', faces: [0], T: 1 }] }],
  ['no sink', { mesh: MESH.box, h: 1, material: mat(167, 896), heat: [{ type: 'flux', faces: [0], q: 1000 }] }],
  ['no faces', { mesh: MESH.box, h: 1, material: mat(167, 896), heat: [{ type: 'temperature', faces: [77], T: 1 }] }],
  ['bad env', { mesh: MESH.box, h: 1, material: mat(167, 896), env: { g: 1 }, heat: [] }],
];
for (const [name, job] of studies) K('study', { name, job }, () => {
  const r = TH.solveThermalStudy(job);
  return { kind: r.kind, transient: r.transient, summary: r.summary, material: { id: r.material.id, E: r.material.E, k: r.material.k, cp: r.material.cp, alpha: r.material.alpha, density: r.material.density }, T: S(r.T), fluxElem: S(r.flux.elem), fluxNode: S(r.flux.node), fluxMax: r.flux.max,
    minT: r.minT, maxT: r.maxT, maxFlux: r.maxFlux, balance: r.balance, bcAreas: r.bcAreas, iterations: r.iterations, residual: r.residual, radiation: r.radiation, frames: r.frames.map(S), times: r.times, gridCount: r.grid.count, active: S(r.model.active) };
});

// ---------------------------------------------------------------- fea.js refineMesh / sampleField, thermal-worker.js thermalSolve
const meshSum = (m) => ({ positions: S(m.positions), indices: S(m.indices), triFace: S(m.triFace), nTri: m.indices.length / 3 });
for (const n of ['box', 'boxOff', 'l', 'cyl', 'boxNoFace', 'boxF32']) for (const lim of [100, 3, 1.5, 0.9, 0.5]) K('refineMesh', { mesh: MESH[n], lim, name: n }, () => meshSum(FEA.refineMesh(MESH[n], lim)));
K('refineMesh', { mesh: MESH.box, lim: 0.05, name: 'box', maxTris: 3000 }, () => meshSum(FEA.refineMesh(MESH.box, 0.05, 3000)));
K('refineMesh', { mesh: MESH.box, lim: 0, name: 'box', maxTris: 500 }, () => meshSum(FEA.refineMesh(MESH.box, 0, 500)));
K('refineMesh', { mesh: MESH.empty, lim: 1, name: 'empty' }, () => meshSum(FEA.refineMesh(MESH.empty, 1)));
const stJob = studies[0][1], stR = TH.solveThermalStudy(stJob), stL = TH.solveThermalStudy(studies[4][1]);
const pts = [[0, 0, 0], [3, 2, 1.5], [6, 4, 3], [5.9, 3.9, 2.9], [-0.4, 2, 1], [7.5, 2, 1], [3, 5.5, 1], [3, 2, -2], [100, 100, 100], [NaN, 0, 0], [1.25, 0.75, 2.5], [0.001, 0.001, 0.001]];
for (const [nm, R, job] of [['box', stR, studies[0][1]], ['l', stL, studies[4][1]]]) {
  const qn = Float64Array.from(R.flux.node, (v) => (Number.isFinite(v) ? v * 1e6 : 0));
  K('sampleField', { job, pts, name: nm }, () => ({ one: pts.map((p) => Array.from(FEA.sampleField(R.model, R.T, 1, p))), three: pts.map((p) => Array.from(FEA.sampleField(R.model, qn, 3, p))) }));
}
const pcb = { mesh: MESH.box, lim: 1 };
for (const [name, job] of [studies[0], studies[1], studies[2], studies[3], studies[4], studies[5], studies[6]]) K('thermalSolve', { name, job }, () => {
  const r = TW.thermalSolve({ ...job, h: job.h });
  const p = r.plotMesh;
  return { kind: r.kind, transient: r.transient, summary: r.summary, minT: r.minT, maxT: r.maxT, maxFlux: r.maxFlux, balance: r.balance, bcAreas: r.bcAreas, iterations: r.iterations, residual: r.residual, radiation: r.radiation, times: r.times,
    T: S(r.vertex.T), q: S(r.vertex.q), qv: S(r.vertex.qv), frames: r.frames.map(S), plot: meshSum(p) };
});
process.stdout.write(JSON.stringify({ cases }));
