// Node oracle for the measuring half of drawing-dims.js (0.17.0): resolveRefs, measureDim, modelShape, dimText, drawDim, drawMark,
// sheetDims, inUnits and the helpers under them (anchorUv, lineUv, edgeDir, dirOfDim, holeInfo, viewSegments, flatParts, ...),
// plus the sketch.js pieces they use (matchSig, isEdgeDim, edgeEnds, ellipseOf). The fixture (a box with holes, a sketch with a
// dimension of every type, extrudes, a fillet and chamfers) is saved in the JSON with the cases, and the Rust test builds the same.
//   node tests/drawing_dims_measure_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_dims_measure_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const A = await import(url('drawing-anchors.js'));
const M = await import(url('drawing-map.js'));
const D = await import(url('drawing-dims.js'));
const S = await import(url('sketch.js'));
const DU = await import(url('drawing-units.js'));

const GROUP = process.argv[3] || 'a';
const GROUPS = { resolveRefs: 'a', measureDim: 'a', anchorUv: 'a', edgeDir: 'a', viewSegments: 'a', flatParts: 'a', holeInfo: 'a', dirOfDim: 'a', project: 'a', matchSig: 'a', isEdgeDim: 'a', edgeEnds: 'a', ellipseOf: 'a', noteAt: 'a', refPoint: 'a', inUnits: 'b', dimText: 'b', drawDim: 'c', drawMark: 'c', sheetDims: 'c' };
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v instanceof Map ? [...v] : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
// long lists of numbers are kept as their count and sum (the Rust test does the same to its answer)
const dig = (x) => {
  if (Array.isArray(x)) return x.map(dig);
  if (x && typeof x === 'object') { const o = {}; for (const [k, v] of Object.entries(x)) o[k] = ['segs', 'fills', 'thin', 'chain', 'round'].includes(k) && Array.isArray(v) ? { n: v.length, sum: v.reduce((a, s) => a + (Array.isArray(s[0]) ? s.flat().reduce((p, q) => p + q, 0) : Array.isArray(s) ? s.reduce((p, q) => p + q, 0) : Object.values(s).flat(2).reduce((p, q) => (typeof q === 'number' ? p + q : p), 0)), 0) } : dig(v); return o; }
  return x;
};
let thrown = 0;
// a case where the JS itself throws (a malformed reference list) is not kept: the Rust answers none for it
const C = (op, args, fn, digest = false) => { const r = run(fn); if (r.err) { thrown++; return; } if (digest && r.ok) r.ok = dig(r.ok); cases.push({ op, args, out: r }); };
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
// ---- the part's own things: a fillet's round edge, a chamfer's bevel edges, and faces
const roundEdge = (name, c, r) => ({ key: ['top', name].sort().join('|'), type: 'circle', a: [c[0] + r, c[1], c[2]], b: [c[0] + r, c[1], c[2]], at: [c[0] - r, c[1], c[2]], faces: [name, 'top'], circ: { c, n: [0, 1, 0], r } });
edges.push(roundEdge('f7.blend:1', [5, Y, 5], 2), roundEdge('f7.blend:2', [15, Y, 5], 4), roundEdge('f7.blend:3', [15, Y, 5], 2));
edges[edges.length - 1].circ.n = [0, 0, 1];
for (const [nm, z] of [['f8.bevel:1', 0], ['f8.bevel:1', 10], ['f9.bevel:1', 0], ['f9.bevel:1', 10], ['fa.bevel:1', 0]]) edges.push({ key: nm + '|top', type: 'line', a: [3, 5, z], b: [3, 5, z + 10 * (z === 0 ? 1 : 1)], at: [3, 5, z + 1], faces: [nm, 'top'] });
edges.push({ key: 'fb.bevel:1|top', type: 'line', a: [3, 5, 0], b: [3, 5, 10], at: [3, 5, 5], faces: ['fb.bevel:1', 'top'] });
edges.push({ key: 'fb.bevel:1|top', type: 'line', a: [4, 5, 0], b: [4, 6, 0], at: [4, 5.5, 0], faces: ['fb.bevel:1', 'top'] });
for (const nm of ['f8.bevel:1', 'f9.bevel:1', 'fa.bevel:1', 'fb.bevel:1']) faces.push({ name: nm, type: 'plane', at: [3, 5, 5] });
faces.push({ name: 'blank', type: 'plane' }, { type: 'plane' });
const frame = (n, x, y) => ({ o: [0, 0, 0], x, y, n });
const frames = new Map([['f1', frame([0, 0, 1], [1, 0, 0], [0, 1, 0])], ['f5', frame([0, 0, 1], [1, 0, 0], [0, 1, 0])], ['f3', frame([0, 1, 0], [1, 0, 0], [0, 0, -1])], ['f4', frame([0, 1, 0], [0.6, 0, -0.8], [0.8, 0, 0.6])]]);
const regen = { edges, faces, frames };
const pnt = (id, x, y) => ({ id, type: 'point', x, y });
const lin = (id, a, b) => ({ id, type: 'line', p1: a, p2: b });
const sk1 = { seq: 40, entities: [pnt('p1', 0, 0), pnt('p2', 20, 0), pnt('p3', 20, 10), pnt('p4', 0, 10), lin('l1', 'p1', 'p2'), lin('l2', 'p2', 'p3'), lin('l3', 'p3', 'p4'), lin('l4', 'p4', 'p1'),
  pnt('p5', 10, 5), { id: 'c1', type: 'circle', c: 'p5', r: 3 }, pnt('p6', 30, 5), pnt('p7', 33, 5), pnt('p8', 30, 8), { id: 'a1', type: 'arc', c: 'p6', s: 'p7', e: 'p8' },
  pnt('p9', 50, 5), pnt('p10', 56, 5), { id: 'e1', type: 'ellipse', c: 'p9', m: 'p10', r: 3 }, pnt('p11', 60, 0), pnt('p12', 62, 8), { id: 'q1', type: 'conic', p0: 'p11', a: 'p12', p1: 'p10' }],
  constraints: [] };
