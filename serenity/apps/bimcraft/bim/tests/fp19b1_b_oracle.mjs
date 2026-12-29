// Node oracle for mass-cage.js (BimCraft 0.17.0). Writes data/fp19b1_b_oracle.json (long arrays are summarised the same way the Rust test does):
//   node tests/fp19b1_b_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const C = await import(pathToFileURL(path.join(APP, 'mass-cage.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const r6 = (x) => (typeof x === 'number' ? Math.round(x * 1e6) / 1e6 : x);
// a summary of a mesh or cage: counts, sums of the coordinates and of the (weighted) indices, first and last point and face
const sumOf = (m) => m == null ? null : ({ nv: m.v.length, nf: m.f.length, sv: [0, 1, 2].map((k) => m.v.reduce((s, p) => s + p[k], 0)), si: m.f.reduce((s, f, i) => s + f.reduce((t, x, j) => t + x * (j + 1) * (i % 7 + 1), 0), 0), v0: m.v[0] ?? null, v1: m.v[m.v.length - 1] ?? null, f0: m.f[0] ?? null, f1: m.f[m.f.length - 1] ?? null, nc: (m.crease || []).length, nk: (m.corner || []).length, lv: m.level ?? null, gr: m.grounded ?? null });
const cases = [];
const run = (fn, args, f) => { let out; try { out = { ok: clean(f(...args)) }; } catch (e) { out = { throws: e.key ? String(e.key) : 'TypeError' }; } cases.push({ fn, args: clean(args), out }); };
const box = (x0, y0, z0, x1, y1, z1) => { const v = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]]; return { v, f: [[3, 2, 1, 0], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]], crease: [], corner: [], level: 0, grounded: false }; };
const withL = (c, level, crease = [], corner = []) => ({ ...c, level, crease, corner });
const B1 = box(0, 0, 0, 6000, 4000, 3000), B2 = box(-2000, -1000, 0, 500, 500, 9000);
const SPLIT = { v: B1.v.concat([[3000, 0, 0], [3000, 4000, 0], [3000, 0, 3000], [3000, 4000, 3000]]), f: [[3, 9, 8, 0], [9, 2, 1, 8], [4, 5, 10, 11].reverse().reverse(), [0, 8, 10, 4], [8, 1, 5, 10], [3, 0, 4, 7], [9, 3, 7, 11], [2, 9, 11, 6], [1, 2, 6, 5], [11, 10, 5, 6].reverse().reverse(), [7, 4, 10, 11].reverse().reverse()], crease: [], corner: [], level: 0, grounded: false };
const OPEN = { ...B1, f: B1.f.slice(0, 5) }, FLIP = { ...B1, f: B1.f.map((f, i) => (i === 2 ? f.slice().reverse() : f)) };
const THIN = box(0, 0, 0, 5, 5, 5), NANV = { ...B1, v: B1.v.map((p, i) => (i === 3 ? [NaN, 0, 0] : p)) }, DUP = { ...B1, f: B1.f.map((f, i) => (i === 0 ? [3, 3, 1, 0] : f)) };
// the bow-tie: a cage that crosses itself
const BENT = { v: [[0, 0, 0], [4000, 0, 0], [4000, 4000, 800], [0, 4000, 0], [0, 0, 3000], [4000, 0, 3000], [4000, 4000, 3000], [0, 4000, 3000]], f: B1.f, crease: [], corner: [], level: 0, grounded: false };
const CAGES = { B1, B2, SPLIT, OPEN, FLIP, THIN, NANV, DUP, BENT, B1c: withL(B1, 2, [[0, 1], [1, 2], [4, 5]], [0, 6]), B1c3: withL(B2, 3, [[0, 1]], []), B1l1: withL(B1, 1), B1x: withL(B1, 1, [[0, 1], [1, 2], [2, 3], [3, 0]], [4]) };
for (const [n, c] of Object.entries(CAGES)) {
  const tag = (s) => s + ':' + n;
  run('closedProblem', [c], C.closedProblem);
  run('areaVector', [c.v.slice(0, 4)], C.areaVector);
  run('isFlat', [c.v.slice(0, 4)], (p) => C.isFlat(p));
  run('trisOf', [c], (m) => { const t = C.trisOf(m); return { n: t.length, s: t.flat(2).reduce((a, b) => a + b, 0), t0: t[0] ?? null, t1: t[t.length - 1] ?? null }; });
  run('flatFaces', [c], (m) => { const t = C.flatFaces(m); return { n: t.length, s: t.flat(2).reduce((a, b) => a + b, 0), len: t.map((x) => x.length) }; });
  run('volumeOf', [c], (m) => C.volumeOf(C.trisOf(m)));
  for (const z of [0, 1500, 2999, 3000, 3001, 9000]) run('sliceAt', [c, z], (m, zz) => { const s = C.sliceAt(m, zz); return { area: s.area, loops: s.loops }; });
  run('limitOfCage', [c], (m) => sumOf(C.limitOfCage(m)));
  run('limitFaceCount', [c], (m) => C.limitFaceCount(m));
  run('measureCage', [c, 3200], (m, h) => C.measureCage(m, h));
  run('measureCage', [c, 1000], (m, h) => C.measureCage(m, h));
  run('zRange', [c], C.zRange);
  run('checkCage', [c], (m) => { C.checkCage(m); return true; });
  run('crossesItself', [c], C.crossesItself);
  run('cageJSON', [c], C.cageJSON);
  run('joinFaces', [c], (m) => sumOf(C.joinFaces(m)));
}
run('joinFaces', [SPLIT], (m) => sumOf(C.joinFaces(m)));
for (const P of [[], [[0, 0]], [[0, 0], [10, 0], [10, 10]], [[0, 0], [10, 0], [10, 10], [0, 10]], [[0, 0], [10, 0], [10, 10], [0, 10]].reverse()]) run('ringArea2', [P], C.ringArea2);
for (const P of [[[0, 0], [5, 0], [10, 0], [10, 10], [10, 10.01], [0, 10]], [[0, 0], [0, 0], [1, 1]], []]) run('straight', [P], C.straight);
run('isFlat', [[[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0.4]]], (p) => C.isFlat(p)); run('isFlat', [[[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0.6]]], (p) => C.isFlat(p));
run('isFlat', [[[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 4]], 5], C.isFlat);
// readCage: hostile
const RC = [null, {}, { v: [], f: [] }, B1, withL(B1, 9), withL(B1, -4), withL(B1, 1.5), { ...B1, level: 'two' }, { ...B1, level: '2' }, { ...B1, grounded: 'x' }, { ...B1, crease: [[0, '1'], ['a', 2], [1.5, 2]], corner: ['4', 2.5, null] },
  { ...B1, crease: [null] }, { ...B1, crease: 'ab' }, { ...B1, corner: 7 }, { ...B1, f: B1.f.map((f) => f.map(String)) }, { ...B1, f: B1.f.map((f, i) => (i === 1 ? [4, 5, 6, 99] : f)) }, { ...B1, f: B1.f.map((f, i) => (i === 1 ? [4, 5, 6, -1] : f)) },
  { ...B1, f: B1.f.map((f, i) => (i === 1 ? [4, 5, 6, 7.5] : f)) }, OPEN, FLIP, DUP, { ...B1, v: B1.v.map((p, i) => (i === 3 ? ['x', 0, 0] : p)) }, { ...B1, v: B1.v.map((p, i) => (i ? p : [0, 0])) }, { ...B1, v: B1.v.map((p, i) => (i ? p : ['0', '0', '5'])) }, { ...B1, v: 'x' }, { ...B1, v: B1.v.map((p, i) => (i ? p : [[0], [0], [0]])) }, { ...B1, f: [] },
  { ...B1, level: 3, v: B1.v, f: B1.f }];
