// Oracle for sketch-shapes.js (0.17.0): every shape function on sketches built with sketch.js; each case saves the sketch before the call, the
// arguments, and what the JS returned and left in the sketch.
//   node tests/sketch_shapes_oracle.mjs <app dir> tests/data/sketch_shapes_oracle.json
import { setup } from './fp19b/common.mjs';
const S0 = await setup(process.argv);
const { run, imp } = S0;
const S = await imp('sketch.js');
const SH = await imp('sketch-shapes.js');
const clone = (x) => JSON.parse(JSON.stringify(x));
// '@l0', '@p3', '@c1' in the arguments stand for the n-th line / point / circle of the built sketch (ids come from the sketch's own counter)
const ent = (sk, kind, n) => sk.entities.filter((e) => e.type === kind)[n]?.id ?? 'none';
const KIND = { l: 'line', p: 'point', c: 'circle' };
const resolve = (sk, v) => (typeof v === 'string' && /^@[lpc]\d+$/.test(v) ? ent(sk, KIND[v[1]], +v.slice(2)) : Array.isArray(v) ? v.map((x) => resolve(sk, x)) : v);
const ln = (sk, n) => ent(sk, 'line', n);
const sketchCase = (fn, build, args0, call) => {
  const sk = build();
  const args = resolve(sk, args0);
  const before = clone(sk);
  run(fn, { sk: before, args }, () => { const ret = call(sk, ...args); return { ret: ret === undefined ? null : ret, sk }; });
};
const fresh = () => S.newSketch();
const rect = (a = [0, 0], b = [20, 10]) => () => { const sk = S.newSketch(); S.addRect(sk, a, b); return sk; };
const withLines = () => { const sk = S.newSketch(); S.addLine(sk, [0, 0], [10, 0]); S.addLine(sk, [0, 0], [0, 10]); S.addCircle(sk, [20, 20], 5); return sk; };
const tri = () => { const sk = S.newSketch(); const a = S.addLine(sk, [0, 0], [30, 0]), b = S.addLine(sk, [30, 0], [0, 20]), c = S.addLine(sk, [0, 20], [0, 0]); return sk; };
const vee = () => { const sk = S.newSketch(); const a = S.addLine(sk, [0, 0], [30, 5]); const b = S.addLine(sk, a.p1, [5, 28]); S.addConstraint(sk, 'coincident', [a.p1, b.p1]); return sk; };