let kn = 1;
const K = (type, refs, extra = {}) => { const c = { id: 'k' + kn++, type, refs, value: extra.value ?? 5, ...extra }; sk1.constraints.push(c); return c.id; };
const ks = {
  dist: K('distance', ['p1', 'p2'], { value: 20 }), hdist: K('hdistance', ['p1', 'p3'], { value: 20 }), vdist: K('vdistance', ['p1', 'p3'], { value: 10 }), rad: K('radius', ['c1'], { value: 3 }), dia: K('diameter', ['c1'], { value: 6, tol: { plus: 0.1, minus: -0.1 }, dec: 2 }),
  ang: K('angle', ['l1', 'l2'], { value: 90 }), major: K('major', ['e1'], { value: 6 }), minor: K('minor', ['e1'], { value: 3 }), off: K('offset', ['l1', 'l3'], { value: 10 }),
  pr: K('distance', ['p1', 'c1'], { value: 10, side: ['center', 'near'] }), pr_far: K('distance', ['p1', 'c1'], { value: 10, side: ['center', 'far'] }), lr: K('distance', ['l1', 'c1'], { value: 3, side: ['center', 'far'], sign: 1 }), lr2: K('distance', ['l1', 'c1'], { value: 3, side: ['center', 'near'] }),
  rr: K('distance', ['c1', 'a1'], { value: 20, side: ['near', 'far'] }), hpr: K('hdistance', ['p1', 'c1'], { value: 10, side: ['center', 'near'], sign: -1 }), vrr: K('vdistance', ['c1', 'a1'], { value: 0, side: ['far', 'far'] }), vpr: K('vdistance', ['p1', 'c1'], { value: 5, side: ['center', 'center'] }),
  pl: K('distance', ['p3', 'l1'], { value: 10 }), one: K('distance', ['l1'], { value: 20 }), ll: K('distance', ['l1', 'l3'], { value: 10 }), hone: K('hdistance', ['l1'], { value: 20 }), vone: K('vdistance', ['l2'], { value: 10 }), drv: K('distance', ['p1', 'p3'], { value: 22.3, driven: true, tol: { upper: 0.2, lower: -0.1 } }),
  arad: K('radius', ['a1'], { value: 3, tol: { plus: 0.05, minus: -0.05 } }), coin: K('coincident', ['p1', 'p5']), same: K('distance', ['p1', 'p1']), bad_refs: K('distance', ['p1', 'zz']), selfc: K('distance', ['c1', 'c1']), cc: K('distance', ['c1', 'c1']),
  hdd: K('hdistance', ['p2', 'p4'], { value: 20 }), vdd: K('vdistance', ['p4', 'p2'], { value: 10 }),
};
// the two frames used by dimensions in other planes
const rect = { seq: 20, entities: [pnt('r1', 0, 0), pnt('r2', 8, 0), pnt('r3', 8, 4), pnt('r4', 0, 4), lin('ra', 'r1', 'r2'), lin('rb', 'r2', 'r3'), lin('rc', 'r3', 'r4'), lin('rd', 'r4', 'r1')], constraints: [] };
const features = [
  { id: 'f1', type: 'sketch', name: 'Sketch1', sketch: sk1 },
  { id: 'f5', type: 'sketch', name: 'Rect', sketch: rect },
  { id: 'f6', type: 'extrude', name: 'Boss', sketch: 'f5', depth: 7 },
  { id: 'f6a', type: 'extrude', name: 'Mid', sketch: 'f5', depth: 6, end: 'mid' },
  { id: 'f6b', type: 'extrude', name: 'Cut', sketch: 'f5', depth: 4, op: 'cut', reverse: true },
  { id: 'f6c', type: 'extrude', name: 'Two', sketch: 'f5', depth: 4, two: true },
  { id: 'f6d', type: 'extrude', name: 'Through', sketch: 'f5', depth: 4, end: 'through' },
  { id: 'f6e', type: 'extrude', name: 'NoSk', sketch: 'f1', depth: 4 },
  { id: 'f7', type: 'fillet', name: 'Fillet1', r: 2 }, { id: 'f7w', type: 'fillet', name: 'FilletW', r: 2, by: 'width' }, { id: 'f7f', type: 'fillet', name: 'FilletF', r: 2, full: [1] },
  { id: 'f8', type: 'chamfer', name: 'Chamfer1', mode: 'two', d: 1, d2: 2 }, { id: 'f9', type: 'chamfer', name: 'Chamfer2', mode: 'angle', d: 1.5, angle: 30 }, { id: 'fa', type: 'chamfer', name: 'Chamfer3', d: 0.75 },
  { id: 'fb', type: 'chamfer', name: 'Chamfer4', d: 0.5 }, { id: 'fs', type: 'extrude', name: 'Off', sketch: 'f5', depth: 3, suppressed: true },
];
const items = [{ id: 'a1', view: 'front', kind: 'sketch', shape: 'poly', pts: [[1, 1], [9, 1], [9, 6]] }, { id: 'a2', view: 'front', kind: 'sketch', shape: 'circle', pts: [[5, 3], [7, 3]] }, { id: 'a3', view: 'front', kind: 'sketch', shape: 'rect', pts: [[2, 2], [8, 6]] }, { id: 'a4', view: 'top', kind: 'sketch', shape: 'poly', pts: [[1, 1], [9, 1]] }];
const part = { features, drawing: { items } };
const holes = [
  { o: [10, Y, 5], d: [0, -1, 0], dia: 4, callout: 'Ø4 THRU', feature: 'Hole1', words: true },
  { o: [3, Y, 3], d: [0, -1, 0], dia: 1, callout: 'Ø1 THRU', feature: 'Hole2', words: true },
  { o: [3, Y, 7], d: [0, -1, 0], dia: 1, callout: 'Ø1 THRU', feature: 'Hole2', words: true },
  { o: [7, Y, 2], d: [0, -1, 0], dia: 1, callout: 'Ø1 THRU\n2 far', feature: 'Hole3' },
];
const jsHoles = holes.map((h) => ({ ...h, words: h.words ? (len) => 'W' + len(h.dia) : undefined }));
const regenJson = { edges, faces, frames: Object.fromEntries(frames) };
const model = D.dimModel(part, regen, jsHoles);

