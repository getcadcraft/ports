// Node oracle for drawing-anchors.js and drawing-bolt-circle.js (0.17.0): runs the modules on chosen inputs (good and hostile) and saves the answers.
//   node tests/drawing_anchors_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_anchors_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const A = await import(url('drawing-anchors.js'));
const B = await import(url('drawing-bolt-circle.js'));
const V = await import(url('vec.js'));

const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });

// ---- a part: a box 20 x 10 x 6 (x, y up, z), a hole through the top, three small holes in a ring, a partial arc
const X = 20, Y = 6, Z = 10;
const corners = {}; for (const x of [0, X]) for (const y of [0, Y]) for (const z of [0, Z]) corners[[x, y, z].join()] = [x, y, z];
const faceOf = (p) => { const f = []; if (p[0] === 0) f.push('left'); if (p[0] === X) f.push('right'); if (p[1] === 0) f.push('bottom'); if (p[1] === Y) f.push('top'); if (p[2] === 0) f.push('back'); if (p[2] === Z) f.push('front'); return f; };
const edges = [];
const pcs = Object.values(corners);
for (const a of pcs) for (const b of pcs) {
  if (a >= b && String(a) >= String(b)) continue;
  const diff = [0, 1, 2].filter((k) => a[k] !== b[k]);
  if (diff.length !== 1) continue;
  const fa = faceOf(a), fb = faceOf(b), fs = fa.filter((f) => fb.includes(f));
  if (fs.length !== 2) continue;
  edges.push({ key: [...fs].sort().join('|'), type: 'line', a, b, at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2], faces: fs });
}
const circle = (name, c, r, mode = 'circ') => ({ key: ['top', name].sort().join('|'), type: 'circle', a: [c[0] + r, c[1], c[2]], b: mode === 'arc' ? [c[0], c[1], c[2] - r] : [c[0] + r, c[1], c[2]], at: [c[0] - r, c[1], c[2]], faces: ['top', name], ...(mode === 'circ' ? { circ: { c, n: [0, 1, 0], r } } : {}) });
edges.push(circle('hole.wall', [10, Y, 5], 2));
edges.push(circle('hole.wall', [10, 0, 5], 2));   // a second ring on the same pair of faces would be bottom; keep as 'top' key duplicate for zi
edges[edges.length - 1].faces = ['bottom', 'hole.wall']; edges[edges.length - 1].key = 'bottom|hole.wall';
const ringC = [[3, Y, 3], [3, Y, 7], [7, Y, 2]].map((c, i) => circle('r' + (i + 1) + '.wall', c, 0.5, i !== 1 ? 'circ' : 'arc'));   // the middle one with no circ: from its three points
edges.push(...ringC);
edges.push({ key: 'arc.wall|top', type: 'circle', a: [16, Y, 5], b: [16, Y, 7], at: [16 + Math.SQRT1_2 * 1.5 - 1.5 + 1.5 - 1.5, Y, 5.2], faces: ['top', 'arc.wall'] });
// stack of two parallel edges between the same faces (zi)
edges.push({ key: 'slot.a|slot.b', type: 'line', a: [1, 1, 1], b: [1, 5, 1], at: [1, 3, 1], faces: ['slot.a', 'slot.b'] });
edges.push({ key: 'slot.a|slot.b', type: 'line', a: [1, 1, 9], b: [1, 5, 9], at: [1, 3, 9], faces: ['slot.a', 'slot.b'] });
edges.push({ key: '?|top', type: 'line', a: [0, Y, 0], b: [5, Y, 0], at: [2.5, Y, 0], faces: ['?', 'top'] });
const faces = ['top', 'bottom', 'left', 'right', 'front', 'back'].map((name) => ({ name, type: 'plane', at: [10, 3, 5] }));
faces.push({ name: 'hole.wall', type: 'cylinder', axis: { o: [10, 3, 5], d: [0, -1, 0] }, r: 2, at: [12, 3, 5] });
faces.push({ name: 'hole.wall', type: 'cylinder', axis: { o: [30, 3, 5], d: [0, -1, 0] }, r: 2, at: [32, 3, 5] });
faces.push({ name: 'cone.wall', type: 'cone', axis: { o: [5, 0, 5], d: [1, 0, 0] }, at: [6, 0, 5] });
faces.push({ name: 'thr.wall', type: 'thread', axis: { o: [5, 1, 5], d: [0, 0, 1] }, r: 3, at: [5, 4, 5] });
faces.push({ name: 'flat.wall', type: 'cylinder', at: [0, 0, 0] });
const regen = { edges, faces };
const ix = A.anchorIndex(regen);
C('anchorIndex', {}, () => ({ edges: ix.edges.length, faces: ix.faces.length, keys: [...ix.byKey.entries()].map(([k, l]) => [k, l.length]).sort(), verts: ix.verts.map((v) => ({ p: v.p, faces: v.faces, key: v.key })).sort((a, b) => (a.key + a.p.join() < b.key + b.p.join() ? -1 : 1)) }));
C('anchorIndex', { none: true }, () => { const x = A.anchorIndex(null); return { edges: x.edges.length, faces: x.faces.length, verts: x.verts.length }; });

