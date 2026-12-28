// The Node oracle for the pure helpers of sheet-check.js and sheet-flat.js (mergeLines, arcPoints) of PartCraft 0.17.0.
// Writes tests/data/sheet_check_oracle.json for tests/sheet_check_oracle.rs.
//   node tests/asm_sheet_check_oracle.mjs <0.17.0 app dir> tests/data/sheet_check_oracle.json
import { setup, withExports } from './fp19b/common.mjs';
const { run, save, imp, appDir } = await setup(process.argv);
const C = await withExports(appDir, 'sheet-check.js', ['segDist', 'segSegDist', 'holeDistance', 'panelsOf', 'pieceById', 'foldedAt', 'featureSpot', 'wallClashes', 'wideAt', 'up4', 'failWhy']);
const F = await imp('sheet-flat.js');
let seed = 4242; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
for (const x of [0.12345, 1, 2.00001, 3.00009, -0.5, 1e-7, 7.123456789]) run('up4', { x }, () => C.up4(x));
for (let i = 0; i < 40; i++) { const p = [rnd() * 20, rnd() * 20], a = [rnd() * 20, rnd() * 20], b = i % 7 ? [rnd() * 20, rnd() * 20] : a; run('segDist', { p, a, b }, () => C.segDist(p, a, b)); }
for (let i = 0; i < 60; i++) { const [a, b, c, d] = Array.from({ length: 4 }, () => [rnd() * 10, rnd() * 10]); run('segSegDist', { a, b, c, d }, () => C.segSegDist(a, b, c, d)); }
for (const loop of [[[0, 0], [10, 0], [10, 4], [0, 4]], [[0, 0], [10, 0], [12, 8], [0, 3]], [[0, 0], [3, 5], [6, 0]], [[0, 0], [1, 1], [2, 0], [1, -1]]]) run('wideAt', { loop }, () => C.wideAt(loop));
// arcPoints / mergeLines
const segsets = {
  collinear: [{ type: 'line', a: [0, 0], b: [5, 0] }, { type: 'line', a: [5, 0], b: [10, 0] }],
  corner: [{ type: 'line', a: [0, 0], b: [5, 0] }, { type: 'line', a: [5, 0], b: [5, 5] }],
  chain3: [{ type: 'line', a: [0, 0], b: [5, 0] }, { type: 'line', a: [10, 0], b: [5, 0] }, { type: 'line', a: [10, 0], b: [20, 0] }],
  tee: [{ type: 'line', a: [0, 0], b: [5, 0] }, { type: 'line', a: [5, 0], b: [10, 0] }, { type: 'line', a: [5, 0], b: [5, 5] }],
  withArc: [{ type: 'line', a: [0, 0], b: [10, 0] }, { type: 'arc', c: [10, 5], r: 5, a0: 270, a1: 90 }, { type: 'line', a: [10, 10], b: [0, 10] }],
  withPoly: [{ type: 'line', a: [0, 0], b: [4, 0] }, { type: 'poly', pts: [[4, 0], [6, 1], [8, 0]] }, { type: 'line', a: [8, 0], b: [12, 0] }],
  circle: [{ type: 'circle', c: [3, 3], r: 2 }, { type: 'line', a: [0, 0], b: [1, 0] }],
  fold: [{ type: 'line', a: [0, 0], b: [5, 0] }, { type: 'line', a: [5, 0], b: [2, 0] }],
  rect: [{ type: 'line', a: [0, 0], b: [10, 0] }, { type: 'line', a: [10, 0], b: [10, 6] }, { type: 'line', a: [10, 6], b: [0, 6] }, { type: 'line', a: [0, 6], b: [0, 0] }],
  nearly: [{ type: 'line', a: [0, 0], b: [5, 0] }, { type: 'line', a: [5.0000001, 1e-8], b: [10, 0.0000001] }],
  split: [{ type: 'line', a: [0, 0], b: [3, 3] }, { type: 'line', a: [3, 3], b: [6, 6] }, { type: 'line', a: [6, 6], b: [9, 9] }],
};
for (const [k, segs] of Object.entries(segsets)) for (const tol of [1e-6, 1e-3]) run('mergeLines', { k, segs, tol }, () => F.mergeLines(segs, tol));
for (const s of [{ type: 'circle', c: [1, 2], r: 3 }, { type: 'arc', c: [0, 0], r: 5, a0: 30, a1: 120 }, { type: 'arc', c: [0, 0], r: 5, a0: 300, a1: 20 }, { type: 'arc', c: [0, 0], r: 5, a0: 10, a1: 10 }, { type: 'arc', c: [0, 0], r: 5, a0: -90, a1: 90 }]) for (const n of [1, 16, 64]) run('arcPoints', { s, n }, () => F.arcPoints(s, n));
// holes
const sq = (x, y, w, h) => [{ type: 'line', a: [x, y], b: [x + w, y] }, { type: 'line', a: [x + w, y], b: [x + w, y + h] }, { type: 'line', a: [x + w, y + h], b: [x, y + h] }, { type: 'line', a: [x, y + h], b: [x, y] }];
const flats = {
  plain: { segs: sq(0, 0, 100, 60), box: { x0: 0, x1: 100, y0: 0, y1: 60 } },
  circleHole: { segs: [...sq(0, 0, 100, 60), { type: 'circle', c: [50, 30], r: 5 }], box: { x0: 0, x1: 100, y0: 0, y1: 60 } },
  slot: { segs: [...sq(0, 0, 100, 60), ...sq(20, 20, 30, 6)], box: { x0: 0, x1: 100, y0: 0, y1: 60 } },
  two: { segs: [...sq(0, 0, 100, 60), ...sq(20, 20, 30, 6), { type: 'circle', c: [80, 40], r: 4 }, { type: 'arc', c: [70, 10], r: 3, a0: 0, a1: 180 }], box: { x0: 0, x1: 100, y0: 0, y1: 60 } },
  polyHole: { segs: [...sq(0, 0, 100, 60), { type: 'poly', pts: [[40, 40], [50, 40], [50, 50], [40, 50], [40, 40]] }], box: { x0: 0, x1: 100, y0: 0, y1: 60 } },
  twoOuter: { segs: [...sq(0, 0, 100, 60), ...sq(200, 0, 50, 50)], box: { x0: 0, x1: 250, y0: 0, y1: 60 } },
};
const probes = [[[10, 10], [90, 10]], [[0, 30], [100, 30]], [[45, 0], [45, 60]], [[60, 30], [70, 30]], [[48, 33], [52, 33]]];
const H = await imp('sheet-check.js');
for (const [k, flat] of Object.entries(flats)) {
  run('holesOf', { k, segs: flat.segs, box: flat.box }, () => H.holesOf(flat));
  const holes = H.holesOf(flat);
  holes.forEach((h, i) => probes.forEach(([a, b], j) => run('holeDistance', { k, segs: flat.segs, box: flat.box, i, a, b }, () => C.holeDistance(h, a, b))));
}
// the folded part
const mk = (id, o, x, y, nB, region, extra = {}) => ({ k: 'panel', id, o, x, y, nB, region, flat: { fo: [0, 0], fx: [1, 0], fy: [0, 1] }, feat: 'F1', ...extra });
const R = (w, h) => [[[0, 0], [w, 0], [w, h], [0, h]]];
const state = { t: 2, pieces: [
  mk('p0', [0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], R(40, 30), { j: [20, 15, 1] }),
  mk('p1', [10, 5, -10], [1, 0, 0], [0, 0, 1], [0, -1, 0], R(20, 40), { feat: 'F2', flat: { fo: [50, 0], fx: [1, 0], fy: [0, 1] }, j: [20, 5, 5] }),
  { k: 'bend', id: 'b0', fid: 'F1', parent: 'p0', j: [40, 15, 1], r3: 3 },
  mk('p2', [40, 0, 0], [0, 0, 1], [0, 1, 0], [-1, 0, 0], R(20, 30), { parent: 'b0', feat: 'F3' }),
  mk('p3', [100, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], R(5, 5), { virtual: true }),
  mk('p4', [200, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], [], {}),
  mk('p5', [60, 0, 5], [1, 0, 0], [0, 1, 0], [0, 0, 1], R(10, 10), { feat: 'F4', flat: { fo: [0, 0], fx: [1, 0], fy: [1, 0] } }),
  { k: 'bend', id: 'b1', fid: 'F9', j: [1, 2, 3] },
  { k: 'roll', id: 'r0' },
] };
run('panelsOf', { state }, () => C.panelsOf(state).map((p) => p.id));
for (const id of ['p0', 'b0', 'zz']) run('pieceById', { state, id }, () => C.pieceById(state, id)?.id ?? null);
for (const pt of [[5, 5], [51, 3], [30, 20], [100, 100], [65, 5], [0, 0], [39.99, 29.99]]) run('foldedAt', { state, pt }, () => C.foldedAt(state, pt));
for (const id of ['F1', 'F2', 'F9', 'nope', 'F3']) run('featureSpot', { state, id }, () => C.featureSpot(state, id));
for (const closed of [[], ['F1', 'F2']]) { const part = { features: [{ type: 'sheetcorner', flanges: closed }, { type: 'sheetcorner', suppressed: true, flanges: ['F3', 'F4'] }, { type: 'sheetbase' }] }; run('wallClashes', { state, part }, () => C.wallClashes(state, part).map((c) => ({ a: c.A, b: c.B, at: c.at }))); }
const parts = [{ features: [] }, { features: [{ type: 'extrude' }] }, { features: [{ type: 'sheetbase', suppressed: true }] }, { features: [{ type: 'sheetjog' }] }, { features: [{ type: 'sheetroll' }] }, { features: [{ type: 'sheetloft' }, { type: 'sheetconvert', id: 'c1' }] }];
const CK = await imp('sheet-check.js');
parts.forEach((part) => run('hasSheetP', { part }, () => CK.hasSheet(part)));
const regenOf = (m) => ({ results: new Map(Object.entries(m)) });
const part2 = { features: [{ id: 'a', type: 'sheetbase', name: 'Base' }, { id: 'b', type: 'sheetflange', name: 'Flange 1' }, { id: 'c', type: 'sheetconvert', name: 'Conv' }, { id: 'd', type: 'extrude', name: 'Pad' }, { id: 'e', type: 'sheetloft', name: 'Loft', suppressed: true }] };
for (const res of [{ a: { status: 'ok' }, b: { status: 'ok' }, c: { status: 'ok' } }, { a: { status: 'ok' }, b: { status: 'error', message: 'too short' }, c: { status: 'error', message: 'x' } }, { d: { status: 'error', message: 'no' } }, { e: { status: 'error', message: 'sup' }, c: { status: 'error' } }, {}]) {
  run('closesOnItself', { part: part2, res }, () => CK.closesOnItself(part2, regenOf(res)));
  run('failWhy', { part: part2, res }, () => C.failWhy(part2, regenOf(res)));
}
run('closesOnItselfNull', { part: part2 }, () => CK.closesOnItself(part2, null));
run('failWhyNull', { part: part2 }, () => C.failWhy(part2, null));
save();
