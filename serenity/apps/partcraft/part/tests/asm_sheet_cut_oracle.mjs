// The Node oracle for sheet-flatcut.js and sheet-projcut.js of PartCraft 0.17.0 (their pure helpers; private names are
// reached through copies with the names exported). Writes tests/data/sheet_cut_oracle.json for tests/sheet_cut_oracle.rs.
//   node tests/asm_sheet_cut_oracle.mjs <0.17.0 app dir> tests/data/sheet_cut_oracle.json <manifold-3d/manifold.js>
import { setup, withExports } from './fp19b/common.mjs';
const { M, run, save, imp, appDir } = await setup(process.argv, { manifold: true });
const FC = await withExports(appDir, 'sheet-flatcut.js', ['coverage', 'divided', 'curveAt']);
const PC = await withExports(appDir, 'sheet-projcut.js', ['area2', 'ccw', 'divided', 'ccwProbe', 'pointIn', 'bendBand', 'rollBands', 'rollBand', 'bandPoint', 'silhouettes', 'edgeOnAt', 'hitBand', 'rollRadius', 'flipSign', 'paramSense']);
const TAU = 2 * Math.PI;
let seed = 12345; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const g = { o: [1, 2, 3], a: [0, 0, 1], er: [1, 0, 0], et: [0, 1, 0] };
const arcT = (c, r, a0, sw) => ({ type: 'arc', c, r, a: [c[0] + r * Math.cos(a0), c[1] + r * Math.sin(a0)], b: [c[0] + r * Math.cos(a0 + sw), c[1] + r * Math.sin(a0 + sw)], a0, sw, len: r * Math.abs(sw) });
const cuts = [
  { a: { type: 'line', a: [10, 0], b: [10, 20], d: [0, 1], len: 20 }, b: { type: 'line', a: [11, 0], b: [11, 20] }, s0: 0, len: 20 },
  { a: arcT([15, 20], 5, Math.PI, -Math.PI / 2), b: arcT([15, 20], 4, Math.PI, -Math.PI / 2), s0: 20, len: 7.5, corner: true },
  { a: { type: 'line', a: [15, 25], b: [30, 25], d: [1, 0], len: 15 }, b: { type: 'line', a: [15, 24], b: [30, 24] }, s0: 27.5, len: 15 },
];
const cone = [{ a: { type: 'line', a: [10, 0], b: [20, 15], d: [0.5547, 0.83205], len: 18.03 }, b: { type: 'line', a: [11, 0], b: [21, 15] }, s0: 0, len: 18.03 }];
const pcs = { stepped: { g, phi: 2, cuts }, cone: { g, phi: 3, cuts: cone } };
for (const [k, pc] of Object.entries(pcs)) {
  for (const y of [0, 5, 20, 22, 27.5, 30, 42.5, 45, -1]) for (const [phi, h] of [[0, 0], [1, 0.5], [2, 1]]) run('wallPoint', { k, pc, th: 1, phi, y, h }, () => FC.wallPoint(pc, 1, phi, y, h));
  run('rollBands', { k, pc }, () => PC.rollBands(pc));
  run('rollRadius', { k, pc }, () => PC.rollRadius(pc));
  for (const h of [0, 1]) for (const b of [{ y0: 0, y1: 10 }, { y0: 20, y1: 24 }, { y0: 30, y1: 40 }]) run('rollBand', { k, pc, th: 1, h, b }, () => PC.rollBand(pc, 1, h, b));
}
const FCf = await imp('sheet-flatcut.js');
for (const r of [0.3, 1, 5, 10, 20, 0.001]) run('finenessR', { r }, () => FCf.fineness(r));
{ const st = { pieces: [{ k: 'panel', id: 'p0' }, { k: 'roll', id: 'r0' }, { k: 'bend', id: 'b0' }, { k: 'panel', id: 'p1' }, { k: 'roll', id: 'r1' }] }; run('flatPieces', st, () => FCf.flatPieces(st)); }
const sk = (items) => { const entities = []; let n = 0; const pt = (p) => { const id = 'p' + n++; entities.push({ id, type: 'point', x: p[0], y: p[1] }); return id; };
  for (const it of items) { if (it[0] === 'l') entities.push({ id: 'e' + n++, type: 'line', p1: pt(it[1]), p2: pt(it[2]) }); else if (it[0] === 'c') entities.push({ id: 'e' + n++, type: 'circle', c: pt(it[1]), r: it[2] }); else if (it[0] === 'a') entities.push({ id: 'e' + n++, type: 'arc', c: pt(it[1]), s: pt(it[2]), e: pt(it[3]) }); else if (it[0] === 'k') entities.push({ id: 'e' + n++, type: 'line', construction: true, p1: pt(it[1]), p2: pt(it[2]) }); }
  return { entities }; };