// ---- the views
const bF = { right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] }, bT = { right: [1, 0, 0], up: [0, 0, -1], dir: [0, 1, 0] }, bS = { right: [0, 0, -1], up: [0, 1, 0], dir: [1, 0, 0] };
const bI = { right: [Math.SQRT1_2, 0, -Math.SQRT1_2], up: [-0.40824829046386296, 0.8164965809277259, -0.40824829046386296], dir: [0.5773502691896258, 0.5773502691896258, 0.5773502691896258], turned: true };
const bx = { u0: -5, v0: -5, u1: 70, v1: 15 };
const mapDefs = [
  { id: 'front', x: 20, y: 30, s: 1, box: bx, basis: bF, kind: 'front' }, { id: 'top', x: 20, y: 80, s: 0.5, box: bx, basis: bT, kind: 'top' }, { id: 'side', x: 120, y: 30, s: 2, box: bx, basis: bS, kind: 'right' },
  { id: 'iso', x: 20, y: 140, s: 1, box: bx, basis: bI, kind: 'iso' }, { id: 'flat', x: 5, y: 5, s: 1.5, box: bx, kind: 'flat' }, { id: 'brk', x: 0, y: 0, s: 1, box: bx, basis: bF, kind: 'front', breaks: [{ axis: 'u', from: 22, to: 40 }] },
  { id: 'det', x: 7, y: 9, s: 3, box: bx, basis: bF, kind: 'detail', parent: 'front' }, { id: 'turn', x: 10, y: 10, s: 1, box: bx, basis: { ...bF, turned: true }, kind: 'front' },
];
const maps = Object.fromEntries(mapDefs.map((e) => [e.id, M.viewMap(e)]));
const segs0 = [[0, 0, 20, 0], [20, 0, 20, 6], [20, 6, 0, 6], [0, 6, 0, 0], [3, 3, 9, 3]];
const dataJson = { views: { front: { visible: segs0, hidden: [[1, 1, 2, 2]], cut: [[5, 5, 6, 6]] }, top: { visible: [[0, 0, 20, 0], [20, 0, 20, 10]], hidden: [] } }, flatSegs: [[0, 0, 30, 0], [30, 0, 30, 20]],
  flat: { segs: [{ type: 'line', a: [0, 0], b: [30, 0] }, { type: 'circle', c: [10, 10], r: 2 }, { type: 'arc', c: [20, 10], r: 3, a0: 0, a1: 90 }, { type: 'poly', pts: [[0, 0], [5, 5], [5, 9]] }], slits: [{ a: [1, 1], b: [3, 1] }], bends: [{ a: [15, 0], b: [15, 20], no: 1 }, { a: [18, 0], b: [18, 20], no: 2 }, { a: [0, 4], b: [5, 4], arc: true }] } };