for (const raw of RC) run('readCage', [raw], (r) => { const c = C.readCage(r); return c ? { ...sumOf(c), crease: c.crease, corner: c.corner } : null; });
// cageOfSolid
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const SOL = [
  { pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(0, 0, 8000, 5000).reverse(), z0: 100, h: 3000 }, { pts: sq(0, 0, 8000, 5000), h: 3000 }, { pts: sq(0, 0, 8000, 5000), z0: 0, h: 0 }, { pts: [[0, 0], [10, 0]], h: 100 },
  { pts: [[0, 0], [8000, 0], [8000, 3000], [3000, 3000], [3000, 8000], [0, 8000]], z0: 0, h: 6000 },
  { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(8000, 0, 4000, 5000), z0: 0, h: 6000 }] },
  { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(2000, 1000, 3000, 2000), z0: 3000, h: 3000 }] },
  { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(2000, 1000, 3000, 2000), z0: 500, h: 1000 }] },
  { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(4000, 2500, 8000, 5000), z0: 0, h: 5000 }] },
  { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(0, 0, 8000, 5000), z0: 3000, h: 3000 }, { pts: sq(20000, 0, 2000, 2000), z0: 0, h: 3000 }] },
  { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(1000, 1000, 2000, 2000), z0: 0, h: 2000 }, { pts: sq(5000, 1000, 2000, 2000), z0: 1000, h: 1500 }] },
  { bodies: [] }, { bodies: [{ pts: sq(0, 0, 8000, 5000), z0: 0, h: 3000 }, { pts: sq(8000, 0, 3000, 5000), z0: 0, h: 3000 }] }, { cage: B1 }, { cage: withL(B2, 2, [[0, 1]], [3]) },
];
for (const s of SOL) run('cageOfSolid', [s], (x) => { const c = C.cageOfSolid(x); return { ...sumOf(c), crease: c.crease, corner: c.corner }; });
// planCells
run('planCells', [[sq(0, 0, 8000, 5000), sq(8000, 0, 4000, 5000)]], () => 0);
fs.writeFileSync(path.join(OUT, 'fp19b1_b_oracle.json'), JSON.stringify({ cases: cases.filter((c) => c.fn !== 'planCells') }));