const rect = (x, y, w, h) => [['l', [x, y], [x + w, y]], ['l', [x + w, y], [x + w, y + h]], ['l', [x + w, y + h], [x, y + h]], ['l', [x, y + h], [x, y]]];
const drawnCases = { rect: sk(rect(0, 0, 10, 6)), circle: sk([['c', [5, 5], 3]]), two: sk([...rect(0, 0, 10, 6), ...rect(20, 0, 4, 4)]), nested: sk([...rect(0, 0, 20, 20), ...rect(5, 5, 4, 4)]), empty: sk([]), open: sk([['l', [0, 0], [5, 0]], ['l', [5, 0], [5, 5]]]), constr: sk([...rect(0, 0, 4, 4), ['k', [0, 0], [9, 9]]]), arcd: sk([['l', [10, 0], [-10, 0]], ['a', [0, 0], [-10, 0], [10, 0]]]) };
for (const [k, s] of Object.entries(drawnCases)) {
  run('drawn', { k, sk: s }, () => { let e = null; const r = FCf.drawn(s, (m) => { throw new Error('fail:' + m); }); return r; });
  // region: area, bounds and vertex count of the region
  run('region', { k, sk: s }, () => { const r = FCf.drawn(s, (m) => { throw new Error('fail:' + m); }); const cs = FCf.region({ T: (x) => x, M }, r.loops); const b = cs.bounds(); return { area: cs.area(), min: b.min, max: b.max, verts: cs.numVert(), empty: cs.isEmpty() }; });
}
for (const lp of [[[0, 0], [10, 0], [10, 5], [0, 5]], [[0, 0], [1, 0], [0, 1]], [[0, 0], [0.3, 0]]]) for (const max of [1, 2.5, 100]) { run('divided', { lp, max }, () => FC.divided(lp, max)); run('divided2', { lp, max }, () => PC.divided(lp, max)); }
for (const lp of [[[0, 0], [10, 0], [10, 5], [0, 5]], [[0, 5], [10, 5], [10, 0], [0, 0]], [[0, 0], [1, 1]]]) { run('area2', { lp }, () => PC.area2(lp)); run('ccw', { lp }, () => PC.ccw(lp)); run('ccwProbe', { lp }, () => PC.ccwProbe([...lp, [3, 3], [4, 4]])); for (const p of [[5, 2], [11, 2], [-1, 0]]) run('pointIn', { lp, p }, () => PC.pointIn(lp, p)); }
// coverage: triangles of a tube about the z axis
const ringTris = (n, from, to) => { const t = []; for (let i = 0; i < n; i++) { const a = from + (to - from) * i / n, b = from + (to - from) * (i + 1) / n; t.push([[Math.cos(a), Math.sin(a), 0], [Math.cos(b), Math.sin(b), 0], [Math.cos(a), Math.sin(a), 1]]); } return t; };
for (const [n, from, to] of [[24, 0, TAU], [24, 0.5, TAU - 0.5], [24, -1, 3], [12, 1, 2 * TAU - 2], [36, 0, 4]]) {
  const tris = ringTris(n, from, to);
  run('coverage', { tris }, () => FC.coverage(tris, (p) => Math.atan2(p[1], p[0])));
}
// snaps
const flatCuts = [{ corners: [[0, 0], [10, 0], [10, 6]], circles: [{ c: [20, 20], r: 5 }], lines: [[[0, 0], [10, 0]], [[10, 0], [10, 6]]] }, { corners: [[30, 30]], circles: [{ c: [40, 0], r: 3 }], lines: [[[30, 30], [40, 40]]] }];
const FCs = await imp('sheet-flatcut.js');
for (const p of [[0.1, 0.1], [5, 0.2], [10.2, 3], [20, 24.9], [23.5, 22.5], [30.2, 30], [35, 35.1], [12, 12], [5, 5], [40, 3.2], [43, 0.2], [0, 0]]) run('snapToCutsP', { flatCuts, p, tol: 0.5 }, () => FCs.snapToCuts(flatCuts, p, 0.5));
for (let i = 0; i < 40; i++) { const p = [rnd() * 45 - 2, rnd() * 45 - 2]; run('snapToCutsP', { flatCuts, p, tol: 0.8 }, () => FCs.snapToCuts(flatCuts, p, 0.8)); }
for (const [a, b] of [[[25, 20], [20, 25]], [[25, 20], [26, 20]], [[20, 25], [20, 25]], [[43, 0], [40, 3]], [[0, 0], [10, 0]], [[25, 20], [15, 20]]]) run('cutCircle', { flatCuts, a, b }, () => FCs.cutCircle(flatCuts, a, b));
// projected cut
const PCs = await imp('sheet-projcut.js');
const arcPts = (c, r, a0, sw, n) => Array.from({ length: n + 1 }, (_, i) => [c[0] + r * Math.cos(a0 + sw * i / n), c[1] + r * Math.sin(a0 + sw * i / n)]);
const runs = {
  line: Array.from({ length: 12 }, (_, i) => [i, i * 0.5]), arc: arcPts([0, 0], 10, 0, 1.5, 24), arcNoise: arcPts([0, 0], 10, 0.2, 1, 30).map((p) => [p[0] + (rnd() - 0.5) * 0.002, p[1] + (rnd() - 0.5) * 0.002]),
  lineArc: [...Array.from({ length: 8 }, (_, i) => [i * 2, 0]), ...arcPts([14, 8], 8, -Math.PI / 2, Math.PI / 2, 24).slice(1)], arcLine: [...arcPts([0, 0], 10, 0, Math.PI / 2, 20), ...Array.from({ length: 7 }, (_, i) => [0, 10 + i * 2])],
  two: [[0, 0], [1, 0]], three: [[0, 0], [1, 0], [2, 0.5]], full: arcPts([0, 0], 5, 0, 6.2, 60), zig: Array.from({ length: 14 }, (_, i) => [i, i % 2]), neg: arcPts([3, 3], 6, 2, -2.5, 28), one: [[1, 1]],
};
for (const [k, pts] of Object.entries(runs)) for (const tol of [0.01, 0.05, 0.3]) run('fitRun', { k, pts, tol }, () => PCs.fitRun(pts, tol));
const segs = { 0: { segs: [[[0, 0], [10, 0]], [[10, 0], [10, 8]], [[3, 3], [3, 3]]] } };
for (let i = 0; i < 60; i++) { const p = [rnd() * 14 - 2, rnd() * 12 - 2]; run('snapToProjected', { segs: segs[0].segs, p, tol: 0.6 }, () => PCs.snapToProjected({ by: segs }, 0, p, 0.6)); }
run('snapToProjected', { segs: null, p: [1, 1], tol: 0.5 }, () => PCs.snapToProjected({ by: {} }, 0, [1, 1], 0.5));
const proj = [{ proj: true, tol: 0.02, loops: [[[0, 0], [10, 0], [10, 8], [0, 8]]] }, { proj: false, tol: 0.1, loops: [[[20, 0], [30, 0], [30, 8]]] }, { proj: true, tol: 0.5, loops: [[[40, 0], [50, 0], [50, 8]], [[60, 0], [64, 0], [64, 3]]] }];
for (const [a, b] of [[[1, 0], [9, 0]], [[1, 0.01], [9, 0.01]], [[1, 1], [9, 1]], [[20, 0], [30, 0]], [[41, 0], [49, 0]], [[41, 0.3], [49, 0.3]], [[60, 0], [64, 0]], [[0, 0], [10, 8]], [[10, 0], [10, 8]]])
  run('onProjected', { proj, a, b, tol: 0.05 }, () => PCs.onProjected(proj, a, b, 0.05));