const views = { front: { right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] }, top: { right: [1, 0, 0], up: [0, 0, -1], dir: [0, 1, 0] }, side: { right: [0, 0, -1], up: [0, 1, 0], dir: [1, 0, 0] }, iso: { right: [Math.SQRT1_2, 0, -Math.SQRT1_2], up: [-0.40824829046386296, 0.8164965809277259, -0.40824829046386296], dir: [0.5773502691896258, 0.5773502691896258, 0.5773502691896258] } };
const vd = (n) => (n ? views[n].dir : null);

// ---- canon, planeAxes, circOf, quadrant, circlePoly
for (const d of [[0, 0, -1], [1e-10, 0, -1], [0, 2, 0], [-3, 1, 0], [0, 0, 0], [1, 1, 1], [-1e-12, -1e-12, -1e-12], [0, 1e-10, 5]]) { C('canon', { d }, () => A.canon(d)); C('planeAxes', { n: d }, () => A.planeAxes(d)); }
for (let i = 0; i < edges.length; i++) C('circOf', { edge: i }, () => A.circOf(edges[i]));
C('circOf', { hostile: 'degenerate' }, () => A.circOf({ type: 'circle', a: [0, 0, 0], b: [1, 0, 0], at: [2, 0, 0] }));
for (const [c, side, n] of [[{ c: [0, 0, 0], n: [0, 1, 0], r: 2 }, [1, 0, 0], 'front'], [{ c: [0, 0, 0], n: [0, 1, 0], r: 2 }, [0, 0, 1], 'top'], [{ c: [1, 2, 3], n: [0, 0, 1], r: 1 }, [-1, 0, 0], null], [{ c: [1, 2, 3], n: [0, 0, 1], r: 1 }, [-1, 0, 0], 'front']]) C('quadrant', { c, side, view: n }, () => A.quadrant(c, side, vd(n)));
for (const i of [edges.length - 5, edges.length - 4, edges.length - 6]) C('circlePoly', { edge: i }, () => { const c = A.circOf(edges[i]); return A.circlePoly(edges[i], c, 12); });