const data = JSON.parse(JSON.stringify(dataJson));
data.flatSegs = dataJson.flatSegs;
const fixture = { part, regen: regenJson, holes, maps: mapDefs, data: dataJson };
const dimDefsRef = () => fixture;

const ring = (hs) => ({ k: 'ring', holes: hs, o: [5, Y, 4], n: [0, 1, 0], r: 3 });
const cAnchor = (name, c, r, p) => ({ k: 'c', faces: ['top', name], p: p || [c[0] - r, c[1], c[2]], o: c, n: [0, 1, 0], r });
const hole1 = cAnchor('hole.wall', [10, Y, 5], 2), r1 = cAnchor('r1.wall', [3, Y, 3], 0.5), r2 = cAnchor('r2.wall', [3, Y, 7], 0.5), r3 = cAnchor('r3.wall', [7, Y, 2], 0.5);
// ---- anchors as a dimension keeps them
const edgeA = (faces, a, b) => ({ k: 'l', faces, p: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2], a, b });
const V1 = { k: 'v', faces: ['top', 'front', 'right'], p: [20, 6, 10] }, V2 = { k: 'v', faces: ['left', 'front', 'top'], p: [0, 6, 10] }, V3 = { k: 'v', faces: ['left', 'back', 'bottom'], p: [0, 0, 0] }, VGONE = { k: 'v', faces: ['nope', 'front', 'top'], p: [1, 1, 1] };
const L1 = edgeA(['front', 'top'], [0, 6, 10], [20, 6, 10]), L2 = edgeA(['right', 'front'], [20, 0, 10], [20, 6, 10]), L3 = edgeA(['left', 'top'], [0, 6, 0], [0, 6, 10]), L4 = edgeA(['left', 'back'], [0, 0, 0], [0, 6, 0]), LGONE = edgeA(['nope', 'top'], [0, 6, 0], [5, 6, 0]);
const MID = { k: 'm', faces: ['front', 'top'], p: [10, 6, 10] };
const Q1 = { ...hole1, k: 'q', side: [1, 0, 0] }, Q2 = { ...hole1, k: 'q', side: [-1, 0, 0] }, Q3 = { ...hole1, k: 'q', side: [0, 0, 1] };
const AX = { k: 'axis', face: 'hole.wall', p: [12, 3, 5], o: [10, 0, 5], d: [0, 1, 0], r: 2 }, AX2 = { k: 'axis', face: 'thr.wall', p: [5, 4, 5], o: [5, 1, 5], d: [0, 0, 1], r: 3 };
const RING = ring([r1, r2, r3]);
const UV1 = { k: 'uv', uv: [3, 3] }, UV2 = { k: 'uv', uv: [9, 3] }, UVBAD = { k: 'uv', uv: [50, 50] }, IL = { k: 'il', uv: [[0, 0], [20, 0]] }, IL2 = { k: 'il', uv: [[0, 0], [0, 6]] }, ILI = { k: 'il', item: 'a1', seg: 1, uv: [[9, 1], [9, 6]] }, ILI2 = { k: 'il', item: 'a1', seg: 0, uv: [[1, 1], [9, 1]] }, ILGONE = { k: 'il', item: 'a1', seg: 9, uv: [[0, 0], [1, 1]] };
const SK1 = { k: 'sk', item: 'a1', i: 0, uv: [1, 1] }, SK2 = { k: 'sk', item: 'a1', i: 2, uv: [9, 6] }, SKC = { k: 'sk', item: 'a2', i: 0, uv: [5, 3], r: 2 }, SKGONE = { k: 'sk', item: 'zz', i: 0, uv: [1, 1] }, SKMID = { k: 'sk', item: 'a3', i: 1000, uv: [5, 2] };
const FC = { k: 'fc', c: [10, 10], r: 2 }, FC2 = { k: 'fc', c: [20, 10], r: 3, arc: true }, FCGONE = { k: 'fc', c: [0, 0], r: 9 }, FB = { k: 'fb', uv: [[15, 0], [15, 20]], no: 1 }, FB2 = { k: 'fb', uv: [[18, 0], [18, 20]], no: 2 }, FBGONE = { k: 'fb', uv: [[1, 1], [2, 2]], no: 7 };

