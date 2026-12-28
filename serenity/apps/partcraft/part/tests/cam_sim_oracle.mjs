// The Node oracle for cam-sim.js (PartCraft 0.17.0): bothSides (with its mesh), cornerSpeed, planRun, planLimits, cycleTime and
// the private mirrorCell, tangents, plannedMinutes, plainMinutes. The module is copied to the OS temp directory with its imports
// made absolute and the private functions exported; the JS under test is unchanged. Writes tests/data/cam_sim_oracle.json, read
// by tests/cam_sim_oracle.rs.
//   node tests/cam_sim_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_sim_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_sim_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
let src = readFileSync(new URL('cam-sim.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { mirrorCell, tangents, plannedMinutes, plainMinutes };\n';
const dir = mkdtempSync(join(tmpdir(), 'cs-'));
const file = join(dir, 'cam-sim-copy.mjs');
writeFileSync(file, src);
const S = await import('file://' + file);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : (x instanceof Float32Array || x instanceof Float64Array || x instanceof Uint8Array || x instanceof Uint32Array ? Array.from(x) : x))) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
let seed = 777;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };

// ---- grids for bothSides
const stockBox = { kind: 'box', min: [0, 0, 0], max: [20, 16, 10] }, stockCyl = { kind: 'cylinder', min: [0, 0, 0], max: [20, 16, 10], c: [10, 8], r: 8 };
const mkSim = (stock, hf, cutter) => {
  const model = { stock, box: { min: [0, 0, 0], max: [20, 16, 10] }, heightAt: hf };
  const s = new S.Sim(model, { cell: 1 });
  cutter(s);
  s.partHeights();
  return s;
};
const hfs = {
  dome: (x, y) => 2 + 5 * Math.max(0, 1 - ((x - 10) ** 2 + (y - 8) ** 2) / 64),
  step: (x, y) => (x > 6 && x < 15 && y > 4 && y < 12 ? 6 : -Infinity),
  flat: () => 3,
};
const grids = {};
const sims = {
  aDome: mkSim(stockBox, hfs.dome, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 3 + rnd() * 7; }),
  bDome: mkSim(stockBox, hfs.dome, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 2 + rnd() * 8; }),
  aStep: mkSim(stockCyl, hfs.step, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 6 + rnd() * 4; }),
  bStep: mkSim(stockCyl, hfs.step, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 3 + rnd() * 7; }),
  aFlat: mkSim(stockBox, hfs.flat, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 3 + (k % 5) * 0.001; }),
  bFlat: mkSim(stockBox, hfs.flat, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 3 + (k % 7) * 0.0005; }),
  bNone: mkSim(stockBox, () => -Infinity, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 10 - (k % 3); }),
  aNone: mkSim(stockBox, () => -Infinity, (s) => { for (let k = 0; k < s.z.length; k++) if (s.inStock[k]) s.z[k] = 10 - (k % 4); }),
};
for (const [k, s] of Object.entries(sims)) grids[k] = { nx: s.nx, ny: s.ny, x0: s.x0, y0: s.y0, cell: s.cell, top: s.top, bottom: s.bottom, tolV: s.tolV, z: Array.from(s.z), inStock: Array.from(s.inStock), hp: Array.from(s.partHeights()) };
run('grids', {}, () => grids);
const pairs = [['aDome', 'bDome'], ['aStep', 'bStep'], ['aFlat', 'bFlat'], ['aNone', 'bNone'], ['aDome', 'bNone'], ['aFlat', 'bDome']];
for (const [a, b] of pairs) for (const about of ['x', 'y']) {
  run('bothSides', { a, b, about }, () => { const r = S.bothSides(sims[a], sims[b], about); return { remaining: r.remaining, maxLeft: r.maxLeft, volume: r.volume, empty: r.empty }; });
  for (const [step, colors, scale] of [[1, false, 1], [3, true, 1], [5, true, 0.4], [20, false, 1]]) run('bothSidesMesh', { a, b, about, step, colors, scale }, () => {
    const r = S.bothSides(sims[a], sims[b], about);
    const m = r.mesh(step, { colors, scale });
    if (step === 1) return { npos: m.positions.length, nidx: m.indices.length, sumPos: Array.from(m.positions).reduce((s, v) => s + v, 0), sumIdx: Array.from(m.indices).reduce((s, v) => s + v, 0) };
    return m;
  });
}
for (const [i, j] of [[0, 0], [3, 4], [19, 15], [7, 0]]) for (const about of ['x', 'y']) run('mirrorCell', { a: 'aDome', i, j, about }, () => S.mirrorCell(sims.aDome, i, j, about));
for (const dev of [NaN, -1, -0.02, -0.0199, 0, 0.02, 0.0201, 0.1, 0.5, 1, 1.0001, 3]) for (const scale of [1, 0.5, 2]) run('colorAt', { a: 'aDome', dev, scale }, () => sims.aDome.colorAt(dev, scale));