// ---- anchors
const anchors = [];
const ring = (hs) => ({ k: 'ring', holes: hs, o: [5, Y, 4], n: [0, 1, 0], r: 3 });
const cAnchor = (name, c, r, p) => ({ k: 'c', faces: ['top', name], p: p || [c[0] - r, c[1], c[2]], o: c, n: [0, 1, 0], r });
const hole1 = cAnchor('hole.wall', [10, Y, 5], 2), r1 = cAnchor('r1.wall', [3, Y, 3], 0.5), r2 = cAnchor('r2.wall', [3, Y, 7], 0.5), r3 = cAnchor('r3.wall', [7, Y, 2], 0.5);
anchors.push(
  { k: 'v', faces: ['top', 'front', 'right'], p: [20, 6, 10] }, { k: 'v', faces: ['right', 'front', 'top'], p: [19.9, 6, 9.9] }, { k: 'v', faces: ['top', 'front', 'nope'], p: [0, 0, 0] },
  { k: 'm', faces: ['front', 'top'], p: [10, 6, 10] }, { k: 'm', faces: ['front', 'top'], p: [100, 100, 100] }, { k: 'm', faces: ['gone', 'top'], p: [0, 0, 0] },
  { k: 'l', faces: ['left', 'top'], p: [0, 6, 5], a: [0, 6, 0], b: [0, 6, 10] }, { k: 'l', faces: ['hole.wall', 'top'], p: [0, 0, 0], a: [0, 0, 0], b: [1, 0, 0] },
  hole1, { ...hole1, p: [0, 0, 0] }, cAnchor('hole.wall', [10, 0, 5], 2), { ...cAnchor('hole.wall', [10, 0, 5], 2), faces: ['bottom', 'hole.wall'] },
  { ...hole1, k: 'q', side: [0, 0, 1] }, { ...hole1, k: 'q', side: [0, 0, -1] }, { ...hole1, k: 'q', side: [1, 0, 0] },
  { k: 'on', faces: ['left', 'top'], p: [0, 6, 5], f: 0.25 }, { k: 'on', faces: ['left', 'top'], p: [0, 6, 5], f: 7 }, { k: 'on', faces: ['left', 'top'], p: [0, 6, 5], f: -7 }, { k: 'on', faces: ['hole.wall', 'top'], p: [8, 6, 5], ang: 1 }, { k: 'on', faces: ['left', 'top'], p: [0, 6, 5] },
  { k: 'axis', face: 'hole.wall', p: [12, 3, 5], o: [10, 0, 5], d: [0, 1, 0], r: 2 }, { k: 'axis', face: 'hole.wall', p: [32, 3, 5], o: [30, 0, 5], d: [0, 1, 0], r: 2 }, { k: 'axis', face: 'cone.wall', p: [6, 0, 5], o: [0, 0, 5], d: [1, 0, 0], r: 1 }, { k: 'axis', face: 'thr.wall', p: [5, 4, 5], o: [5, 1, 0], d: [0, 0, 1], r: 3 }, { k: 'axis', face: 'flat.wall', p: [0, 0, 0], o: [0, 0, 0], d: [0, 0, 1], r: 1 }, { k: 'axis', face: 'top', p: [0, 0, 0], o: [0, 0, 0], d: [0, 0, 1], r: 1 },
  ring([r1, r2, r3]), ring([r1, r2]), ring([r1, r2, { ...r3, faces: ['top', 'nope'] }]), ring([r1, r2, r1]), ring([r1, r2, { ...r3, o: [7, 7, 2] }]),
  { k: 'uv', uv: [1, 2] }, { k: 'il', uv: [[0, 0], [1, 1]] }, { k: 'sk', item: 'a1', i: 0, uv: [1, 2] }, { k: 'fc', c: [1, 2], r: 3 }, { k: 'fb', uv: [[0, 0], [1, 1]], no: 3 },
  { k: 'l', faces: ['slot.a', 'slot.b'], p: [1, 3, 1], a: [1, 1, 1], b: [1, 5, 1] }, { k: 'l', faces: ['slot.a', 'slot.b'], p: [1, 3, 5], a: [1, 1, 5], b: [1, 5, 5], zi: [0, 2] }, { k: 'l', faces: ['slot.a', 'slot.b'], p: [1, 3, 5], a: [1, 1, 5], b: [1, 5, 5], zi: [1, 2] }, { k: 'l', faces: ['slot.a', 'slot.b'], p: [1, 3, 5], a: [1, 1, 5], b: [1, 5, 5], zi: [1, 3] },
  { k: 'c', faces: ['arc.wall', 'top'], p: [16, 6, 6], o: [16, 6, 6], n: [0, 1, 0], r: 1 },
  { k: 'x' }, null, 5, { k: 'm' },
);
const wellFormed = anchors.filter((a) => a && typeof a === 'object' && A.readAnchor(a));
const modelKind = wellFormed.filter((a) => !['uv', 'il', 'sk', 'fc', 'fb'].includes(a.k));
modelKind.forEach((a) => {
  for (const v of [null, 'front', 'top']) C('resolveAnchor', { anchor: a, view: v }, () => A.resolveAnchor(ix, a, vd(v)));
  C('storedPoint', { anchor: a, view: 'front' }, () => A.storedPoint(a, vd('front')));
  C('storedPoint', { anchor: a, view: null }, () => A.storedPoint(a, null));
  C('anchorKey', { anchor: a }, () => A.anchorKey(a));
});
wellFormed.forEach((a) => C('stored', { anchor: a }, () => A.stored(a)));
C('resolveAnchor', { anchor: { k: 'uv', uv: [1, 2] } }, () => A.resolveAnchor(ix, { k: 'uv', uv: [1, 2] }, null));
C('anchorKey', { anchor: { k: 'uv', uv: [1, 2] } }, () => A.anchorKey({ k: 'uv', uv: [1, 2] }));
C('anchorKey', { anchor: { k: 'v', p: 'x' } }, () => A.anchorKey({ k: 'v', p: 'x' }));
C('axisExtent', {}, () => A.axisExtent(ix, 'hole.wall', [10, 0, 5], [0, 1, 0]));
C('axisExtent', { none: 1 }, () => A.axisExtent(ix, 'nothing', [0, 0, 0], [0, 1, 0]));
for (const hs of [[r1, r2, r3], [r1, r2]]) C('ringOf', { holes: hs }, () => A.ringOf(hs.map((h) => A.resolveAnchor(ix, h))));
C('ringOf', { far: 1 }, () => A.ringOf([r1, r2, { ...r3, o: [7, 8, 2] }].map((h) => ({ ...h }))));
C('ringOf', { twin: 1 }, () => A.ringOf([r1, r2, { ...r1 }]));