const dimDefs = [];
const D_ = (id, type, refs, extra = {}) => dimDefs.push({ id, view: 'front', type, refs, off: [5, 5], ...extra });
for (const ty of ['h', 'v', 'aligned']) {
  D_('pp-' + ty, ty, [V1, V2]); D_('pg-' + ty, ty, [V1, VGONE]); D_('mp-' + ty, ty, [MID, V3]); D_('l1-' + ty, ty, [L1]); D_('lg-' + ty, ty, [LGONE]); D_('lv-' + ty, ty, [L1, V3]); D_('vl-' + ty, ty, [V3, L1]); D_('ll-' + ty, ty, [L1, L4]);
  D_('cl-' + ty, ty, [hole1, L1]); D_('lc-' + ty, ty, [L3, hole1]); D_('cc-' + ty, ty, [hole1, r1]); D_('cv-' + ty, ty, [hole1, V1]); D_('qq-' + ty, ty, [Q1, Q2]); D_('qq3-' + ty, ty, [Q1, Q3]); D_('ax-' + ty, ty, [AX, V1]);
  D_('uv-' + ty, ty, [UV1, UV2]); D_('uvbad-' + ty, ty, [UV1, UVBAD]); D_('il-' + ty, ty, [IL]); D_('il2-' + ty, ty, [ILI]); D_('ilp-' + ty, ty, [ILI2, UV2]); D_('ilil-' + ty, ty, [IL, IL2]); D_('ilgone-' + ty, ty, [ILGONE]);
  D_('sk-' + ty, ty, [SK1, SK2]); D_('skc-' + ty, ty, [SKC, SK1]); D_('skgone-' + ty, ty, [SKGONE, SK1]); D_('fc-' + ty, ty, [FC, FC2]); D_('fb-' + ty, ty, [FB]); D_('fbfb-' + ty, ty, [FB, FB2]); D_('fcfb-' + ty, ty, [FC, FB]); D_('fbgone-' + ty, ty, [FBGONE]); D_('fcgone-' + ty, ty, [FCGONE, FC]);
  for (const tan of ['near', 'far']) { D_('cl-' + ty + tan, ty, [hole1, L2], { tan }); D_('cc-' + ty + tan, ty, [hole1, r1], { tan }); D_('lc-' + ty + tan, ty, [L1, r2], { tan }); D_('cc2-' + ty + tan, ty, [r1, r3], { tan }); D_('qc-' + ty + tan, ty, [Q1, hole1], { tan }); }
}
D_('ang-ll', 'angle', [L1, L2]); D_('ang-ll2', 'angle', [L1, L3]); D_('ang-3', 'angle', [V3, V1, V2]); D_('ang-3b', 'angle', [UV1, UV2, { k: 'uv', uv: [3, 5] }]); D_('ang-ax', 'angle', [AX2, L1]); D_('ang-il', 'angle', [IL, IL2]); D_('ang-ili', 'angle', [ILI, ILI2]); D_('ang-bad', 'angle', [V1, L1]);
D_('ang-fb', 'angle', [FB, FB2]); D_('ang-gone', 'angle', [L1, LGONE]); D_('ang-axpt', 'angle', [AX, L1]);
for (const ty of ['radius', 'diameter', 'callout']) { D_(ty + '1', ty, [hole1]); D_(ty + '2', ty, [r1], { dec: 3, last: { text: 'old' } }); D_(ty + 'g', ty, [{ ...hole1, faces: ['top', 'nope'] }], { last: { text: '3× Ø2' }, dec: 1 }); D_(ty + 'sk', ty, [SKC]); D_(ty + 'fc', ty, [FC]); D_(ty + 'fc2', ty, [FC2]); D_(ty + 'v', ty, [V1]); D_(ty + 'r3', ty, [r3]); D_(ty + 'sk0', ty, [SK1]); }
for (const sq of [false, true]) { D_('al-' + sq, 'along', [V1, V3], { dir: { ref: L1, square: sq } }); D_('al2-' + sq, 'along', [V1, V3], { dir: { ref: L2, square: sq } }); D_('al3-' + sq, 'along', [UV1, UV2], { dir: { ref: IL2, square: sq } }); D_('al4-' + sq, 'along', [V1, V3], { dir: { ref: LGONE, square: sq } }); D_('al5-' + sq, 'along', [V1, MID], { dir: { ref: L3, square: sq } }); }
D_('al-none', 'along', [V1, V3]);
for (const k of Object.keys(ks)) D_('mk-' + k, 'model', [], { src: { f: 'f1', k: ks[k] }, last: { text: 'was 5', at: [3, 4], value: 5 } });
for (const src of [{ f: 'f6', field: 'depth' }, { f: 'f6a', field: 'depth' }, { f: 'f6b', field: 'depth' }, { f: 'f6c', field: 'depth' }, { f: 'f6d', field: 'depth' }, { f: 'f6e', field: 'depth' }, { f: 'fs', field: 'depth' }, { f: 'f7', field: 'r' }, { f: 'f7w', field: 'r' }, { f: 'f7f', field: 'r' }, { f: 'f8', field: 'chamfer' }, { f: 'f9', field: 'chamfer' }, { f: 'fa', field: 'chamfer' }, { f: 'fb', field: 'chamfer' }, { f: 'f7', field: 'chamfer' }, { f: 'f8', field: 'r' }, { f: 'zz', field: 'r' }, { f: 'f1', k: 'nope' }, { f: 'f6', k: 'k1' }, { f: 'f1', field: 'other' }]) D_('ms-' + src.f + src.field + (src.k || ''), 'model', [], { src, last: { text: 'old', at: [1, 2], value: 7 } });
D_('ms-nolast', 'model', [], { src: { f: 'zz', field: 'r' } });
D_('bad-type', 'wobble', [V1, V2]);