// ---- corner speed and run planning
const dirs = [[1, 0, 0], [0, 1, 0], [-1, 0, 0], [0, 0, -1], [0.6, 0.8, 0], [Math.SQRT1_2, Math.SQRT1_2, 0], [0.99, 0.141067, 0], [0, 0.6, -0.8]];
for (const a of dirs) for (const b of dirs) for (const [accel, tol] of [[500, 0.05], [2000, 0.2]]) run('cornerSpeed', { into: a, out: b, accel, tol }, () => S.cornerSpeed(a, b, accel, tol));
for (let t = 0; t < 40; t++) {
  const n = 1 + Math.floor(rnd() * 8);
  const mv = Array.from({ length: n }, () => ({ L: 0.5 + rnd() * 60, v: 2 + rnd() * 60, into: dirs[Math.floor(rnd() * dirs.length)], out: dirs[Math.floor(rnd() * dirs.length)] }));
  const accel = [300, 1000, 5000][t % 3], tol = [0.01, 0.1, 1][(t >> 1) % 3];
  run('planRun', { mv, accel, tol }, () => S.planRun(mv, accel, tol));
}
run('planRun', { mv: [], accel: 100, tol: 1 }, () => S.planRun([], 100, 1));
for (const m of [undefined, null, {}, { accel: 100 }, { accel: 100, cornerTol: 0 }, { accel: 100, cornerTol: 0.1 }, { accel: -1, cornerTol: 1 }, { accel: '5', cornerTol: '0.5' }]) run('planLimits', { m }, () => S.planLimits(m));

// ---- tangents
const segs = [
  { k: 'feed', a: [0, 0, 0], b: [3, 4, 0] }, { k: 'rapid', a: [0, 0, 5], b: [0, 0, -5] }, { k: 'feed', a: [1, 1, 1], b: [1, 1, 1] },
  { k: 'arc', a: [10, 0, 0], b: [0, 10, 0], c: [0, 0], sw: Math.PI / 2 }, { k: 'arc', a: [10, 0, 0], b: [0, -10, -2], c: [0, 0], sw: -Math.PI / 2 }, { k: 'arc', a: [5, 0, 1], b: [-5, 0, 1], c: [0, 0], sw: Math.PI },
  { k: 'arc', a: [5, 0, 0], b: [5, 0, 0], c: [5, 0], sw: 0 }, { k: 'arc', a: [2, 0, 0], b: [0, 2, 3], c: [0, 0], sw: 1.5 },
];
for (const s of segs) { const L = Math.hypot(s.b[0] - s.a[0], s.b[1] - s.a[1], s.b[2] - s.a[2]) || 1; run('tangents', { s }, () => S.tangents(s, s.k === 'arc' ? L + 1 : L)); }