// ---- readAnchor: files that are good and hostile
const good = wellFormed;
const readIn = [...good, { k: 'c', faces: ['a', 'b'], p: [0, 0, 0], o: [0, 0, 0], n: [0, 0, 1], r: -1 }, { k: 'v', faces: ['a', 'b'], p: [0, 0, 0] }, { k: 'v', faces: Array(41).fill('x'), p: [0, 0, 0] }, { k: 'm', faces: ['a', ''], p: [0, 0, 0] }, { k: 'm', faces: ['a', 'b\u0001'], p: [0, 0, 0] }, { k: 'm', faces: ['a', 'b'], p: [0, 0, 1e10] }, { k: 'm', faces: ['a', 'b'], p: [0, 0, 0], zi: [1, 3] }, { k: 'm', faces: ['a', 'b'], p: [0, 0, 0], zi: [3, 3] }, { k: 'm', faces: ['a', 'b'], p: [0, 0, 0], zi: [0, 1001] }, { k: 'm', faces: ['a', 'b'], p: [0, 0, 0], zi: [-1, 3] }, { k: 'm', faces: ['a', 'b'], p: [0, 0, 0], zi: [0.5, 3] },
  { k: 'uv', uv: [1, 'x'] }, { k: 'uv', uv: [1, 2, 3] }, { k: 'il', uv: [[0, 0], [0, 0]] }, { k: 'il', uv: [[0, 0], [1, 1]], item: 'a12', seg: 3 }, { k: 'il', uv: [[0, 0], [1, 1]], item: 'b1', seg: 3 }, { k: 'il', uv: [[0, 0], [1, 1]], item: 'a1', seg: 10000 }, { k: 'il', uv: [[0, 0], [1, 1]], item: 'a0', seg: 1 },
  { k: 'fc', c: [0, 0], r: 0 }, { k: 'fc', c: [0, 0], r: 2, arc: 1 }, { k: 'fb', uv: [[0, 0], [1, 1]], no: 0 }, { k: 'fb', uv: [[0, 0], [1, 1]], no: 99999 }, { k: 'fb', uv: [[0, 0], [1, 1]], no: 100000 },
  { k: 'sk', item: 'a1', i: 11000, uv: [0, 0] }, { k: 'sk', item: 'a1', i: 1005, uv: [0, 0], r: 2 }, { k: 'sk', item: 'a1', i: 1, uv: [0, 0], r: 0 }, { k: 'sk', item: 'a1234567890', i: 1, uv: [0, 0] },
  { k: 'axis', face: 'f', p: [0, 0, 0], o: [0, 0, 0], d: [0, 0, 1], r: 1, ends: [[0, 0, 0], [1, 1, 1]] }, { k: 'axis', face: 'f', p: [0, 0, 0], o: [0, 0, 0], d: [0, 0, 1], r: 1, ends: [[0, 0, 0]] }, { k: 'axis', face: 'f', p: [0, 0, 0], o: [0, 0, 0], d: [0, 0, 1], r: 'x' },
  { k: 'on', faces: ['a', 'b'], p: [0, 0, 0], f: 0.5, last: [1, 2, 3] }, { k: 'on', faces: ['a', 'b'], p: [0, 0, 0], ang: 1, last: [1, 2] }, { k: 'on', faces: ['a', 'b'], p: [0, 0, 0] },
  { k: 'q', faces: ['a', 'b'], p: [0, 0, 0], o: [0, 0, 0], n: [0, 0, 1], r: 1 }, { k: 'l', faces: ['a', 'b'], p: [0, 0, 0], a: [0, 0, 0] },
  { k: 'ring', holes: [r1, r2], o: [0, 0, 0], n: [0, 0, 1], r: 1 }, { k: 'ring', holes: [r1, r2, { k: 'm', faces: ['a', 'b'], p: [0, 0, 0] }], o: [0, 0, 0], n: [0, 0, 1], r: 1 }, { k: 'ring', holes: [r1, r2, r3], o: [0, 0, 0], n: [0, 0, 1], r: 1 },
  { k: 'toString' }, { k: 7 }, [], 'text', undefined];
