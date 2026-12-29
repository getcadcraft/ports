// Node oracle for the heights way of floor-falls.js (BimCraft 0.17.0): node tests/fp20b3_falls_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean, recorder } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const F = await load(APP, 'floor-falls.js', { exports: ['heightsBuild', 'locateZ', 'heightsMesh', 'heightsAt', 'refIndex'] });
const cases = []; const add = recorder(cases);
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const OUT = sq(0, 0, 3000, 2000), OUTCW = sq(0, 0, 3000, 2000).reverse(), L = [[0, 0], [4000, 0], [4000, 1500], [1500, 1500], [1500, 3000], [0, 3000]], HOLE = sq(1200, 700, 500, 500);
const summ = (a) => ({ n: a.length, sum: a.flat(3).reduce((s, v) => s + (typeof v === 'number' ? v : 0), 0), first: a[0], last: a[a.length - 1] });
const buildOut = (B) => ({ P: summ(B.P), z: B.z, ref: Array.from({ length: B.P.length }, (_, i) => B.ref[i] ?? null), tris: summ(B.M.tris), ox: B.ox, oy: B.oy, ridges: B.ridges, ids: Object.fromEntries(B.ids), nTris: B.M.tris.length, rim: B.M.rim().length });
const clip = (o, n) => JSON.parse(JSON.stringify(o));
const H = (o) => ({ mode: 'heights', ...o });
const FALLS = [
  H({ edge: 40, corners: [40, 60, 40, 60], points: [{ p: [1500, 1000], h: 30 }], lines: [] }),
  H({ edge: 40, corners: [null, null, null, null], points: [{ p: [800, 600], h: 25 }, { p: [2200, 1400], h: 70 }], lines: [{ a: 'p0', b: 'p1' }] }),
  H({ edge: 30, corners: [30, 80, 80, 30], points: [], lines: [{ a: 'c0', b: 'c2' }] }),
  H({ edge: 35, corners: [35, 35, 90, 90], points: [{ p: [1500, 1000], h: 50 }], lines: [{ a: 'c1', b: 'p0' }, { a: 'p0', b: 'c3' }] }),
  H({ edge: 40, corners: [40, 40, 40, 40], points: [], lines: [], slope: { edge: 0, fall: 0.02 } }),
];
// checkHeights
const hostile = [
  null, {}, { mode: 'drains' }, H({}), H({ least: 3 }), H({ limit: 5000 }), H({ least: 'x' }), H({ edge: 10 }), H({ edge: 3000 }), H({ edge: 'q', least: 50 }),
  H({ points: [{ p: [10, 10], h: 5 }] }), H({ points: [{ p: [10, 10] }] }), H({ points: [{ p: [10], h: 50 }] }), H({ points: [null] }), H({ points: 'x' }), H({ points: [{ p: [5000, 5000], h: 50 }] }),
  H({ points: [{ p: [1000, 1000], h: 50 }, { p: [1010, 1010], h: 60 }] }), H({ points: [{ p: [10, 10], h: 50 }] }), H({ points: new Array(61).fill(0).map((_, i) => ({ p: [100 + i * 10, 100], h: 50 })) }),
  H({ corners: [40, 3, 40, 40] }), H({ corners: [40, 'a', 40, 40] }), H({ corners: [40, 3000, 40, 40] }), H({ corners: [40, null] }), H({ corners: [50, 60, 70, 80, 90, 100] }),
  H({ lines: [{ a: 'c0', b: 'c0' }] }), H({ lines: [{ a: 'c0', b: 'c9' }] }), H({ lines: [{ a: 'c0', b: 'q' }] }), H({ lines: [{ a: 'c0', b: 'p0' }] }), H({ lines: [{ a: 'c0', b: 'c1' }, { a: 'c1', b: 'c0' }] }),
  H({ lines: [{ a: 'c0', b: 'c2' }, { a: 'c1', b: 'c3' }] }), H({ lines: [{ a: 'c0', b: 'c2' }, { a: 'c0', b: 'c3' }] }), H({ lines: [{ a: 'c0', b: 'c1' }, null] }), H({ lines: new Array(81).fill({ a: 'c0', b: 'c1' }) }),
  H({ slope: { edge: 1, fall: 0.05 } }), H({ slope: { edge: 9, fall: 0.05 } }), H({ slope: { edge: 1, fall: -1 } }), H({ slope: { edge: 1.5, fall: 0.05 } }), H({ fall: 0.05, grid: 99, least: 25, limit: 150 }),
  ...FALLS,
];
for (const f of hostile) for (const [o, h] of [[OUT, []], [OUT, [HOLE]], [OUTCW, []], [L, []], [null, []]]) add('checkHeights', [f, o, h], (a, b, c) => F.checkHeights(a, b, c));
for (const f of [H({ edge: 5, least: 0 }), H({ edge: -30, points: [{ p: [100, 100], h: -20 }], corners: [-10, 0, 5, null] }), H({ edge: 500, corners: [400, 450, 300, 100] }), H({ edge: 600 })]) for (const r of [{ lo: -50, hi: 500 }, { lo: 0, hi: 100 }, { lo: -100, hi: 1000 }]) add('checkHeights', [f, OUT, [], r], (a, b, c, d) => F.checkHeights(a, b, c, d));
// edge slope
for (const [o, e, high, fall, opt] of [[OUT, 0, 80, 0.02, {}], [OUT, 1, 100, 0.01, {}], [OUT, 2, 60, 0.1, {}], [OUT, 3, 100, 0.05, { least: 10 }], [OUT, 0, 150, 0.02, {}], [OUT, 0, 150, 0.02, { limit: 200 }], [OUT, 0, 10, 0.02, {}], [OUT, 0, 80, 0.5, {}], [OUT, 0, 80, 0.001, {}], [OUT, 9, 80, 0.02, {}], [OUTCW, 0, 80, 0.02, {}], [L, 0, 90, 0.04, {}], [L, 2, 90, 0.04, {}], [L, 4, 90, 0.05, {}], [[[0, 0]], 0, 80, 0.02, {}], [null, 0, 80, 0.02, {}], [OUT, 0, NaN, 0.02, {}], [[[0, 0], [0.5, 0], [1, 1]], 0, 80, 0.02, {}], [L, 3, 2100, 0.02, { limit: 3000 }]]) {
  add('edgeSlopeCorners', [o, e, high, fall, opt], (a, b, c, d, f) => F.edgeSlopeCorners(a, b, c, d, f));
}
for (const [o, h, e, fall] of [[OUT, [], 0, 0.02], [OUT, [HOLE], 2, 0.02], [OUT, [sq(0, 0, 3000, 2000)], 0, 0.02], [L, [], 0, 0.03], [L, [], 4, 0.03], [L, [sq(500, 500, 500, 500)], 1, 0.03], [OUTCW, [], 3, 0.02], [OUT, [], 9, 0.02], [[[0, 0], [0.4, 0], [1, 1]], [], 0, 0.02], [OUT, [sq(-100, -100, 5000, 4000)], 0, 0.02]]) add('edgeSlopeArrow', [o, h, e, fall], (a, b, c, d) => F.edgeSlopeArrow(a, b, c, d));
for (const [s, n] of [[{ edge: 1, fall: 0.05 }, 4], [{ edge: 4, fall: 0.05 }, 4], [{ edge: 0, fall: 0 }, 4], [{ edge: -1, fall: 1 }, 4], [{ edge: 1.2, fall: 1 }, 4], [null, 4], [{ edge: '1', fall: 1 }, 4]]) add('cleanSlope', [s, n], (a, b) => F.cleanSlope(a, b));
// the mesh
for (const [oi, o, h] of [['sq', OUT, []], ['sq', OUT, [HOLE]], ['cw', OUTCW, []], ['L', L, []], ['L', L, [sq(300, 300, 400, 400)]]]) for (const fi of [0, 1, 2, 3, 4]) {
  const f = JSON.parse(JSON.stringify(FALLS[fi])); const chk = F.checkHeights(f, o, h); if (!chk.clean) continue;
  const cl = chk.clean;
  add('heightsBuild', [cl, o, h], (c, oo, hh) => buildOut(F.heightsBuild(oo, hh, c)));
  add('heightsMesh', [cl, o, h], (c, oo, hh) => { const m = F.heightsMesh(oo, hh, c); return { top: { points: summ(m.top.points), tris: summ(m.top.tris) }, closed: { points: summ(m.closed.points), tris: summ(m.closed.tris) }, stats: m.stats, ridges: m.ridges, arrows: m.arrows }; });
  for (const p of [[100, 100], [1500, 1000], [2900, 1900], [1300, 800], [-50, -50], [3500, 1000], [800, 600], [2200, 1400]]) add('heightsAt', [cl, p, o, h], (c, q, oo, hh) => F.heightsAt(c, q, oo, hh));
  for (const p of [[100, 100], [1500, 1000], [5, 5]]) add('surfaceZ', [cl, p, o, h], (c, q, oo, hh) => F.surfaceZ(F.heightsBuild(oo, hh, c), q));
}
for (const r of ['p0', 'c12', 'x', 'p', 'c', 'c-1', 'p1.5', 5, null]) add('refIndex', [r], (x) => F.refIndex(x));
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));
