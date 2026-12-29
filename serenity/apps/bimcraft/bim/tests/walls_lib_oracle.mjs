// The Node oracle for lib/walls: cut.js, draw.js, curve-fit.js and hold.js (BimCraft 0.17.0). Writes tests/data/walls_lib_oracle.json.
//   node tests/walls_lib_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[4] || '.');
const imp = (f) => import(pathToFileURL(path.join(REL, 'app/walls', f)).href);
const C = await imp('cut.js'), D = await imp('draw.js'), F = await imp('curve-fit.js'), H = await imp('hold.js'), S = await imp('square.js');
const out = process.argv[2] || '.'; fs.mkdirSync(out, { recursive: true });
const clean = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' ? (Number.isFinite(v) ? v : (v === Infinity ? 'inf' : null)) : v === undefined ? null : v)));
const tryit = (fn) => { try { const r = fn(); return { ok: r instanceof Map ? [...r].map(([g, m]) => [g, m]) : r === undefined ? null : r }; } catch (e) { return { threw: String(e.key || e.message), hold: e.hold ?? null, r: e.r ?? null }; } };
const cases = [];
const rec = (fn, args, res) => cases.push(clean([fn, args, res]));
// ------------------------------------------------------------------------------------------------ cut.js
const W = (guid, a, b, more = {}) => ({ guid, a, b, bulge: 0, t: 200, ...more });
const cutWalls = [W('s', [0, 0], [5000, 0]), W('d', [0, 0], [3000, 4000]), W('c1', [0, 0], [4000, 0], { bulge: 0.4 }), W('c2', [0, 0], [4000, 0], { bulge: -0.6, joinOff: { a: true, b: false } }), W('c3', [0, 0], [0, 6000], { bulge: 1.2 }), W('j', [0, 0], [60, 0]), W('t', [0, 0], [5000, 0], { joinOff: { a: false, b: true }, typeKey: 'x' })];
for (const w of cutWalls) {
  rec('wallLength', [w], tryit(() => C.wallLength(w)));
  for (const s of [-100, 0, 30, 49, 51, 700, 2500, 3999, 5000, NaN]) {
    rec('splitAt', [w, s, {}], tryit(() => C.splitAt(w, s)));
    for (const [gap, free] of [[300, false], [0, true], [100, true], [-50, false], [5000, false]]) rec('splitAt', [w, s, { gap, free }], tryit(() => C.splitAt(w, s, { gap, free })));
  }
  for (const [s0, s1] of [[500, 1500], [1500, 500], [0, 400], [30, 2500], [100, 100.5], [0, 99999], [1000, 99999], [-10, 20], [1000, NaN]]) rec('deleteSegment', [w, s0, s1], tryit(() => C.deleteSegment(w, s0, s1)));
  for (const p of [[0, 0], [1000, 150], [2500, -300], [4000, 0], [100, 4000], [-50, 40]]) rec('station', [w, p], tryit(() => C.station(w, p)));
  for (const o of cutWalls) rec('crossingAt', [w, o], tryit(() => C.crossingAt(w, o)));
}
const cross = [W('h', [0, 0], [4000, 0]), W('v', [2000, -1000], [2000, 1000]), W('v2', [2000, 50], [2000, 1000]), W('v3', [5000, -1000], [5000, 1000], { t: 400 }), W('par', [0, 100], [4000, 100]), W('end', [4000, -500], [4000, 500])];
for (const o of cross.slice(1)) rec('crossingAt', [cross[0], o], tryit(() => C.crossingAt(cross[0], o)));
const R = (g, a, b, more = {}) => W(g, a, b, more);
const rj = [[R('a', [0, 0], [2000, 0]), R('b', [2000, 0], [4000, 0])], [R('a', [0, 0], [2000, 0]), R('b', [2500, 0], [4000, 0])], [R('a', [0, 0], [2000, 0]), R('b', [4000, 0], [2500, 0])], [R('a', [0, 0], [2000, 0]), R('b', [9000, 0], [10000, 0])],
  [R('a', [0, 0], [2000, 0]), R('b', [1000, 0], [3000, 0])], [R('a', [0, 0], [2000, 0]), R('b', [2000, 10], [4000, 10])], [R('a', [0, 0], [2000, 0]), R('b', [2000, 0], [4000, 0], { t: 300 })], [R('a', [0, 0], [2000, 0], { typeKey: 'p' }), R('b', [2000, 0], [4000, 0], { typeKey: 'q' })],
  [R('a', [0, 0], [2000, 0], { typeKey: 'p' }), R('b', [2000, 0], [4000, 0], { typeKey: 'p' })], [R('a', [0, 0], [2000, 0]), R('a', [2000, 0], [4000, 0])], [R('a', [0, 0], [2000, 0]), R('b', [2000, 0], [2000, 2000])]];