// ---- cycleTime on programs
const P = { op: { id: 'o1' }, tool: { id: 't1' } };
const rmove = (x, y, z) => ({ k: 'rapid', p: [x, y, z] }), fmove = (x, y, z, f = 600) => ({ k: 'feed', p: [x, y, z], f });
const amove = (x, y, z, cx, cy, sw, f = 400) => ({ k: 'arc', p: [x, y, z], c: [cx, cy], sw, f });
const prog = (n, op, tool, moves, extra = {}) => ({ op: { id: op }, tool: { id: tool }, moves, ...extra });
const progs = {
  simple: { paths: [prog(0, 'a', 't1', [rmove(0, 0, 10), rmove(5, 5, 10), fmove(5, 5, -1, 200), fmove(30, 5, -1), fmove(30, 30, -1), rmove(30, 30, 10)])] },
  arcs: { paths: [prog(0, 'a', 't1', [rmove(10, 0, 5), fmove(10, 0, -2, 150), amove(0, 10, -2, 0, 0, Math.PI / 2), amove(-10, 0, -2, 0, 0, Math.PI / 2), fmove(-10, 0, -3), amove(10, 0, -3, 0, 0, Math.PI * 1.9), rmove(10, 0, 5)])] },
  twoTools: { paths: [prog(0, 'a', 't1', [rmove(0, 0, 5), fmove(20, 0, -1)]), prog(0, 'b', 't2', [rmove(0, 0, 5), fmove(0, 20, -1)]), prog(0, 'c', 't2', [fmove(0, 40, -1)]), prog(0, 'a', 't1', [fmove(5, 5, -2)]), { op: { id: 'e' }, tool: { id: 't3' }, moves: [] }, { op: { id: 'x' }, moves: [rmove(1, 1, 1), fmove(9, 9, 1)] }] },
  cycles: { paths: [prog(0, 'd', 't1', [rmove(0, 0, 10), { k: 'cycle', kind: 'drill', init: 8, f: 120, dwell: 2, holes: [{ at: [5, 5], top: 0, z: -4, r: 2, q: 0, ret: 'r' }, { at: [15, 5], top: 0, z: -4, r: 2, q: 0, ret: 'init' }] }, { k: 'cycle', kind: 'peck', init: 8, f: 100, holes: [{ at: [25, 5], top: 0, z: -9, r: 2, q: 3, ret: 'r' }] }, rmove(0, 0, 10)])] },
  halts: { paths: [prog(0, 'h', 't1', [rmove(0, 0, 5), fmove(10, 0, 0), { k: 'dwell', s: 2 }, fmove(20, 0, 0), { k: 'spindle', on: false }, fmove(30, 0, 0), { k: 'probe', p: [30, 0, -5], f: 50 }, fmove(30, 10, -5), { k: 'probeset' }, fmove(0, 10, -5)])] },
  zigzag: { paths: [prog(0, 'z', 't1', [rmove(0, 0, 5), ...Array.from({ length: 30 }, (_, i) => fmove(i % 2 ? 0 : 20, i * 0.5, -1, 800))])] },
  lathe: { paths: [{ op: { id: 'l1' }, tool: { id: 'tl' }, kind: 'lathe', speeds: { css: 200, maxRpm: 3000 }, moves: [rmove(30, 0, 5), fmove(30, 0, -20, 0.2), fmove(20, 0, -20, 0.1), fmove(20, 0, -40, 0.2)] }, { op: { id: 'l2' }, tool: { id: 'tl' }, kind: 'lathe', speeds: { fixedRpm: 800, maxRpm: 3000, css: 100 }, moves: [fmove(10, 0, 0, 0.3), fmove(0, 0, -5, 0.3)] }] },
  threads: { paths: [prog(0, 'th', 't1', [rmove(0, 0, 5), { k: 'thread', p: [0, 0, -5], f: 80 }, fmove(3, 3, -5, 120), { k: 'cycle', kind: 'tap', init: 5, f: 600, pitch: 1.5, holes: [{ at: [8, 8], top: 0, z: -6, r: 2, q: 0, ret: 'r' }] }])] },
  bores: { paths: [prog(0, 'bo', 't1', [rmove(0, 0, 10), { k: 'cycle', kind: 'bore', init: 8, f: 90, out: 'stop', dwell: 1.5, holes: [{ at: [5, 5], top: 0, z: -4, r: 2, q: 0, ret: 'r' }, { at: [15, 5], top: 0, z: -4, r: 2, q: 0, ret: 'init' }] }, { k: 'cycle', kind: 'ream', init: 8, f: 70, holes: [{ at: [25, 5], top: 0, z: -9, r: 2, q: 0, ret: 'init' }, { at: [35, 5], top: 0, z: -9, r: 3, q: 0, ret: 'r' }] }, { k: 'cycle', kind: 'bore', init: 8, f: 60, out: 'feed', holes: [{ at: [45, 5], top: 0, z: -3, r: 1, q: 0, ret: 'init' }] }])] },
  empty: { paths: [] },
};
run('progs', {}, () => progs);
const machines = { plain: { rapid: 5000, toolChange: 12 }, accel: { rapid: 5000, toolChange: 12, accel: 800, cornerTol: 0.05 }, soft: { rapid: 8000, toolChange: 6, accel: 100, cornerTol: 1 }, half: { rapid: 3000, toolChange: 0, accel: 500 } };
for (const [pn, pg] of Object.entries(progs)) for (const [mn, m] of Object.entries(machines)) run('cycleTime', { pn, mn }, () => S.cycleTime(pg, { machine: m }));
// plannedMinutes / plainMinutes on the segments of single paths
for (const [pn, pg] of Object.entries(progs)) pg.paths.forEach((ph, k) => { if (!ph.moves || !ph.moves.length) return; const { segments } = S; void segments; });
const O2 = await import(new URL('cam-paths.js', appDir).href);
for (const [pn, pg] of Object.entries(progs)) pg.paths.forEach((ph, k) => {
  if (!ph.moves || !ph.moves.length) return;
  const sg = O2.segments([ph]);
  for (const [accel, tol] of [[800, 0.05], [100, 1]]) run('plannedMinutes', { pn, k, accel, tol }, () => S.plannedMinutes(ph, sg, 5000, { accel, tol }));
  sg.slice(0, 6).forEach((s, i) => run('plainMinutes', { pn, k, i }, () => S.plainMinutes(ph, s, O2.segLength(s))));
});
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