const gj = (g) => (g ? { ...g, hole: g.hole ? { callout: g.hole.callout, count: g.hole.count, feature: g.hole.feature, dia: g.hole.dia } : g.hole } : g);
const mapIds = Object.keys(maps);
const measured = [];
let nd = 0;
for (const dm of dimDefs) {
  nd++;
  const views = dm.type === 'model' ? ['front', 'side', 'top'] : dm.type === 'callout' || dm.type === 'radius' || dm.type === 'diameter' ? ['front', 'top', 'flat'] : mapIds;
  for (const vn of views) {
    const m = { ...dm, view: vn };
    const mp = maps[vn];
    if (nd % 3 === 0 && ['front', 'top', 'flat', 'det'].includes(vn)) C('resolveRefs', { dim: dm.id, map: vn }, () => D.resolveRefs(m, model, mp, data));
    const g = (() => { try { return D.measureDim(m, model, mp, data); } catch (e) { return undefined; } })();
    C('measureDim', { dim: dm.id, map: vn }, () => { const x = D.measureDim(m, model, mp, data); return x === null ? { $null: 1 } : gj(x); });
    if (g) measured.push({ m, vn, g });
  }
}
// the small ones
for (const vn of ['front', 'top', 'iso', 'flat', 'det']) for (const a of [V1, V3, MID, L1, hole1, Q1, AX, AX2, UV1, IL, FC, FB, SK1, ILI]) {
  const res = ['uv', 'il', 'sk', 'fc', 'fb'].includes(a.k) ? { ...a } : A.resolveAnchor(model.ix, a, maps[vn].basis?.dir || null);
  C('anchorUv', { map: vn, a: res, was: a }, () => D.anchorUv(maps[vn], res, a));
  C('anchorUv', { map: vn, a: null, was: a }, () => D.anchorUv(maps[vn], null, a));
  if (['l', 'il', 'fb', 'axis'].includes(a.k) || a.k === 'l') for (const sq of [false, true]) C('edgeDir', { map: vn, a: res, was: a, square: sq }, () => D.edgeDir(maps[vn], res, a, sq));
}
for (const vn of mapIds) { C('viewSegments', { map: vn, view: 'front' }, () => D.viewSegments(data, 'front', maps[vn])); C('viewSegments', { map: vn, view: 'nope' }, () => D.viewSegments(data, 'nope', maps[vn])); }
C('flatParts', {}, () => D.flatParts(JSON.parse(JSON.stringify(dataJson))));
C('flatParts', { none: 1 }, () => D.flatParts({ views: {} }));
for (const a of [hole1, r1, r2, r3, { ...hole1, o: [10, 6, 5.5] }, { ...hole1, n: [1, 0, 0] }]) for (const vn of ['front', 'top', null]) C('holeInfo', { a, view: vn }, () => { const x = D.holeInfo(model, a, vn ? maps[vn].basis : null); return x === null ? { $null: 1 } : { callout: x.callout, count: x.count, feature: x.feature, dia: x.dia, words: !!x.words }; });
C('holeInfo', { none: 1 }, () => { const m2 = D.dimModel(part, regen, []); return D.holeInfo(m2, hole1, null) ?? { $null: 1 }; });
for (const vn of ['front', 'top']) for (const dm of dimDefs.filter((d) => d.type === 'along').slice(0, 4)) { const m = { ...dm, view: vn }; C('dirOfDim', { dim: dm.id, map: vn }, () => D.dirOfDim(m, model, maps[vn], data)); }
C('uvOfPoint', {}, () => 0);
cases.pop();
for (const vn of ['front', 'top', 'flat']) for (const p of [[1, 2, 3], [0, 0, 0]]) C('project', { map: vn, p }, () => maps[vn].project(p));
// sketch.js pieces
const skc = (type, refs, extra = {}) => ({ type, refs, ...extra });
for (const [type, refs] of [['distance', ['p1', 'p2']], ['distance', ['c1', 'p1']], ['distance', ['p1', 'c1']], ['distance', ['l1', 'c1']], ['distance', ['c1', 'a1']], ['distance', ['c1', 'c1']], ['hdistance', ['p1', 'c1']], ['vdistance', ['c1', 'a1']], ['hdistance', ['l1', 'c1']], ['radius', ['c1']], ['radius', ['e1']], ['major', ['e1']], ['major', ['c1']], ['angle', ['l1', 'l2']], ['angle', ['l1', 'c1']], ['offset', ['l1', 'l3']], ['offset', ['c1', 'a1']], ['distance', ['q1', 'p1']], ['distance', ['p1', 'zz']], ['distance', ['p1', 'p1']], ['distance', ['O', 'c1']], ['distance', ['p1']], ['distance', []]]) {
  C('matchSig', { type, refs }, () => { const r = S.matchSig(sk1, type, refs); return r === null ? { $null: 1 } : r; });
  C('isEdgeDim', { type, sig: (S.matchSig(sk1, type, refs) || {}).sig || '' }, () => S.isEdgeDim(type, (S.matchSig(sk1, type, refs) || {}).sig || ''));
}
for (const id of Object.values(ks)) { const c = sk1.constraints.find((x) => x.id === id); C('edgeEnds', { id }, () => S.edgeEnds(sk1, c) ?? { $null: 1 }); }
for (const e of ['e1', 'q1']) if (e === 'e1') C('ellipseOf', { id: e }, () => S.ellipseOf(sk1, S.byId(sk1, e)));
for (const sg of [[], ['near'], ['far', 'near']]) for (const sign of [undefined, 1, -1]) for (const r of [['l1', 'c1'], ['p1', 'c1'], ['c1', 'a1']]) for (const type of ['distance', 'hdistance', 'vdistance']) {
  const c = { id: 'kx', type, refs: r, side: sg.length ? sg : undefined, sign, value: 1 };
  C('edgeEnds', { c }, () => S.edgeEnds(sk1, c) ?? { $null: 1 });
}