// rectangles
for (const [c, k] of [[[0, 0], [10, 5]], [[3, 3], [3, 9]], [[3, 3], [9, 3]], [[0, 0], [-4, -6]]]) sketchCase('addCenterRect', fresh, [c, k], (sk, a, b) => SH.addCenterRect(sk, a, b));
sketchCase('addCenterRect', () => { const sk = S.newSketch(); S.addPoint(sk, 1, 1); S.addPoint(sk, 5, 4); return sk; }, ['p1', 'p2'], (sk, a, b) => SH.addCenterRect(sk, a, b));
for (const [a, b, p] of [[[0, 0], [10, 0], [3, 4]], [[0, 0], [10, 10], [0, 10]], [[1, 1], [1, 1], [3, 3]], [[0, 0], [10, 0], [5, 0]], [[0, 0], [10, 0], [5, -3]], [[2, 3], [8, 7], [4, 9]]]) sketchCase('add3PointRect', fresh, [a, b, p], (sk, x, y, z) => SH.add3PointRect(sk, x, y, z));
for (const [a, b, r] of [[[0, 0], [20, 10], 2], [[20, 10], [0, 0], 1], [[0, 0], [20, 10], 5], [[0, 0], [20, 10], 4.9], [[0, 0], [20, 10], 0], [[0, 0], [20, 0], 1], [[0, 0], [20, 10], -1]]) sketchCase('addRoundedRect', fresh, [a, b, r], (sk, x, y, z) => SH.addRoundedRect(sk, x, y, z));
// circles
for (const [a, b] of [[[0, 0], [10, 0]], [[1, 2], [1, 2]], [[-3, 4], [5, -2]]]) run('circle2P', { a, b }, () => SH.circle2P(a, b));
for (const [a, b, c] of [[[0, 0], [10, 0], [0, 10]], [[0, 0], [1, 1], [2, 2]], [[0, 0], [0, 0], [1, 1]], [[1, 1], [4, 5], [-2, 7]], [[0, 0], [1e-7, 0], [0, 1e-7]]]) run('circle3P', { a, b, c }, () => SH.circle3P(a, b, c));
const idsOf = (sk) => sk.entities.filter((e) => e.type === 'line' || e.type === 'circle' || e.type === 'arc').map((e) => e.id);
sketchCase('tangentCircle', tri, [[['@l0', [15, 1]], ['@l1', [15, 10]], ['@l2', [1, 10]]]], (sk, picks) => SH.tangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('tangentCircle', tri, [[['@l0', [15, -1]], ['@l1', [20, 12]], ['@l2', [-1, 10]]]], (sk, picks) => SH.tangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('tangentCircle', withLines, [[['@l0', [5, 1]], ['@l1', [1, 5]], ['@c0', [18, 18]]]], (sk, picks) => SH.tangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('tangentCircle', withLines, [[['@l0', [5, 1]], ['@l1', [1, 5]]]], (sk, picks) => SH.tangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('tangentCircle', withLines, [[['@l0', [5, 1]], ['@l1', [1, 5]], ['zz', [1, 1]]]], (sk, picks) => SH.tangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('tangentCircle', () => { const sk = S.newSketch(); S.addLine(sk, [0, 0], [10, 0]); S.addLine(sk, [0, 1], [10, 1]); S.addLine(sk, [0, 2], [10, 2]); return sk; }, [[['@l0', [5, 0]], ['@l1', [5, 1]], ['@l2', [5, 2]]]], (sk, picks) => SH.tangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('addTangentCircle', tri, [[['@l0', [15, 1]], ['@l1', [15, 10]], ['@l2', [1, 10]]]], (sk, picks) => SH.addTangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('addTangentCircle', withLines, [[['@l0', [5, 1]], ['@l1', [1, 5]], ['@c0', [18, 18]]]], (sk, picks) => SH.addTangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
sketchCase('addTangentCircle', withLines, [[['@l0', [5, 1]], ['@l1', [1, 5]]]], (sk, picks) => SH.addTangentCircle(sk, picks.map(([id, at]) => ({ id, at }))));
// polygons
for (const [a, b, n] of [[[0, 0], [10, 0], 5], [[0, 0], [0, 0], 5], [[0, 0], [10, 0], 2], [[0, 0], [10, 0], 3.5], [[1, 1], [4, 5], 6], [[0, 0], [10, 0], 64]]) { run('polygonOnEdge', { a, b, n }, () => SH.polygonOnEdge(a, b, n)); sketchCase('addPolygonOnEdge', fresh, [a, b, n], (sk, x, y, z) => SH.addPolygonOnEdge(sk, x, y, z)); }
for (const [c, m, n] of [[[0, 0], [5, 0], 6], [[0, 0], [0, 4], 3], [[1, 1], [1, 1], 5], [[0, 0], [5, 0], 2], [[0, 0], [5, 0], 65], [[0, 0], [5, 0], 4.5], [[2, 3], [5, 7], 8]]) sketchCase('addPolygonAround', fresh, [c, m, n], (sk, x, y, z) => SH.addPolygonAround(sk, x, y, z));
// slots
for (const [a, b, w] of [[[0, 0], [20, 0], 4], [[0, 0], [3, 0], 4], [[0, 0], [0, 0], 1], [[0, 0], [10, 10], 0], [[1, 1], [9, 7], 2]]) { run('slotOverall', { a, b, w }, () => SH.slotOverall(a, b, w)); sketchCase('addSlotOverall', fresh, [a, b, w], (sk, x, y, z) => SH.addSlotOverall(sk, x, y, z)); }
for (const [c, b] of [[[0, 0], [5, 0]], [[1, 2], [4, 6]]]) run('slotCentre', { c, b }, () => SH.slotCentre(c, b));
for (const [c, b, w] of [[[0, 0], [10, 0], 4], [[0, 0], [0, 0], 4], [[2, 2], [8, 5], 0]]) sketchCase('addSlotFromCentre', fresh, [c, b, w], (sk, x, y, z) => SH.addSlotFromCentre(sk, x, y, z));
for (const [c, s, e, w, ccw] of [[[0, 0], [10, 0], [0, 10], 2, true], [[0, 0], [10, 0], [0, 10], 2, false], [[0, 0], [10, 0], [10, 0], 2, true], [[0, 0], [10, 0], [0, 10], 20, true], [[0, 0], [10, 0], [9, 1], 4, true], [[0, 0], [0, 0], [0, 10], 2, true], [[0, 0], [10, 0], [-10, 0.0001], 3, true], [[1, 1], [11, 1], [1, 6], 2.5, true]]) sketchCase('addArcSlot', fresh, [c, s, e, w, ccw], (sk, ...a) => SH.addArcSlot(sk, ...a));
// midpoint line
for (const [m, e] of [[[0, 0], [5, 3]], [[1, 1], [1, 1]]]) sketchCase('addMidLine', fresh, [m, e], (sk, a, b) => SH.addMidLine(sk, a, b));
// chamfer
const rectCorner = () => { const sk = S.newSketch(); S.addRect(sk, [0, 0], [20, 10]); return sk; };
const cornerIds = (build) => { const sk = build(); return sk.entities.filter((e) => e.type === 'point').map((e) => e.id); };
for (const build of [rectCorner, vee]) {
  const pts = cornerIds(build);
  for (const p of pts) { sketchCase('cornerLines', build, [p], (sk, id) => SH.cornerLines(sk, id).map((e) => ({ line: e.line.id, mine: e.mine, other: e.other }))); sketchCase('cornerAngle', build, [p], (sk, id) => SH.cornerAngle(sk, id)); }
  for (const p of pts.slice(0, 3)) {
    for (const [d1, d2, first] of [[2, 3, null], [2, 3, '@l1'], [2, 3, '@l0'], [0, 3, null], [3, -1, null], [50, 3, null], [3, 50, null], [5, 5, 'zz']]) sketchCase('chamferCorner', build, [p, d1, d2, first], (sk, a, b, c, d) => SH.chamferCorner(sk, a, b, c, d));
    for (const [d, ang, first] of [[3, 45, null], [3, 30, '@l1'], [3, 0, null], [3, 179, null], [3, 90, null], [3, 60, '@l0']]) { sketchCase('chamferAngle', build, [p, d, ang, first], (sk, a, b, c, dd) => SH.chamferAngle(sk, a, b, c, dd)); sketchCase('chamferSecond', build, [p, d, ang], (sk, a, b, c) => SH.chamferSecond(sk, a, b, c)); }
  }
}
sketchCase('chamferCorner', () => { const sk = rectCorner(); S.addConstraint(sk, 'distance', [ln(sk, 0)], 20); return sk; }, ['@p0', 3, 3, null], (sk, a, b, c, d) => SH.chamferCorner(sk, a, b, c, d));
sketchCase('cornerLines', () => { const sk = S.newSketch(); S.addLine(sk, [0, 0], [10, 0]); return sk; }, ['@p0'], (sk, id) => SH.cornerLines(sk, id).map((e) => ({ line: e.line.id, mine: e.mine, other: e.other })));
sketchCase('cornerLines', fresh, ['p99'], (sk, id) => SH.cornerLines(sk, id));
// endless lines, bisector, tangent, clip
for (const [p, dir] of [[[0, 0], [1, 0]], [[3, 4], [0, 2]], [[0, 0], [0, 0]]]) sketchCase('addXLine', rect(), [p, dir], (sk, a, b) => SH.addXLine(sk, a, b));
sketchCase('addXLine', rect(), ['@p0', [1, 1]], (sk, a, b) => SH.addXLine(sk, a, b));
sketchCase('xlineLength', fresh, [], (sk) => SH.xlineLength(sk));
sketchCase('xlineLength', rect([0, 0], [400, 100]), [], (sk) => SH.xlineLength(sk));
for (const [a, b, toward] of [['@l0', '@l1', null], ['@l0', '@l1', [50, 50]], ['@l0', '@l1', [-50, 10]], ['@l0', '@l2', [5, 5]], ['@l0', '@l0', null], ['@l0', 'zz', null], ['@l0', '@c0', null]]) sketchCase('bisector', () => { const sk = S.newSketch(); S.addLine(sk, [0, 0], [10, 0]); S.addLine(sk, [0, 0], [10, 10]); S.addLine(sk, [0, 5], [10, 5]); S.addCircle(sk, [30, 30], 4); return sk; }, [a, b, toward], (sk, x, y, z) => SH.bisector(sk, x, y, z));
for (const [id, at] of [['@c0', [40, 30]], ['@c0', [30, 30]], ['@l0', [1, 1]], ['zz', [0, 0]]]) sketchCase('tangentAt', () => { const sk = S.newSketch(); S.addLine(sk, [0, 0], [10, 0]); S.addCircle(sk, [30, 30], 4); sk.entities[0]; return (() => { const a = S.addCircle(sk, [0, 0], 1); return sk; })(); }, [id, at], (sk, x, y) => SH.tangentAt(sk, x, y));
for (const [a, b, box] of [[[0, 0], [1, 1], [-5, -5, 5, 5]], [[0, 0], [1, 0], [-5, -5, 5, 5]], [[0, 10], [1, 10], [-5, -5, 5, 5]], [[0, 0], [0, 0], [-5, -5, 5, 5]], [[0, 0], [0, 1], [1, -5, 5, 5]], [[0, 0], [1, 2], [2, 2, 3, 3]], [[0, 0], [1, 1], [7, 0, 9, 2]]]) run('clipEndless', { a, b, box }, () => SH.clipEndless(a, b, box));
// ellipse box
for (const [a, b] of [[[0, 0], [10, 4]], [[0, 0], [4, 10]], [[0, 0], [5, 5]], [[0, 0], [0, 5]], [[3, 3], [1, 8]], [[0, 0], [1e-12, 1]]]) run('ellipseBox', { a, b }, () => SH.ellipseBox(a, b));
// the rectangle the sketch knows by its shape
const threePt = () => { const sk = S.newSketch(); SH.add3PointRect(sk, [0, 0], [10, 3], [-2, 8]); return sk; };
const rectPlus = () => { const sk = S.newSketch(); S.addRect(sk, [0, 0], [20, 10]); S.addLine(sk, [30, 0], [40, 5]); S.addLine(sk, [40, 5], [45, 20]); return sk; };
const rectDim = () => { const sk = S.newSketch(); S.addRect(sk, [0, 0], [20, 10]); S.addConstraint(sk, 'distance', [ln(sk, 0)], 20); return sk; };
const rectAngle = () => { const sk = threePt(); S.addConstraint(sk, 'angle', [ln(sk, 0), ln(sk, 1)], 90); return sk; };
const rectTilted = () => { const sk = threePt(); S.addConstraint(sk, 'angle', [ln(sk, 0), ln(sk, 1)], 90); const k = S.addLine(sk, [100, 100], [110, 100]); S.addConstraint(sk, 'horizontal', [k.id]); return sk; };
const rectFixed = () => { const sk = threePt(); S.addConstraint(sk, 'fix', [ln(sk, 0)]); return sk; };
const withRectDim = () => { const sk = threePt(); S.addConstraint(sk, 'distance', [ln(sk, 0)], 10.5); return sk; };
const constrRect = () => { const sk = S.newSketch(); S.addRect(sk, [0, 0], [20, 10], { construction: true }); return sk; };
for (const [name, build] of [['rect', rect()], ['three', threePt], ['plus', rectPlus], ['dim', rectDim], ['angle', rectAngle], ['fixed', rectFixed], ['rectdim', withRectDim], ['construction', constrRect]]) {
  for (const ids of [['@l0'], ['@p0'], ['zz']]) {
    sketchCase('findRect', build, [ids], (sk, i) => SH.findRect(sk, i));
    sketchCase('rectState', build, [ids], (sk, i) => SH.rectState(sk, i));
    for (const mode of ['free', 'level']) sketchCase('rectRelations', build, [ids, mode], (sk, i, m) => SH.rectRelations(sk, i, m));
  }
}
sketchCase('rectRelations', () => { const sk = threePt(); SH.rectRelations(sk, [ln(sk, 0)], 'free'); return sk; }, [['@l0'], 'level'], (sk, i, m) => SH.rectRelations(sk, i, m));
sketchCase('rectRelations', () => { const sk = rect()(); SH.rectRelations(sk, [ln(sk, 0)], 'free'); return sk; }, [['@l0'], 'free'], (sk, i, m) => SH.rectRelations(sk, i, m));
sketchCase('rectRelations', () => { const sk = rect()(); SH.rectRelations(sk, [ln(sk, 0)], 'free'); return sk; }, [['@l0'], 'level'], (sk, i, m) => SH.rectRelations(sk, i, m));
sketchCase('rectRelations', () => { const sk = rect()(); SH.rectRelations(sk, [ln(sk, 0)], 'free'); S.addConstraint(sk, 'angle', [ln(sk, 0), ln(sk, 3)], 80); return sk; }, [['l0'], 'level'], (sk, i, m) => SH.rectRelations(sk, i, m));
sketchCase('rectRelations', () => { const sk = rect()(); SH.rectRelations(sk, [ln(sk, 0)], 'free'); S.addConstraint(sk, 'angle', [ln(sk, 0), ln(sk, 1)], 80); return sk; }, [['l0'], 'level'], (sk, i, m) => SH.rectRelations(sk, i, m));
S0.save();