readIn.forEach((a) => C('readAnchor', { anchor: a === undefined ? '$undefined' : a }, () => A.readAnchor(a)));

// ---- view candidates and picks
const cands = {};
for (const [vn, cut] of [['front', null], ['top', null], ['side', null], ['iso', null], ['front', 5], ['top', 3], ['iso', 1]]) {
  const key = vn + (cut === null ? '' : '@' + cut);
  const cd = A.viewCandidates(ix, views[vn], cut === null ? {} : { cutAt: cut });
  cands[key] = cd;
  C('viewCandidates', { view: vn, cutAt: cut }, () => cd);
}
const covered = { none: null, low: (p) => p[1] < 3, front: (p) => p[2] > 9 };
const uvs = [[10, 3], [10, 6], [0, 0], [20, 6], [12, 5], [10.05, 5.95], [3, 3], [-3, 3], [25, 2], [19.99, 5.99], [5, 0.02], [50, 50], [10, 8], [16.5, 5]];
for (const key of Object.keys(cands)) for (const uv of uvs) {
  const base = A.pickAnchor(cands[key], uv, 0.5);
  C('pickAnchor', { cand: key, uv, tol: 0.5 }, () => base);
  C('pickAnchors', { cand: key, uv, tol: 0.5, covered: 'low' }, () => A.pickAnchors(cands[key], uv, 0.5, undefined, covered.low));
  if (key === 'front' || key === 'iso') {
    C('pickAnchors', { cand: key, uv, tol: 2, want: ['line', 'circle'], covered: 'none' }, () => A.pickAnchors(cands[key], uv, 2, ['line', 'circle']));
    C('pickAnchors', { cand: key, uv, tol: 2, want: ['axis', 'point'], covered: 'front' }, () => A.pickAnchors(cands[key], uv, 2, ['axis', 'point'], covered.front));
    C('pickCarried', { cand: key, uv, tol: 0.3, limit: 8 }, () => A.pickCarried(cands[key], uv, 0.3, 8));
  }
}
// onEdge, onCircle
for (const uv of [[3, 6], [0.1, 6], [10, 6.2], [15, 0.2]]) {
  const hit = A.pickAnchor(cands.front, uv, 1, ['line']);
  C('onEdge', { cand: 'front', uv, tol: 1 }, () => (hit ? A.onEdge(hit) : null));
}
C('onEdge', { hit: 'point' }, () => A.onEdge({ type: 'point' }));
for (const [vn, uv] of [['top', [12, -5]], ['top', [10, -3]], ['front', [10, 6]], ['iso', [8, 2]]]) {
  const hole = A.resolveAnchor(ix, hole1);
  C('onCircle', { view: vn, uv }, () => A.onCircle(hole, views[vn], uv));
}

