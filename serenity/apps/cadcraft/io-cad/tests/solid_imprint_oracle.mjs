// Oracle for solid_imprint.rs: runs the 0.17.0 JavaScript on the inputs below and prints the JSON the Rust test compares with.
//   node solid_imprint_oracle.mjs <app dir> > data/solid_imprint_oracle.json
// <app dir> is the CadCraft 0.17.0 app folder (the one holding solid-imprint.js). The inner (not exported) functions are reached
// through a copy of the module with an export line added, written next to this script's temp folder.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const APP = process.argv[2];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'si-'));
let src = fs.readFileSync(path.join(APP, 'solid-imprint.js'), 'utf8').replace(/from '\.\//g, `from '${APP}/`);
src += '\nexport { clip, clipEdges, straighten, circleFit, ellipseFit, shapesOf, chains, sections, joinSegments, planesOf, closedDef, splitDef, maxTurn, newellN, planeFor, curvedFaces };\n';
const copy = path.join(tmp, 'si.mjs');
fs.writeFileSync(copy, src);
const SI = await import(copy);
const { Model3D, makePrism, makeBox, makeCylinder } = await import(path.join(APP, 'model3d.js'));
const { faceArea } = await import(path.join(APP, 'm3d/model.js'));

const fx = (v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v);
const J = (o) => JSON.parse(JSON.stringify(o, (k, v) => fx(v)));
const sumPts = (P) => ({ n: P.length, first: P[0], last: P[P.length - 1], sum: P.reduce((s, p) => s.map((x, i) => x + p[i]), [0, 0, 0]) });
const serShape = (s) => {
  if (s.type === 'line') return { type: 'line', a: s.a, b: s.b };
  if (s.type === 'circle') return { type: 'circle', c: s.c, r: s.r, n: s.n };
  if (s.type === 'arc') return { type: 'arc', c: s.c, r: s.r, n: s.n, a: s.a, m: s.m, b: s.b };
  if (s.type === 'ellipse') return { type: 'ellipse', c: s.c, major: s.major, n: s.n, ratio: s.ratio, closed: s.closed, pts: sumPts(s.pts), params: { n: s.params.length, sum: s.params.reduce((a, b) => a + b, 0) } };
  return { type: 'spline', n: s.n, closed: s.closed, pts: sumPts(s.pts) };
};
const summary = (m) => {
  const out = [];
  for (const [id, d] of m.defs ? [...m.defs] : []) {
    const curves = {};
    for (const e of d.edges.values()) if (e.curve) { const k = e.curve.split(':')[0]; curves[k] = (curves[k] || 0) + 1; }
    let area = 0; for (const f of d.faces.values()) area += faceArea(d, f);
    out.push({ id, verts: d.verts.size, edges: d.edges.size, faces: d.faces.size, soft: [...d.edges.values()].filter((e) => e.soft).length, curves, area });
  }
  return out.sort((a, b) => (a.id < b.id ? -1 : 1));
};
const res = (r) => (r && r.error ? { error: r.error } : { faces: r.faces });

// ---- curvePaths ----
const ents = {
  line: { type: 'line', x1: 0, y1: 0, x2: 100, y2: 50, z1: 10 },
  line0: { type: 'line', x1: 1, y1: 2, x2: 3, y2: 4 },
  circle: { type: 'circle', cx: 100, cy: 50, r: 30 },
  circleZ: { type: 'circle', cx: 100, cy: 50, r: 30, z: 20 },
  circleTilt: { type: 'circle', cx: 10, cy: 5, r: 3, z: 2, ext: [0.6, 0, 0.8] },
  circleFlip: { type: 'circle', cx: 10, cy: 5, r: 3, z: 2, ext: [0, 0, -1] },
  arc: { type: 'arc', cx: 0, cy: 0, r: 10, a0: 0.3, a1: 2.1 },
  arcWrap: { type: 'arc', cx: 0, cy: 0, r: 10, a0: 5, a1: 1 },
  arcZero: { type: 'arc', cx: 0, cy: 0, r: 10, a0: 1, a1: 1 },
  ellipse: { type: 'ellipse', cx: 5, cy: 5, mx: 10, my: 0, ratio: 0.5, t0: 0, t1: 0 },
  ellipsePart: { type: 'ellipse', cx: 5, cy: 5, mx: 10, my: 3, ratio: 0.4, t0: 0.5, t1: 2.5 },
  spline: { type: 'spline', degree: 3, ctrl: [{ x: 0, y: 0 }, { x: 10, y: 20 }, { x: 30, y: -10 }, { x: 50, y: 10 }], knots: [0, 0, 0, 0, 1, 1, 1, 1] },
  polyStraight: { type: 'poly', closed: true, pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }] },
  polyBulge: { type: 'poly', closed: false, pts: [{ x: 0, y: 0, b: 0 }, { x: 10, y: 0, b: 0.5 }, { x: 20, y: 10, b: 0 }, { x: 30, y: 10, b: -0.3 }, { x: 40, y: 0 }] },
  polyBulgeClosed: { type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: 0.4 }, { x: 10, y: 0, b: 0 }, { x: 10, y: 10, b: 0.2 }, { x: 0, y: 10 }] },
  polyOne: { type: 'poly', pts: [{ x: 0, y: 0 }] },
  text: { type: 'text', x: 0, y: 0, h: 1, s: 'a' },
};
const curvePaths = {};
for (const [name, e] of Object.entries(ents)) curvePaths[name] = J((SI.curvePaths(e, 0.001) || null) && SI.curvePaths(e, 0.001).map((p) => ({ closed: p.closed, kind: p.kind, pts: sumPts(p.pts) })));
for (const [name, e] of Object.entries(ents)) if (SI.curvePaths(e, 0.001)) curvePaths[name + '_all'] = J(SI.curvePaths(e, 0.001).map((p) => ({ closed: p.closed, kind: p.kind, pts: p.pts.length <= 120 ? p.pts : null })));
curvePaths.null_ = SI.curvePaths(null, 1) === null;

// ---- small inner functions ----
const inner = {};
const sq = [[0, 0], [10, 0], [10, 10], [0, 10]];
const loopsA = [sq, [[3, 3], [3, 7], [7, 7], [7, 3]]];
inner.clip = [
  [[-5, 5], [15, 5]], [[-5, 1], [15, 1]], [[0, -2], [0, 12]], [[5, -2], [5, 12]], [[2, 5], [8, 5]], [[-5, -5], [15, 15]], [[1, 1], [1.0000001, 1]], [[11, 11], [20, 20]], [[5, 0], [5, 10]],
].map(([a, b]) => { const r = SI.clip(a, b, loopsA, 1e-6); return { out: r.out, on: r.on }; });
const outl = [];
for (const l of loopsA) for (let i = 0; i < l.length; i++) outl.push([l[i], l[(i + 1) % l.length]]);
inner.clipEdges = [
  [[-5, 5], [15, 5]], [[-5, 1], [15, 1]], [[0, -2], [0, 12]], [[2, 5], [8, 5]], [[-5, -5], [15, 15]], [[5, 0], [5, 10]],
].map(([a, b]) => { const r = SI.clipEdges(a, b, outl, 1e-6); return { out: r.out, on: r.on }; });
const lineP = (n) => Array.from({ length: n }, (_, i) => [i * 0.1, i * 0.2, i * 0.3]);
const circP = (n, r = 0.5, z = 0.1) => Array.from({ length: n }, (_, i) => [r * Math.cos((2 * Math.PI * i) / n), r * Math.sin((2 * Math.PI * i) / n), z]);
const arcP = (n, r = 0.5) => Array.from({ length: n }, (_, i) => [r * Math.cos((1.5 * i) / (n - 1)), r * Math.sin((1.5 * i) / (n - 1)), 0]);
const elP = (n) => Array.from({ length: n }, (_, i) => [0.8 * Math.cos((2 * Math.PI * i) / n) + 1, 0.4 * Math.sin((2 * Math.PI * i) / n) + 2, 0.3]);
const lShape = [[0, 0, 0], [1, 0, 0], [1, 0.5, 0], [0.5, 0.5, 0], [0.5, 1, 0], [0, 1, 0]];
inner.straighten = J([
  [lineP(5), false], [lineP(2), false], [lineP(1), false], [circP(8), true], [lShape.concat([[0.5, 0, 0]]), true],
  [[[0, 0, 0], [1, 0, 0], [2, 0, 0], [2, 1, 0], [2, 2, 0], [0, 0, 0]], true], [[[0, 0, 0], [1, 0, 0], [2, 0, 0], [2, 1, 0], [2, 2, 0]], false],
  [[[0, 0, 0], [1, 1e-9, 0], [2, 0, 0]], false],
].map(([P, c]) => SI.straighten(P, c)));
inner.circleFit = J([[circP(12), 1.5e-6], [circP(12, 2, 0.5), 1.5e-6], [arcP(7), 1.5e-6], [lineP(5), 1.5e-6], [circP(2), 1.5e-6], [elP(12), 1.5e-6]].map(([P, t]) => SI.circleFit(P, t)));
inner.ellipseFit = J([elP(16), elP(6), lineP(8), elP(5)].map((P) => { const r = SI.ellipseFit(P, [0, 0, 1]); return r && { c: r.c, major: r.major, n: r.n, ratio: r.ratio, params: r.params }; }));
const kinds = [null, 'circle', 'arc', 'curve'];
inner.shapesOf = J([[lineP(5), false], [circP(12), true], [circP(12), false], [arcP(9), false], [elP(24), true], [elP(10), false], [lShape, true], [lShape, false], [circP(4, 0.5, 0), true]]
  .flatMap(([P, c]) => kinds.map((k) => ({ closed: c, kind: k, shapes: SI.shapesOf(P, c, k).map(serShape) }))));
inner.maxTurn = J([[lShape, true], [lShape, false], [circP(12), true], [lineP(4), false]].map(([P, c]) => SI.maxTurn(P, c)));
inner.newellN = J([lShape, circP(10), lineP(4)].map((P) => SI.newellN(P)));
inner.planeFor = J([[[0, 0, 1], [1, 2, 3], 0.001], [[1, 0, 0], [1, 2, 3], 0.001], [[0.6, 0, -0.8], [1, 2, 3], 0.001], [[0, 0, -1], [1, 2, 3], 1]].map(([n, p, k]) => { const r = SI.planeFor(n, p, k); return { level: r.level, normal: r.normal, ext: r.ext || null, z: r.z, to: r.to([4, 5, 6]) }; }));
const ts = [[[0, 0, -1], [1, 0, 1], [0, 1, 1]], [[0, 0, 0.5], [1, 0, 0.5], [0, 1, 0.5]], [[0, 0, 0], [1, 0, 1], [0, 1, 1]], [[0.2, 0.2, 0.2], [0.4, 0.2, 0.2], [0.2, 0.4, 0.2]], [[0, 0, -1], [1, 0, -1], [0, 1, 1]]];
inner.sections = J([[0, 0, 1, 0], [0, 0, 1, 0.5], [0, 0, 1, 0.2], [1, 0, 0, 0.3]].map(([a, b, c, d]) => SI.sections(ts, { n: [a, b, c], d }, 1e-6)));
const segs = [[[0, 0, 0], [1, 0, 0]], [[1, 0, 0], [2, 0, 0]], [[2, 0, 0], [2, 1, 0]], [[5, 5, 0], [6, 5, 0]], [[9, 9, 9], [8, 9, 9]]];
const ring = circP(16, 0.5, 0.2).map((p, i, A) => [p, A[(i + 1) % A.length]]);
inner.joinSegments = J([segs, ring, ring.slice().reverse(), ring.slice(0, 10), []].map((S) => SI.joinSegments(S, 1e-6)));

// ---- solids ----
const scen = [];
const run = (name, build, steps) => {
  const m = new Model3D();
  const ids = build(m);
  const rec = { name, steps: [] };
  for (const st of steps) rec.steps.push(J(st(m, ids)));
  rec.after = J(summary(m));
  scen.push(rec);
};
const edgesOf = (m, iid, pick = null) => { const sh = SI.solidEdges(m, iid, pick); return { shapes: sh.map(serShape), entities: SI.edgeEntities(sh, 1) }; };
const lp = (pts, closed = false, kind = null) => [{ pts, closed, kind }];
const box = (m) => ({ a: makeBox(m, [0, 0], [1, 1], 0, 0.5) });
run('box_line_across', box, [
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[-0.1, 0.5, 0.5], [1.1, 0.5, 0.5]]))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_line_ends_inside', box, [(m, { a }) => res(SI.imprintPaths(m, a, lp([[0.3, 0.5, 0.5], [0.6, 0.5, 0.5]])))]);
run('box_line_off', box, [(m, { a }) => res(SI.imprintPaths(m, a, lp([[0.3, 0.5, 0.7], [0.6, 0.5, 0.7]])))]);
run('box_line_on_edge', box, [(m, { a }) => res(SI.imprintPaths(m, a, lp([[0, 0, 0.5], [1, 0, 0.5]])))]);
run('box_circle', box, [
  (m, { a }) => { const p = SI.curvePaths({ type: 'circle', cx: 0.5, cy: 0.5, r: 0.2, z: 0.5 }, 1); return res(SI.imprintPaths(m, a, p)); },
  (m, { a }) => edgesOf(m, a),
  (m, { a }) => res(SI.imprintPaths(m, a, SI.curvePaths({ type: 'line', x1: 0.5, y1: -0.2, x2: 0.5, y2: 1.2, z1: 0.5, z2: 0.5 }, 1))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_circle_cut', box, [
  (m, { a }) => res(SI.imprintPaths(m, a, SI.curvePaths({ type: 'circle', cx: 0.9, cy: 0.5, r: 0.3, z: 0.5 }, 1))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_arc', box, [
  (m, { a }) => res(SI.imprintPaths(m, a, SI.curvePaths({ type: 'arc', cx: 0.5, cy: 0.5, r: 0.8, a0: 0, a1: Math.PI, z: 0.5 }, 1))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_arc_edge', box, [
  (m, { a }) => res(SI.imprintPaths(m, a, SI.curvePaths({ type: 'arc', cx: 1, cy: 0.5, r: 0.3, a0: Math.PI / 2, a1: (3 * Math.PI) / 2, z: 0.5 }, 1))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_poly', box, [
  (m, { a }) => res(SI.imprintPaths(m, a, SI.curvePaths({ type: 'poly', closed: true, z: 0.5, pts: [{ x: 0.2, y: 0.2, b: 0 }, { x: 0.8, y: 0.2, b: 0.3 }, { x: 0.8, y: 0.8, b: 0 }, { x: 0.2, y: 0.8, b: 0 }] }, 1))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_side_line', box, [
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[0, 0.5, 0.1], [0, 0.5, 0.4]]))),
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[0, -0.5, 0.25], [0, 1.5, 0.25]]))),
  (m, { a }) => edgesOf(m, a),
]);
run('box_missing', box, [(m) => res(SI.imprintPaths(m, 9999, lp([[0, 0, 0], [1, 1, 1]])))]);
run('cylinder', (m) => ({ a: makeCylinder(m, [0, 0], 0.4, 0, 1) }), [
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[-1, 0, 1], [1, 0, 1]]))),
  (m, { a }) => edgesOf(m, a),
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[0.4, -0.05, 0.5], [0.4, 0.05, 0.5]]))),
  (m, { a }) => res(SI.imprintPaths(m, a, SI.curvePaths({ type: 'circle', cx: 0, cy: 0, r: 0.2, z: 1 }, 1))),
  (m, { a }) => edgesOf(m, a),
]);
run('two_boxes', (m) => ({ a: makeBox(m, [0, 0], [1, 1], 0, 0.5), b: makeBox(m, [0.5, 0.5], [1.5, 1.5], 0.25, 0.5) }), [
  (m, { a, b }) => res(SI.imprintSolid(m, a, b)),
  (m, { a }) => edgesOf(m, a),
  (m, { a, b }) => res(SI.imprintSolid(m, a, b)),
  (m, { a }) => res(SI.imprintSolid(m, a, a)),
  (m, { a }) => res(SI.imprintSolid(m, a, 777)),
]);
run('box_and_cylinder', (m) => ({ a: makeBox(m, [0, 0], [2, 2], 0, 1), b: makeCylinder(m, [1, 1], 0.5, 0.5, 1) }), [
  (m, { a, b }) => res(SI.imprintSolid(m, a, b)),
  (m, { a }) => edgesOf(m, a),
  (m, { a, b }) => res(SI.imprintSolid(m, b, a)),
]);
run('apart_boxes', (m) => ({ a: makeBox(m, [0, 0], [1, 1], 0, 0.5), b: makeBox(m, [5, 5], [6, 6], 0, 0.5) }), [(m, { a, b }) => res(SI.imprintSolid(m, a, b))]);
const lring = [[0, 0], [2, 0], [2, 1], [1, 1], [1, 2], [0, 2]];
run('L_prism', (m) => ({ a: makePrism(m, lring, 0, 1, 'L') }), [
  (m, { a }) => edgesOf(m, a),
  (m, { a }) => {
    const d = m.def(m.root.insts.get(a).def);
    const fid = [...d.faces.keys()][0];
    const eid = [...d.edges.keys()][2];
    return { faces: fid, pickFace: edgesOf(m, a, { faces: new Set([fid]), edges: new Set() }), pickEdge: edgesOf(m, a, { faces: new Set(), edges: new Set([eid]) }) };
  },
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[0.5, 0.5, 1], [0.5, 0.5, 1], [0.5, 1.5, 1]]))),
  (m, { a }) => res(SI.imprintPaths(m, a, lp([[-1, 0.5, 1], [3, 0.5, 1]]))),
  (m, { a }) => edgesOf(m, a),
]);
run('hex_prism', (m) => ({ a: makePrism(m, Array.from({ length: 6 }, (_, i) => [Math.cos((i * Math.PI) / 3), Math.sin((i * Math.PI) / 3)]), 0, 0.5, 'Hex') }), [(m, { a }) => edgesOf(m, a)]);
const out = { curvePaths, inner, scen };
console.log(JSON.stringify(out));