// a circle of radius 2000 split in arcs
const arcPt = (f) => [2000 * Math.cos(f), 2000 * Math.sin(f)], bul = (th) => Math.tan(th / 4);
rj.push([R('a', arcPt(0), arcPt(1), { bulge: bul(1) }), R('b', arcPt(1), arcPt(2), { bulge: bul(1) })], [R('a', arcPt(1), arcPt(2), { bulge: bul(1) }), R('b', arcPt(0), arcPt(1), { bulge: bul(1) })], [R('a', arcPt(0), arcPt(1), { bulge: bul(1) }), R('b', arcPt(1.2), arcPt(2), { bulge: bul(0.8) })],
  [R('a', arcPt(0), arcPt(1), { bulge: bul(1) }), R('b', arcPt(1), arcPt(2), { bulge: -bul(1) })], [R('a', arcPt(0), arcPt(2), { bulge: bul(2) }), R('b', arcPt(2), arcPt(4), { bulge: bul(2) })], [R('a', arcPt(0), arcPt(1), { bulge: bul(1) }), R('b', [0, 0], [1000, 0])], [R('a', arcPt(0), arcPt(0.5), { bulge: bul(0.5) }), R('b', arcPt(3), arcPt(3.5), { bulge: bul(0.5) })]);
for (const [x, y] of rj) { rec('canRejoin', [x, y, {}], tryit(() => C.canRejoin(x, y))); rec('canRejoin', [x, y, { tol: 20, maxGap: 100 }], tryit(() => C.canRejoin(x, y, { tol: 20, maxGap: 100 }))); }
const ops = [{ guid: 'o1', offset: 100, width: 900 }, { guid: 'o2', offset: 1200, width: 600 }, { guid: 'o3', offset: 2000, width: 900 }, { guid: 'o4', offset: 3200, width: 900 }, { guid: 'o5', offset: 1999.7, width: 100 }];
for (const cut of [[1500, 1500], [1000, 2000], [1700, 3100], [0, 5000], [900, 900.3]]) rec('openingsAfter', [ops, cut], tryit(() => C.openingsAfter(ops, cut)));
// ------------------------------------------------------------------------------------------------ draw.js
const pr = (fn, ...a) => rec(fn, a, tryit(() => D[fn](...a)));
for (const [p, q] of [[[0, 0], [3000, 2000]], [[3000, 2000], [0, 0]], [[0, 0], [5, 2000]], [[0, 0], [3000, 9]], [[100, 100], [100, 100]]]) pr('rectangle', p, q);
for (const [p, q, r] of [[[0, 0], [3000, 0], [1000, 2000]], [[0, 0], [3000, 0], [1000, -2000]], [[0, 0], [3000, 1000], [500, 500]], [[0, 0], [5, 0], [1000, 2000]], [[0, 0], [3000, 0], [1000, 4]]]) pr('rotatedRectangle', p, q, r);
for (const [c, p, n, o] of [[[0, 0], [1000, 0], 6, {}], [[0, 0], [1000, 300], 5, { fit: 'circumscribed' }], [[0, 0], [0, 1000], 3, { level: true }], [[0, 0], [0, 1000], 8, { fit: 'circumscribed', level: true }], [[0, 0], [3, 4], 6, {}], [[0, 0], [1000, 0], 2, {}], [[0, 0], [1000, 0], 65, {}], [[0, 0], [1000, 0], 4.5, {}], [[10, 20], [1000, 700], 64, {}]]) rec('polygon', [c, p, n, o], tryit(() => D.polygon(c, p, n, o)));
for (const [c, s, e, o] of [[[0, 0], [1000, 0], [0, 1000], {}], [[0, 0], [1000, 0], [0, 1000], { ccw: false }], [[0, 0], [1000, 0], [-1000, 5], {}], [[0, 0], [1000, 0], [1000, 0], {}], [[0, 0], [1000, 0], [1000, 0], { ccw: false }], [[0, 0], [1000, 0], [0, -1000], { ccw: true }], [[0, 0], [1000, 0], [-1000, -300], { ccw: true }], [[0, 0], [5, 0], [0, 100], {}], [[0, 0], [1000, 0], [0, 0], {}], [[0, 0], [1000, 0], [999, -20], {}], [[0, 0], [1000, 0], [999, -20], { ccw: true }]]) rec('arcByCentre', [c, s, e, o], tryit(() => D.arcByCentre(c, s, e, o)));
for (const [p, d, e] of [[[0, 0], [1, 0], [1000, 1000]], [[0, 0], [1, 0], [1000, -1000]], [[0, 0], [1, 0], [1000, 0]], [[0, 0], [1, 0], [-1000, 0]], [[0, 0], [1, 0], [-1000, 10]], [[0, 0], [1, 0], [-1000, -300]], [[0, 0], [0, 0], [1000, 500]], [[0, 0], [1, 0], [3, 3]], [[0, 0], [2, 2], [-3000, 100]], [[0, 0], [1, 0], [1000, 1e-3]]]) pr('tangentArc', p, d, e);
for (const s of [{ a: [0, 0], b: [1000, 0], bulge: 0 }, { a: [0, 0], b: [1000, 0], bulge: 0.5 }, { a: [0, 0], b: [1000, 0], bulge: -1 }, { a: [0, 0], b: [0, 1000], bulge: 2.4 }, { a: [5, 5], b: [5, 5], bulge: 0 }]) pr('endTangent', s);
const L = (a, b, bulge) => ({ a, b, bulge });
const lines = [L([0, 0], [4000, 0]), L([4000, 0], [4000, 3000]), L([4000, 3000], [0, 3000]), L([0, 3000], [0, 0]), L([5000, 0], [6000, 0]), L([6000, 0], [6000, 1000], 0.3), L([6000, 1000], [5000, 0])];
const lines2 = [L([0, 0], [4000, 0]), L([4000, 3000], [4000, 0], 0.2), L([4000, 3000], [0, 3000]), L([0, 3000], [0, 0]), L([4000, 0], [8000, 0])];
for (const [name, ls] of [['a', lines], ['b', lines2]]) {
  for (let i = -1; i <= ls.length; i++) rec('chainFrom', [name, i, {}], tryit(() => D.chainFrom(ls, i)));
  rec('chainFrom', [name, 1, { tol: 0.01 }], tryit(() => D.chainFrom(ls, 1, { tol: 0.01 })));
  for (const p of [[2000, 1], [2000, 1500], [100, 3050], [5500, 0], [9000, 9000]]) for (const tol of [1, 100]) rec('lineAt', [name, p, tol], tryit(() => D.lineAt(ls, p, tol)));
}
// trace outline: a room with a cross wall, an open polyline, overlapping lines
const room = [L([0, 0], [6000, 0]), L([6000, 0], [6000, 4000]), L([6000, 4000], [0, 4000]), L([0, 4000], [0, 0]), L([3000, -500], [3000, 4500])];
const open = [L([0, 0], [6000, 0]), L([6000, 0], [6000, 4000]), L([6000, 4000], [0, 4000])];
const tee = [L([0, 0], [6000, 0]), L([6000, 0], [6000, 4000]), L([6000, 4000], [0, 4000]), L([0, 4000], [0, 0]), L([0, 2000], [6000, 2000]), L([2000, 2000], [2000, 4000]), L([3000, 0.5], [3000, 3999.5])];
const colin = [L([0, 0], [3000, 0]), L([3000, 0], [6000, 0]), L([6000, 0], [6000, 4000]), L([6000, 4000], [0, 4000]), L([0, 4000], [0, 0])];
for (const [name, ls] of [['room', room], ['open', open], ['tee', tee], ['colin', colin], ['empty', []]]) for (const p of [[1500, 1000], [4500, 1000], [4500, 3000], [1000, 3000], [-100, -100], [3000, 2000], [8000, 8000]]) for (const tol of [1, 0.05]) rec('outlineAround', [name, p, tol], tryit(() => D.outlineAround(ls, p, { tol })));
const paths = [{ points: [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], bulges: [0, 0, 0, 0], closed: true }, { points: [[0, 0], [4000, 0], [4000, 3000]], bulges: [0, 0], closed: false }, { points: [[0, 0], [4000, 0], [8000, 0]], bulges: [0, 0], closed: false }, { points: [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], bulges: [0, 0.3, 0, 0], closed: true }, { points: [[0, 0], [1000, 0], [1000, 1000]], closed: false }, { points: [[0, 0], [4000, 1000], [4000, 1000], [0, 3000]], bulges: [0, 0, 0, 0], closed: true }, { points: [[0, 0]], bulges: [], closed: false }, { points: [], bulges: [], closed: true }];
for (const p of paths) { pr('segsOf', p); pr('pathArea', p); for (const d of [0, 150, -150, NaN]) pr('offsetPath', p, d); }
// ------------------------------------------------------------------------------------------------ curve-fit.js
for (const [c, r] of [[[0, 0], 3000], [[100, -50], 10], [[0, 0], 9], [[0, 0], NaN]]) rec('circleArcs', [c, r], tryit(() => F.circleArcs(c, r)));
for (const [c, a, b, rot, o] of [[[0, 0], 3000, 2000, 0, {}], [[0, 0], 3000, 2000, 0.5, { tol: 5 }], [[10, 10], 2000, 2000, 0, {}], [[0, 0], 5000, 500, 0, { tol: 20 }], [[0, 0], 3000, 9, 0, {}], [[0, 0], 4000, 3000, 1.2, { tol: 1 }], [[0, 0], 50000, 3000, 0, { tol: 0.01 }]]) rec('ellipseArcs', [c, a, b, rot, o], tryit(() => F.ellipseArcs(c, a, b, rot, o)));
const curves = [[[[0, 0], [2000, 1000], [4000, 0], [6000, 1500]], { closed: false }], [[[0, 0], [3000, 0], [3000, 3000], [0, 3000]], { closed: true, tol: 5 }], [[[0, 0], [2000, 1000], [4000, 0]], {}], [[[0, 0], [5, 5], [2000, 1000]], {}], [[[0, 0], [2000, 1000]], {}], [[[0, 0], [2000, 0], [4000, 0], [6000, 0]], {}], [[[0, 0], [4000, 0], [4100, 50], [0, 100]], {}], [[[0, 0], [4000, 3000], [0, 3000], [4000, 0]], {}], [[[0, 0], [1000, 2000], [3000, 2500], [5000, 1000], [6000, -1000], [4000, -2500]], { tol: 20 }], [[[0, 0], [2000, 1000], [4000, 0], [6000, 1500]], { tol: 0.001 }], [[[0, 0], [2000, 1000], [4000, 0], [2000, -1000]], { closed: true }]];
for (const [pts, o] of curves) rec('curveArcs', [pts, o], tryit(() => F.curveArcs(pts, o)));
const smooth = [F.circleArcs([0, 0], 3000), F.ellipseArcs([0, 0], 3000, 2000, 0, {}), F.curveArcs(curves[0][0], {}), { points: [[0, 0], [4000, 0]], bulges: [0], closed: false, smooth: true }, { points: [[0, 0], [4000, 0]], bulges: [0.5], closed: false, smooth: true }, { points: [[0, 0], [4000, 0]], bulges: [-0.5], closed: false, smooth: true }];
smooth.forEach((p, i) => {
  rec('offsetSmooth', [i, 0], tryit(() => F.offsetSmooth(p, 0)));
  for (const d of [150, -150, 2900, -2900, 1200, -1200]) rec('offsetSmooth', [i, d], tryit(() => F.offsetSmooth(p, d)));
  rec('tightest', [i], tryit(() => F.tightest(p))); for (const m of [10, 1000, 2500, 3500]) rec('checkRadius', [i, m], tryit(() => F.checkRadius(p, m) === p ? 'same' : 'other'));
  rec('loopArea', [i], tryit(() => F.loopArea(p)));
});
// ------------------------------------------------------------------------------------------------ hold.js
const dist = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
const SW = (guid, a, b, more = {}) => ({ guid, a, b, t: 200, bulge: 0, storey: 5, len: dist(a, b), extSide: 'left', ...more });
const room2 = (x0, y0, w, h) => [SW('S', [x0, y0], [x0 + w, y0]), SW('E', [x0 + w, y0], [x0 + w, y0 + h]), SW('N', [x0 + w, y0 + h], [x0, y0 + h]), SW('Wt', [x0, y0 + h], [x0, y0])];
const scenes = {
  room: { walls: room2(0, 0, 6000, 4000), grids: { A: [[0, -1000], [0, 5000]], B: [[3000, -1000], [3000, 5000]], C: [[-1000, 2000], [8000, 2000]], D: [[0, 0], [6000, 100]] }, dims: { d1: ['S', 'N'], d2: ['Wt', 'E'], d3: ['S', 'S'], d4: ['N', 'zz'] } },
  chain: { walls: [SW('p0', [0, 0], [0, 3000]), SW('p1', [2000, 0], [2000, 3000]), SW('p2', [4500, 0], [4500, 3000]), SW('p3', [6000, 0], [6000, 3000]), SW('q', [0, 0], [6000, 0])], grids: { A: [[0, -1000], [0, 5000]] }, dims: { e1: ['p0', 'p1'], e2: ['p1', 'p2'], e3: ['p2', 'p3'], e4: ['p0', 'p2'], e5: ['p0', 'p3'] } },
};
const mid = (w) => [(w.a[0] + w.b[0]) / 2, (w.a[1] + w.b[1]) / 2];
const sceneCtx = (sc) => ({
  lineOf: (w, ref) => { const u = (() => { const L = dist(w.a, w.b); return [(w.b[0] - w.a[0]) / L, (w.b[1] - w.a[1]) / L]; })(); const off = ref === 'left' ? w.t / 2 : ref === 'right' ? -w.t / 2 : 0; return { p: [w.a[0] - u[1] * off, w.a[1] + u[0] * off], u }; },
  grid: (tag) => (sc.grids[tag] ? { a: sc.grids[tag][0], b: sc.grids[tag][1] } : null),
  dim: (id, walls) => { const d = sc.dims[id]; if (!d) return null; const w0 = walls.find((x) => x.guid === d[0]), w1 = walls.find((x) => x.guid === d[1]); if (!w0 || !w1) return null; const a = mid(w0), m1 = mid(w1), b = [m1[0], a[1]], v = dist(a, b); return v < 0.001 ? null : { value: v, a, b, walls: [d[0], d[1]] }; },
  move: (walls, guid, d) => S.squareMove(walls, guid, d),
});
const mvPlan = (m) => new Map(m.map(([g, v]) => [g, v]));
const holdSets = {
  room: [
    [{ id: 'h1', kind: 'line', wall: 'N', ref: 'center', to: { wall: 'S', ref: 'center' }, off: 4000 }],
    [{ id: 'h1', kind: 'line', wall: 'N', to: { wall: 'S' }, off: 4000 }, { id: 'h2', kind: 'line', wall: 'E', to: { wall: 'Wt' }, off: -6000 }],
    [{ id: 'h3', kind: 'line', wall: 'E', to: { grid: 'B' }, off: -3000 }],
    [{ id: 'h4', kind: 'end', wall: 'S', end: 'a', to: { grid: 'A' } }],
    [{ id: 'h4', kind: 'end', wall: 'S', end: 'b', to: { grid: 'B' } }],
    [{ id: 'h5', kind: 'dim', dim: 'd1', value: 4000 }],
    [{ id: 'h5', kind: 'dim', dim: 'd2', value: 6000 }, { id: 'h6', kind: 'dim', dim: 'd3', value: 10 }],
    [{ id: 'h7', kind: 'line', wall: 'S', to: { grid: 'D' }, off: 0 }],
    [{ id: 'h8', kind: 'line', wall: 'N', ref: 'left', to: { wall: 'S', ref: 'right' }, off: 3800 }, { id: 'h9', kind: 'line', wall: 'S', to: { wall: 'N' }, off: -4000 }],
    [{ id: 'h10', kind: 'eq', mixed: true, dims: ['d1'], walls: ['S', 'N'] }, { id: 'h11', kind: 'line', wall: 'Wt', to: { wall: 'zz' }, off: 0 }, { id: 'h12', kind: 'line', wall: 'zz', to: { wall: 'S' }, off: 0 }],
    [{ id: 'h13', kind: 'bogus' }, { id: 'h14', kind: 'dim', dim: 'nope', value: 1 }],
  ],
  chain: [
    [{ id: 'q1', kind: 'eq', dims: ['e1', 'e2', 'e3'], walls: ['p0', 'p1', 'p2', 'p3'] }],
    [{ id: 'q2', kind: 'eq', dims: ['e1', 'e2'], walls: ['p0', 'p1', 'p2'] }, { id: 'q3', kind: 'dim', dim: 'e3', value: 1500 }],
    [{ id: 'q4', kind: 'line', wall: 'p1', to: { wall: 'p0' }, off: -2000 }, { id: 'q5', kind: 'line', wall: 'p2', to: { wall: 'p1' }, off: -2500 }],
    [{ id: 'q6', kind: 'line', wall: 'p3', to: { grid: 'A' }, off: -6000 }],
  ],
};
const planSets = {
  room: [[], [['S', { a: [0, 200], b: [6000, 200] }]], [['N', { a: [6000, 4300], b: [0, 4300] }]], [['E', { a: [6500, 0], b: [6500, 4000] }]], [['Wt', { a: [100, 4000], b: [100, 0] }]], [['S', { a: [0, 100], b: [6000, 100] }], ['N', { a: [6000, 4100], b: [0, 4100] }]], [['S', { a: [0, 0], b: [5000, 0] }]], [['S', { a: [0, 0], b: [6000, 300] }]], [['N', { a: [6000, 4000], b: [0, 4400] }]]],
  chain: [[], [['p1', { a: [2300, 0], b: [2300, 3000] }]], [['p0', { a: [-500, 0], b: [-500, 3000] }]], [['p3', { a: [6600, 0], b: [6600, 3000] }]], [['p2', { a: [4400, 0], b: [4400, 3000] }]]],
};
for (const [sn, sc] of Object.entries(scenes)) {
  const ctx = sceneCtx(sc);
  for (const holds of holdSets[sn]) for (const plan of planSets[sn]) {
    const drvs = [[], plan.map((x) => x[0]), plan.slice(0, 1).map((x) => x[0])];
    for (const driven of drvs) rec('keep', [sn, holds, plan, driven], tryit(() => H.keep(sc.walls, holds, mvPlan(plan), ctx, { driven })));
  }
  rec('keep', [sn, holdSets[sn][0], planSets[sn][1], [], 1], tryit(() => H.keep(sc.walls, holdSets[sn][0], mvPlan(planSets[sn][1]), ctx, { driven: [], passes: 1 })));
  for (const tag of [...Object.keys(sc.grids), 'nogrid']) for (const holds of holdSets[sn]) rec('followGrid', [sn, holds, tag], tryit(() => H.followGrid(sc.walls, holds, tag, ctx)));
  for (const holds of holdSets[sn]) for (const gone of [['S'], ['N', 'd2'], ['grid:A'], ['grid:B'], ['p1'], ['e2'], ['zz'], []]) rec('drop', [holds, gone], tryit(() => H.drop(holds, gone)));
  for (const holds of holdSets[sn]) for (const gs of [['S'], ['N', 'p0'], ['zz'], []]) rec('holdsOf', [holds, gs], tryit(() => H.holdsOf(holds, gs)));
  for (const holds of holdSets[sn]) rec('renameGrid', [holds, 'B', 'B2'], tryit(() => H.renameGrid(holds, 'B', 'B2')));
  // the scene's dimension lists as chains
  const ids = Object.keys(sc.dims), subsets = [[0, 1], [0, 1, 2], [1, 2], [0, 2], [0, 1, 2, 3], [0], [3, 4], [0, 4]].filter((s) => s.every((i) => i < ids.length));
  for (const s of subsets) { const list = s.map((i) => ({ id: ids[i], r: ctx.dim(ids[i], sc.walls) })); rec('chainOf', [sn, s.map((i) => ids[i])], tryit(() => H.chainOf(list))); }
  rec('chainOf', [sn, ['nope', ids[0]]], tryit(() => H.chainOf([{ id: 'nope', r: null }, { id: ids[0], r: ctx.dim(ids[0], sc.walls) }])));
}
const lines3 = [[{ p: [0, 0], u: [1, 0] }, { p: [0, 500], u: [1, 0] }], [{ p: [0, 0], u: [1, 0] }, { p: [0, 500], u: [-1, 0] }], [{ p: [0, 0], u: [1, 0] }, { p: [0, 500], u: [1, 0.005] }], [{ p: [0, 0], u: [1, 0] }, { p: [0, 500], u: [1, 0.02] }], [{ p: [0, 0], u: [0, 0] }, { p: [3, 4], u: [0, 2] }], [{ p: [10, 0], u: [0, 1] }, { p: [-30, 0], u: [0, 1] }]];
for (const [a, b] of lines3) rec('distanceTo', [a, b], tryit(() => H.distanceTo(a, b)));
const kinds = ['wall', 'end', 'grid', 'column', 'opening'];
for (const k0 of kinds) for (const k1 of kinds) for (const pin of [[false, false], [true, false], [false, true], [true, true]]) rec('pairFollow', [[k0, k1], pin], tryit(() => H.pairFollow([k0, k1], pin)));
rec('pairFollow', [['wall', 'grid']], tryit(() => H.pairFollow(['wall', 'grid'])));
const pc = [];
for (const now of [[[0, 0], [1000, 0]], [[0, 0], [1200, 0]], [[0, 0], [1000.3, 0]], [[0, 0], [0, 1000]], [[0, 0], [700, 700]], [[0, 0], [1, 0.1]], [[5, 5], [-995, 5]]]) for (const was of [null, [[0, 0], [1000, 0]], [[0, 0], [800, 0]], [[0, 0], [1200, 0]], [[-100, 0], [1000, 0]]]) for (const follow of [0, 1]) for (const fixed of [false, true]) for (const dir of [[1, 0], [0, 1], [0.7071067811865476, 0.7071067811865476]]) pc.push({ now, was, dir, value: 1000, follow, fixed });
for (const o of pc) rec('pairCheck', [{ ...o, was: o.was }], tryit(() => H.pairCheck({ ...o, was: o.was ?? undefined })));
fs.writeFileSync(path.join(out, 'walls_lib_oracle.json'), JSON.stringify({ scenes: clean(scenes), tables: clean({ lines, lines2, room, open, tee, colin, empty: [], smooth }), cases }));
console.log('bytes', fs.statSync(path.join(out, 'walls_lib_oracle.json')).size, 'cases', cases.length, 'threw', cases.filter((c) => c[2].threw).length);