// bands
const sec = { o: [0, 0, 0], v: [0, 1, 0], e: [1, 0, 0], u: [0, 0, 1] };
for (const aIsV of [true, false]) for (const h of [0, 0.5, 1]) { const pc = { sec, aIsV, r3: 2, s0: 0, s1: 15 }; run('bendBand', { pc, th: 1, h }, () => PC.bendBand(pc, 1, h)); }
const bands = [{ O: [0, 0, 0], A: [0, 0, 1], e1: [1, 0, 0], e2: [0, 1, 0], z0: 0, z1: 10, r0: 5, r1: 5 }, { O: [1, 2, 3], A: [0, 0, 1], e1: [1, 0, 0], e2: [0, 1, 0], z0: 0, z1: 10, r0: 5, r1: 8 }, { O: [0, 0, 0], A: [0, 1, 0], e1: [0, 0, 1], e2: [1, 0, 0], z0: 2, z1: 9, r0: 4, r1: 2 }, { O: [0, 0, 0], A: [0, 0, 1], e1: [1, 0, 0], e2: [0, 1, 0], z0: 3, z1: 3, r0: 2, r1: 7 }];
const dirs = [[0, 0, -1], [0, 0.6, -0.8], [1, 0, 0], [0.3, 0.3, -0.9055], [0, 1, 0], [0.7071, 0.7071, 0]];
bands.forEach((S, bi) => {
  for (const th of [0, 1, 2.5, -1.2]) for (const tau of [0, 0.3, 1]) run('bandPoint', { S, th, tau }, () => PC.bandPoint(S, th, tau));
  for (const d of dirs) {
    run('silhouettes', { S, d, a: 0, b: TAU }, () => PC.silhouettes(S, d, 0, TAU)); run('silhouettes', { S, d, a: 0.5, b: 2 }, () => PC.silhouettes(S, d, 0.5, 2));
    for (const th of [0, 1.5, 3.1]) run('edgeOnAt', { S, d, th }, () => PC.edgeOnAt(S, d, th));
    for (const q of [[2, 3, 20], [1, 1, 5], [-20, 1, 4], [4, 4, 30]]) for (const [a, b] of [[0, 3], [0, TAU], [-1, 1]]) run('hitBand', { S, q, d, a, b }, () => PC.hitBand(S, q, d, a, b));
  }
});
// the sense of a map of the parameter plane
const maps = { keep: (q) => [q[0] * 2, q[1] + 1], mirror: (q) => [-q[0], q[1]], rot: (q) => [q[1], q[0]], shear: (q) => [q[0] + q[1], q[1]], polar: (q) => [Math.cos(q[0]) * (3 + q[1]), Math.sin(q[0]) * (3 + q[1])] };
for (const k of Object.keys(maps)) run('flipSign', { k }, () => PC.flipSign(maps[k]));
for (const k of Object.keys(maps)) for (const lp of [[[0, 0], [4, 0], [4, 4], [0, 4]], [[1, 1], [2, 1], [2, 3], [0, 3], [0, 2]]]) {
  run('paramSense', { k, lp }, () => PC.paramSense({ back: (q) => ({ p: maps[k](q) }) }, lp));
  run('paramSenseMiss', { k, lp }, () => PC.paramSense({ back: (q) => (q[0] > 1 ? null : { p: maps[k](q) }) }, lp));
}
save();