// ---- segments, drawn lines, flat patterns
const segs = [[0, 0, 10, 0], [10, 0, 10, 10], [10, 10, 0, 10], [0, 10, 0, 0], [3, 3, 6, 6], [6, 6, 8, 6.2], [20, 0, 20, 0]];
for (const [uv, tol] of [[[5, 0.01], 0.05], [[5, 1], 0.05], [[10, 5], 0.2], [[7, 6.1], 0.5], [[-1, -1], 0.05]]) C('uvHolds', { segs, uv, tol }, () => A.uvHolds(segs, uv, tol));
C('uvHolds', { segs: 'default tol' }, () => A.uvHolds(segs, [5, 0.04]));
for (const [uv, tol] of [[[0.2, 0.2], 0.5], [[5, 0.3], 0.5], [[5, 5], 0.5], [[99, 99], 0.5]]) C('snapUv', { segs, uv, tol }, () => A.snapUv(segs, uv, tol));
const items = [{ id: 'a1', kind: 'sketch', view: 'front', shape: 'rect', pts: [[1, 1], [4, 3]] }, { id: 'a2', kind: 'sketch', view: 'front', shape: 'line', pts: [[0, 5], [3, 5], [3, 8]], closed: true }, { id: 'a3', kind: 'sketch', view: 'front', shape: 'circle', pts: [[5, 5], [7, 5]] }, { id: 'a4', kind: 'sketch', view: 'top', shape: 'line', pts: [[0, 0], [1, 1]] }, { id: 'a5', kind: 'note', view: 'front' }, { id: 'a6', kind: 'sketch', view: 'front', shape: 'poly', pts: [[0, 0], [1, 0], [1, 1]], closed: false }, { id: 'a7', kind: 'sketch', view: 'front', shape: 'circle', pts: [[1, 1]] }];
items.forEach((q) => { C('itemSides', { item: q }, () => A.itemSides(q)); C('itemPoints', { item: q }, () => A.itemPoints(q)); });
C('itemSides', { item: null }, () => A.itemSides(null));
C('itemPoints', { item: null }, () => A.itemPoints(null));
for (const [q, i] of [[items[0], 0], [items[0], 2], [items[0], 1000], [items[0], 1003], [items[0], 1004], [items[2], 0], [items[1], 1002], [items[3], 0]]) C('itemPoint', { item: q, i }, () => A.itemPoint(q, i));
for (const [vi, uv, tol, minLen] of [['front', [2.5, 1.1], 0.3, 0], ['front', [3.1, 6.5], 0.3, 0], ['front', [5, 0.1], 0.3, 0], ['front', [4.5, 4.5], 0.3, 0], ['front', [7, 6.05], 0.3, 0], ['front', [7, 6.05], 0.3, 5], ['top', [0.5, 0.5], 0.3, 0], ['front', [50, 50], 0.3, 0], ['front', [9, 0.1], 5, 0]]) C('drawnLineAt', { items, viewId: vi, segs, uv, tol, minLen }, () => A.drawnLineAt(items, vi, segs, uv, tol, minLen));
C('drawnLineAt', { items: null, viewId: 'front', segs, uv: [5, 0.1], tol: 0.3 }, () => A.drawnLineAt(null, 'front', segs, [5, 0.1], 0.3));
const flat = { segs: [{ type: 'line', a: [0, 0], b: [10, 0] }, { type: 'poly', pts: [[10, 0], [10, 10], [0, 10]] }, { type: 'circle', c: [5, 5], r: 1.5 }, { type: 'circle', c: [8, 8], r: 4 }, { type: 'arc', c: [2, 2], r: 1, a0: 10, a1: 100 }, { type: 'arc', c: [2, 8], r: 1, a0: 300, a1: 30 }, { type: 'other' }], slits: [{ a: [1, 1], b: [2, 2] }], bends: [{ a: [0, 5], b: [10, 5], no: 1 }, { a: [3, 0], b: [3, 10] }, { arc: true, a: [0, 0], b: [1, 1] }, { b: [1, 1] }] };
C('flatPartsOf', { flat }, () => A.flatPartsOf(flat));
C('flatPartsOf', { flat: null }, () => A.flatPartsOf(null));
const parts = A.flatPartsOf(flat);
for (const a of [{ k: 'fc', c: [5, 5], r: 1.5 }, { k: 'fc', c: [5.005, 5], r: 1.5 }, { k: 'fc', c: [5.5, 5], r: 1.5 }, { k: 'fc', c: [2, 2], r: 1, arc: true }, { k: 'fc', c: [2, 2], r: 1 }]) C('fcFind', { anchor: a }, () => A.fcFind(parts, a));
for (const a of [{ k: 'fb', uv: [[0, 5], [10, 5]] }, { k: 'fb', uv: [[10, 5], [0, 5]] }, { k: 'fb', uv: [[0, 6], [10, 6]], no: 1 }, { k: 'fb', uv: [[0, 6], [10, 6]] }, { k: 'fb', uv: [[3, 0.005], [3, 10]] }]) C('fbFind', { anchor: a }, () => A.fbFind(parts, a));
C('fcFind', { parts: null }, () => A.fcFind(null, { c: [0, 0], r: 1 }));
for (const want of [undefined, ['point'], ['circle'], ['line'], ['line', 'circle'], ['circle', 'point']]) for (const [uv, tol] of [[[10, 0.1], 0.5], [[5, 6.4], 0.5], [[5.4, 5.2], 0.3], [[5.2, 5], 0.3], [[8, 11.9], 0.5], [[2, 3.05], 0.2], [[3, 5], 0.2], [[3.1, 8], 0.4], [[1.9, 1.1], 0.2], [[40, 40], 0.5], [[2.7, 1.7], 0.3], [[2, 8.9], 0.3]]) C('pickFlat', { segs, items, viewId: 'front', uv, tol, want }, () => A.pickFlat(parts, segs, items, 'front', uv, tol, want));