// ---- figures and drawn dimensions
const unitSets = [undefined, { unit: 'in', style: 'fraction', step: 16 }, { unit: 'in' }, { unit: 'ft' }, { unit: 'cm', dual: true }, { unit: 'in', dual: true, style: 'fraction', step: 8 }, { unit: 'own', name: 'span', mark: 'sp', mm: 25 }, { unit: 'ftin', style: 'fraction', step: 16 }, { unit: 'm' }];
const ruleSets = [{}, { standard: 'asme' }, { decimal: 'comma', zeros: 'trim' }, { dimText: 'level' }, { standard: 'asme', dimText: 'level', zeros: 'trim', decimal: 'comma' }];
const tols = [undefined, { kind: 'sym', v: 0.1 }, { kind: 'dev', plus: 0.2, minus: -0.1 }, { kind: 'limits', plus: 0.05, minus: -0.02 }, { kind: 'fit', code: 'H7' }, { kind: 'limits', plus: -0.1, minus: 0.3 }, { kind: 'dev', plus: 0, minus: 0 }];
const extras = [{}, { off: [-8, 12] }, { off: [0, 0] }, { dec: 2, basic: true }, { pre: '4X', post: 'TYP', paren: true }, { ext1: 'hide', ext2: 'hide', end1: 'dot', end2: 'slash' }, { end: 'open', off: [30, -3] }, { basic: true, pre: 'A', post: 'B', dec: 1 }, { dec: 0 }, { off: [-40, 2], end1: 'none' }];
let ix_ = 0;
const pick = (list) => list[ix_++ % list.length];
const sample = measured.filter(({ g }) => g);
const byShape = {};
for (const s of sample) (byShape[s.g.shape] ||= []).push(s);
for (const [shape, list] of Object.entries(byShape)) {
  const take = list.filter((_, i) => i % (shape === 'linear' ? 12 : 5) === 0);
  for (const { m, vn, g } of take) {
    const mm = { ...m, ...pick(extras), tol: pick(tols) };
    if (mm.tol === undefined) delete mm.tol;
    const drawing = { units: pick(unitSets), ...pick(ruleSets) };
    if (drawing.units === undefined) delete drawing.units;
    const mapm = maps[vn];
    const gg = D.inUnits(drawing, mm, { ...g });
    if (gg) { gg.rules = D.__rules ? D.__rules : DU.dimRules(drawing, 'en'); if (gg.ntl) gg.ntlWord = shape === 'angle' ? 'ANG' : 'LEN'; }
    const h = pick([3.5, 3.5, 5, 2.2]);
    const ext = Object.fromEntries(Object.entries(mm).filter(([k]) => !(k in m) || JSON.stringify(m[k]) !== JSON.stringify(mm[k])));
    C('inUnits', { dim: m.id, map: vn, ext, drawing }, () => gj(D.inUnits(drawing, mm, g)));
    C('dimText', { dim: m.id, map: vn, ext, drawing }, () => { const x = gg ? { ...gg } : { ...g }; if (x.shape === 'angle') x.value ??= 41.2; return D.dimText(mm, x); });
    C('drawDim', { dim: m.id, map: vn, ext, drawing, height: h }, () => D.drawDim(mm, gg || g, mapm, h, { dimEnd: 'arrow' }, drawing) ?? { $null: 1 }, true);
  }
}
// dimension text: the words alone, with every kind of tolerance, unit and rule
let rot = 0;
for (const tol of tols) for (const units of unitSets) for (const [shape, extra] of [['linear', {}], ['linear', { dia: true }], ['radial', { mode: 'radius' }], ['radial', { mode: 'diameter' }], ['angle', {}], ['linear', { driven: true }], ['linear', { lost: true }]]) {
  const rules = [{}, { standard: 'asme' }, { decimal: 'comma', zeros: 'trim' }][rot++ % 3];
  if (rot % 2) continue;
  const g0 = { shape, value: shape === 'angle' ? 37.5 : 12.7, ...extra, lost: !!extra.lost };
  const mm = { type: shape === 'angle' ? 'angle' : shape === 'radial' ? extra.mode : 'h', ...(tol ? { tol } : {}) };
  const drawing = { ...(units ? { units } : {}), ...rules };
  const g = D.inUnits(drawing, mm, { ...g0 });
  const gg = g ? { ...g } : { ...g0 };
  gg.rules = DU.dimRules(drawing, 'en');
  C('dimText', { dim: mm, drawing, g: g0 }, () => D.dimText(mm, gg));
}
// marks
const markDefs = [];
const MK = (id, kind, refs, extra = {}) => markDefs.push({ id, view: 'front', kind, refs, ...extra });
MK('c1', 'center', [hole1]); MK('c2', 'center', [r1], { past: 4 }); MK('c3', 'center', [hole1, r1]); MK('cg', 'center', [{ ...hole1, faces: ['top', 'nope'] }]); MK('l1', 'line', [hole1, r1]); MK('l2', 'line', [UV1, UV2], { past: 1 }); MK('l3', 'line', [V1, V2]); MK('l4', 'line', [hole1, UVBAD]);
MK('b1', 'boltCircle', [RING]); MK('b2', 'boltCircle', [RING], { past: 3 }); MK('b3', 'boltCircle', [{ ...RING, holes: [r1, r2] }]); MK('a1', 'axis', [AX]); MK('a2', 'axis', [AX], { past: 0 }); MK('a3', 'axis', [AX2]); MK('a4', 'axis', [hole1]);
const sets = [undefined, { past: 5 }, { cross: 1 }, { cross: 6, pattern: [10, 2, 2, 2] }, { past: 0, cross: 4 }, { pattern: [8, 3, 1, 1] }];
for (const mk of markDefs) for (const vn of ['front', 'top', 'flat', 'iso']) for (const set of sets.filter((_, i) => (i + markDefs.indexOf(mk)) % 3 === 0)) {
  const m = { ...mk, view: vn };
  C('drawMark', { mark: mk.id, map: vn, set: set === undefined ? { $none: 1 } : set }, () => { const res = D.resolveRefs(m, model, maps[vn], data); const round = []; const segs = D.drawMark(m, res, maps[vn], set ?? null, round); return { segs, round }; }, true);
}
// whole sheets
const mksh = (extra = {}) => ({ dims: dimDefs.filter((d) => d.view === 'front' && !['model'].includes(d.type)).slice(0, 60).map((d, i) => ({ ...d, view: ['front', 'top', 'iso', 'side'][i % 4], ...(i % 7 === 0 ? { color: '#ff0000' } : {}), ...(i % 5 === 0 ? { th: 5 } : {}), ...(i % 6 === 0 ? { basic: true, tol: { kind: 'sym', v: 0.1 } } : {}) })), marks: markDefs.map((m, i) => ({ ...m, view: ['front', 'top'][i % 2] })), ...extra });
const sheets = [mksh(), mksh({ units: { unit: 'in', style: 'fraction', step: 16 }, standard: 'asme', textHeight: 3 }), mksh({ centers: { past: 4, cross: 2 }, dimEnd: 'dot' }), { dims: dimDefs.filter((d) => d.type === 'model').map((d) => ({ ...d, view: 'front' })), marks: [] }];
sheets.forEach((drawing, i) => C('sheetDims', { sheet: i }, () => { const r = D.sheetDims(drawing, maps, data, model, i === 1 ? { length: 'NTL', angle: 'NTLA' } : null, i === 2 ? { dimEnd: 'slash' } : null); return { ...r, boxes: [...r.boxes], colored: r.colored ? [...r.colored] : undefined }; }, true));
C('noteAt', {}, () => 0);
cases.pop();
for (const note of [{ at: [1, 2] }, { at: [1, 2], ref: V1 }, { at: [1, 2], ref: VGONE }]) for (const vn of ['front', 'flat']) C('noteAt', { note, map: vn }, () => D.noteAt(note, model, maps[vn]));
C('noteAt', { note: { at: [1, 2], ref: V1 }, map: 'front', nomodel: true }, () => D.noteAt({ at: [1, 2], ref: V1 }, null, maps.front));
C('refPoint', {}, () => 0);
cases.pop();
for (const { m, vn, g } of sample.filter((_, i) => i % 9 === 0)) C('refPoint', { dim: m.id, map: vn }, () => D.refPoint(g, maps[vn]));

console.error('thrown (not kept):', thrown);
process.stdout.write(JSON.stringify({ fixture: { ...fixture, dims: dimDefs, marks: markDefs, sheets }, cases: cases.filter((c) => GROUPS[c.op] === GROUP) }));