// ---- bolt circles
const pt = (uv, r, w, id) => ({ uv, r, w, id });
const ringHoles = (n, R, c, r, w) => Array.from({ length: n }, (_, i) => pt([c[0] + R * Math.cos(2 * Math.PI * i / n), c[1] + R * Math.sin(2 * Math.PI * i / n)], r, w, 'h' + i));
const fields = [
  ringHoles(6, 20, [0, 0], 2, 0), ringHoles(3, 10, [5, 5], 1, 0), ringHoles(4, 10, [0, 0], 1, 0),
  [...ringHoles(6, 20, [0, 0], 2, 0), ...ringHoles(5, 10, [0, 0], 2, 0), pt([100, 100], 2, 0, 'far')],
  [...ringHoles(8, 15, [3, 3], 2, 0), ...ringHoles(8, 15, [3, 3], 4, 0).map((h, i) => ({ ...h, id: 'cb' + i })), ...ringHoles(8, 15, [3, 3], 2, 5).map((h, i) => ({ ...h, id: 'b' + i }))],
  [pt([0, 0], 1, 0, 'a'), pt([10, 0], 1, 0, 'b'), pt([20, 0], 1, 0, 'c'), pt([30, 0], 1, 0, 'd')],
  [pt([0, 0], 1, 0, 'a'), pt([10, 0], 1, 0, 'b')],
  [...ringHoles(5, 8, [0, 0], 1, 0), pt([8.5, 0], 1, 0, 'off')],
  ringHoles(5, 8, [0, 0], 1, 0).concat(ringHoles(5, 8, [0, 0], 1, 0)),
  Array.from({ length: 12 }, (_, i) => pt([i * 3, (i % 3) * 3], 1, 0, 'g' + i)),
  [pt([0, 0], 1, 0, 'a'), pt([4, 0], 1, 0, 'b'), pt([4, 4], 1, 0, 'c'), pt([0, 4], 1, 0, 'd')],
  [pt([0, 0], 1, 0, 'a'), pt([4, 0], 1, 0, 'b'), pt([4, 3], 1, 0, 'c'), pt([0, 3], 1, 0, 'd')],
  [],
  ringHoles(210, 50, [0, 0], 0.3, 0).slice(0, 101),
];
fields.forEach((f, i) => {
  C('findRings', { field: i, holes: f }, () => B.findRings(f).map((r) => ({ holes: r.holes.map((h) => h.id), c: r.c, r: r.r })));
  C('findRingsPlain', { field: i, holes: f }, () => B.findRings(f).map((r) => B.plainRing(r)));
});
for (const pts of [[[0, 0], [1, 0], [0, 1]], [[0, 0], [1, 0], [2, 0]], [[0, 0], [1, 0]], [[0, 0], [10, 0], [10, 10], [0, 10]], [[0, 0], [10, 0], [10, 10.5], [0, 10]], [[0, 0], [10, 0], [5, 8]], []]) {
  C('fitCircle', { pts }, () => B.fitCircle(pts));
  C('onOneCircle', { pts }, () => B.onOneCircle(pts));
  C('onOneCircle', { pts, tol: 0.5 }, () => B.onOneCircle(pts, 0.5));
}
C('consts', {}, () => ({ RING_TOL: B.RING_TOL, MAX_RING: B.MAX_RING }));

// the fixture the tests replay
const out = { fixtures: { regen, views, items, flat, segs, ring: { r1, r2, r3 } }, cases };
console.log(JSON.stringify(out));
