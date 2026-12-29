// Node oracle for sldprt/shape.js (0.17.0): the functions of the module that stand alone (knotVector, polySearch, polyIndex,
// inMillimeters, modelSize, exactSurf, closer, seamStarts). They are not exported, so their source is cut out of the file and run
// with cc-step's vector functions (step/geom.js) in scope.
//   node tests/sldprt_shape_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/sldprt_shape_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const G = await import(url('step/geom.js'));
const src = readFileSync(path.join(appDir, 'sldprt/shape.js'), 'utf8');
const cut = (name, kind = 'function') => (kind === 'function' ? src.match(new RegExp('^function ' + name + '\\([^]*?^}', 'm'))[0] : src.match(new RegExp('^const ' + name + ' = .*$', 'm'))[0]);
const names = ['chain', 'knotVector', 'closer', 'polySearch', 'polyIndex', 'inMillimeters', 'vertexPoint', 'seamStarts', 'exactSurf', 'modelSize'];
const body = [cut('finite', 'const'), ...names.map((n) => cut(n))].join('\n') + '\nreturn { ' + names.join(', ') + ' };';
const { sub, add, mul, dot, cross, len, norm } = G.V3;
const F = new Function('sub', 'add', 'mul', 'dot', 'cross', 'len', 'norm', 'MAX_CHAIN', 'TAU', body)(sub, add, mul, dot, cross, len, norm, 400000, 2 * Math.PI);

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const XT = (nodes) => ({ nodes: new Map(nodes.map((n) => [n.i, n])) });

// ---- knotVector
const kx = [{ i: 1, knots: [0, 1, 2, 3], mult: [4, 1, 1, 4] }, { i: 2, knots: [0, 1, 2], mult: [1, 1, 1] }, { i: 3, knots: [0, 1, NaN], mult: [1, 1, 1] }, { i: 4, knots: [0, 1], mult: [0, 1] }, { i: 5, knots: [0, 1], mult: [65, 1] }, { i: 6, knots: [0, 1], mult: [2.5, 1] },
  { i: 7, knots: [0, 1], mult: [64, 64] }, { i: 8, knots: 'ab', mult: 'cd' }, { i: 9, mult: [1] }, { i: 10, knots: [0, 1, 2, 3, 4], mult: [64, 64, 64, 64, 64] }];
const kn = XT(kx);
for (const [a, b, c] of [[1, 1, 4], [1, 1, 3], [1, 1, 5], [2, 2, 3], [3, 3, 3], [4, 4, 2], [5, 5, 2], [6, 6, 2], [7, 7, 2], [8, 8, 0], [8, 8, 2], [9, 1, 1], [1, 9, 1], [99, 1, 1], [1, 1, 0], [1, 1, -1], ['1', 1, 1], [10, 10, 5], [2, 1, 3]]) K('knotVector', { nodes: kx, a, b, c }, () => F.knotVector(kn, a, b, c));
// ---- polySearch
const curves = { line: (t) => [t, 2 * t, 0], circle: (t) => [5 * Math.cos(t), 5 * Math.sin(t), 0], wave: (t) => [t, Math.sin(t) * 3, Math.cos(2 * t)] };
for (const [name, at] of Object.entries(curves)) for (const [lo, hi] of [[0, 10], [0, 2 * Math.PI], [3, 3], [5, -5], [-1, 1]]) for (const q of [[1, 2, 3], [5, 0, 0], [-4, 3, 1], [100, 100, 100]]) K('polySearch', { name, lo, hi, q }, () => F.polySearch(at, [lo, hi], q));
// ---- polyIndex
const circle = (n, r = 4) => Array.from({ length: n + 1 }, (_, i) => [r * Math.cos(2 * Math.PI * i / n), r * Math.sin(2 * Math.PI * i / n), 1]);
const lines = { open: [[0, 0, 0], [10, 0, 0], [10, 5, 0], [14, 9, 3]], closed: circle(12), twoPts: [[0, 0, 0], [5, 5, 5]], dup: [[0, 0, 0], [0, 0, 0], [3, 0, 0], [3, 0, 0], [6, 1, 0]], zero: [[1, 1, 1], [1, 1, 1]], tri: [[0, 0, 0], [4, 0, 0], [0, 4, 0], [0, 0, 0]] };
const refine = (p) => [p[0] * 1.01, p[1], p[2] + 0.1];
for (const [name, pts] of Object.entries(lines)) for (const rf of [false, true]) {
  const ts = [-3, 0, 0.5, 1, 2.5, 7, 12, 20, 25.7, 100, -100];
  const xs = [[0, 0, 0], [5, 1, 0], [12, 7, 2], [-3, -3, -3], [4, 0, 1], [0, 4, 0]];
  K('polyIndex', { name, pts, rf, ts, xs }, () => { const p = F.polyIndex(pts, rf ? refine : null); return { t0: p.t0, t1: p.t1, period: p.period, at: ts.map((t) => p.at(t)), near: xs.map((x) => p.nearest(x)) }; });
}
// ---- inMillimeters / modelSize / exactSurf
const mm = [
  { i: 1, name: 'POINT', pvec: [1, 2, 3] }, { i: 2, name: 'LINE', pvec: [0.5, 0, 0], dir: [1, 0, 0] }, { i: 3, name: 'CIRCLE', centre: [0, 0, 1], radius: 0.25, normal: [0, 0, 1] }, { i: 4, name: 'ELLIPSE', centre: [1, 1, 1], major_radius: 2, minor_radius: 1 },
  { i: 5, name: 'PLANE', pvec: [0, 0, 0.1], normal: [0, 0, 1] }, { i: 6, name: 'CYLINDER', pvec: [0, 0, 0], radius: 0.01, axis: [0, 0, 2] }, { i: 7, name: 'CONE', pvec: [0, 0, 0], radius: 0.02, axis: [0, 0, 1], sin_half_angle: 0.5, cos_half_angle: 0.866 },
  { i: 8, name: 'SPHERE', centre: [1, 2, 3], radius: 0.5 }, { i: 9, name: 'TORUS', centre: [0, 0, 0], major_radius: 0.3, minor_radius: 0.05, axis: [0, 1, 0] }, { i: 10, name: 'OFFSET_SURF', offset: 0.002 }, { i: 11, name: 'SPUN_SURF', base: [0.1, 0.2] },
  { i: 12, name: 'BLENDED_EDGE', range: [0, 0.4] }, { i: 13, name: 'TRIMMED_CURVE', point_1: [0, 0, 0], point_2: [1, 0, 0], basis_curve: 3 }, { i: 14, name: 'VERTEX', tolerance: 1e-8, point: 1 }, { i: 15, name: 'EDGE', tolerance: 1e-8, curve: 3 },
  { i: 16, name: 'CHART', hvec: [[1, 2, 3], null, [4, 5, 6]] }, { i: 17, name: 'LIMIT', hvec: [[0.1, 0.2, 0.3]] }, { i: 18, name: 'CHART' }, { i: 19, name: 'OTHER', pvec: [1, 1, 1] },
  { i: 20, name: 'B_CURVE', nurbs: 21 }, { i: 21, name: 'NURBS_CURVE', bspline_vertices: 22, vertex_dim: 4, rational: true }, { i: 22, name: 'BSPLINE_VERTICES', vertices: [0.1, 0.2, 0.3, 1, 0.4, 0.5, 0.6, 1] },
  { i: 23, name: 'B_SURFACE', nurbs: 24 }, { i: 24, name: 'NURBS_SURF', bspline_vertices: 25, vertex_dim: 3, rational: false }, { i: 25, name: 'BSPLINE_VERTICES', vertices: [1, 2, 3, 4, 5, 6] },
  { i: 26, name: 'SP_CURVE', surface: 27, b_curve: 28 }, { i: 27, name: 'PLANE', pvec: [0, 0, 0], normal: [0, 0, 1] }, { i: 28, name: 'B_CURVE', nurbs: 29 }, { i: 29, name: 'NURBS_CURVE', bspline_vertices: 30, vertex_dim: 3, rational: false }, { i: 30, name: 'BSPLINE_VERTICES', vertices: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6] },
  { i: 31, name: 'SP_CURVE', surface: 32, b_curve: 33 }, { i: 32, name: 'CYLINDER', pvec: [0, 0, 0], radius: 1, axis: [0, 0, 1] }, { i: 33, name: 'B_CURVE', nurbs: 34 }, { i: 34, name: 'NURBS_CURVE', bspline_vertices: 35, vertex_dim: 2, rational: false }, { i: 35, name: 'BSPLINE_VERTICES', vertices: [0.1, 0.2, 0.3, 0.4] },
  { i: 36, name: 'SP_CURVE', surface: 99, b_curve: 37 }, { i: 37, name: 'B_CURVE', nurbs: 38 }, { i: 38, name: 'NURBS_CURVE', bspline_vertices: 39, vertex_dim: 3, rational: false }, { i: 39, name: 'BSPLINE_VERTICES', vertices: [0.1, 0.2, 0.3] },
  { i: 40, name: 'B_CURVE', nurbs: 99 }, { i: 41, name: 'B_CURVE', nurbs: 42 }, { i: 42, name: 'NURBS_CURVE', bspline_vertices: 43, vertex_dim: 0, rational: false }, { i: 43, name: 'BSPLINE_VERTICES', vertices: [1, 2] },
];
for (const k of [1000, 1, 0, -2, 0.5]) K('inMillimeters', { nodes: mm, k }, () => { const r = F.inMillimeters(XT(mm), k); return [...r.nodes.values()]; });
const sz = {
  verts: [{ i: 1, name: 'VERTEX', point: 2 }, { i: 2, name: 'POINT', pvec: [0, 0, 0] }, { i: 3, name: 'VERTEX', point: 4 }, { i: 4, name: 'POINT', pvec: [3, 4, 12] }],
  one: [{ i: 1, name: 'VERTEX', point: 2 }, { i: 2, name: 'POINT', pvec: [3, 3, 3] }],
  empty: [], bad: [{ i: 1, name: 'VERTEX', point: 5 }, { i: 2, name: 'VERTEX' }, { i: 3, name: 'VERTEX', point: 4 }, { i: 4, name: 'POINT', pvec: [1, 2] }],
  circle: [{ i: 1, name: 'EDGE', curve: 2 }, { i: 2, name: 'CIRCLE', centre: [0, 0, 0], radius: 2 }],
  sphere: [{ i: 1, name: 'SPHERE', centre: [1, 1, 1], radius: 3 }], huge: [{ i: 1, name: 'SPHERE', centre: [0, 0, 0], radius: 1e10 }],
  noradius: [{ i: 1, name: 'SPHERE', centre: [1, 1, 1] }], mixed: [{ i: 1, name: 'VERTEX', point: 2 }, { i: 2, name: 'POINT', pvec: [-1, -1, -1] }, { i: 3, name: 'SPHERE', centre: [5, 5, 5], radius: 1 }, { i: 4, name: 'EDGE', curve: 5 }, { i: 5, name: 'CIRCLE', centre: [0, 9, 0], radius: 0.5 }, { i: 6, name: 'EDGE', curve: 3 }],
};
for (const [name, nodes] of Object.entries(sz)) K('modelSize', { name, nodes }, () => F.modelSize(XT(nodes)));
const surfs = [{ name: 'PLANE', normal: [0, 0, 2], pvec: [1, 2, 3] }, { name: 'PLANE', normal: [0, 0, 0], pvec: [1, 2, 3] }, { name: 'CYLINDER', radius: 0.01, pvec: [0, 0, 0], axis: [0, 1, 0] }, { name: 'CYLINDER', radius: 0, pvec: [0, 0, 0], axis: [0, 1, 0] }, { name: 'CYLINDER', radius: 1, pvec: [0, 0, 0], axis: [0, 0, 0] },
  { name: 'SPHERE', radius: 0.5, centre: [1, 1, 1] }, { name: 'SPHERE', radius: -1, centre: [1, 1, 1] }, { name: 'TORUS', major_radius: 3, minor_radius: 1, centre: [0, 0, 1], axis: [0, 0, 1] }, { name: 'TORUS', major_radius: 3, minor_radius: 0, centre: [0, 0, 1], axis: [0, 0, 1] },
  { name: 'CONE', pvec: [0, 0, 1], radius: 2, axis: [0, 0, 1], sin_half_angle: 0.5, cos_half_angle: 0.866 }, { name: 'CONE', pvec: [0, 0, 1], radius: 2, axis: [0, 0, 1], sin_half_angle: -0.5, cos_half_angle: 0.866 }, { name: 'CONE', pvec: [0, 0, 1], radius: 2, axis: [0, 0, 1], sin_half_angle: 0, cos_half_angle: 1 },
  { name: 'CONE', pvec: [0, 0, 1], radius: 2, axis: [0, 0, 1], sin_half_angle: 1, cos_half_angle: 0 }, { name: 'LINE' }, null, undefined];
for (const k of [1, 1000]) for (const n of surfs) K('exactSurf', { n, k }, () => F.exactSurf(n, k));
// ---- closer / seamStarts on a cylinder of radius 5
const R = 5;
const cyl = (mode) => {
  const calls = [];
  const S = { ru: [-Math.PI, Math.PI], rv: [0, 10], periodU: 2 * Math.PI,
    at: (u, v) => [R * Math.cos(u), R * Math.sin(u), v],
    project: (q, from) => { calls.push(from ? 'h' : 'n'); const ex = [Math.atan2(q[1], q[0]), Math.min(10, Math.max(0, q[2]))]; return mode === 'liar' && from ? [from[0], from[1]] : ex; } };
  return { S, calls };
};
const pq = [[5, 0, 1], [0, 5, 9], [-5, 0, 3], [0, -5, 4], [6, 6, 6], [5.0004, 0, 1], [0.5, 0.5, 2]];
for (const mode of ['exact', 'liar']) for (const [nu, nv] of [[4, 4], [1000, 1000], [0, 0]]) for (const hints of [false, true]) {
  K('closer', { mode, nu, nv, hints, pq }, () => {
    const { S, calls } = cyl(mode); let ticks = 0;
    const C = F.closer(S, nu, nv, () => { ticks++; });
    const out = pq.map((q, i) => C.project(q, hints && i % 2 === 0 ? [0.1 * i, i] : undefined));
    return { out, calls, ticks };
  });
}
const ringAt = (z, n, phase, dips = []) => Array.from({ length: n }, (_, i) => { const u = phase + 2 * Math.PI * i / n; return [R * Math.cos(u), R * Math.sin(u), dips.includes(i) ? z + 1.5 : z]; });
const SL = {
  two: [{ pts: ringAt(0, 12, 0), seam2: undefined }, { pts: ringAt(10, 12, 0.3) }],
  dips: [{ pts: ringAt(0, 12, 0, [3, 4, 5, 6, 7]) }, { pts: ringAt(10, 12, 0.3, [8, 9, 10]) }],
  dipsTop: [{ pts: ringAt(0, 16, 0.2, [0, 1, 2]) }, { pts: ringAt(10, 16, 0.1, [14, 15, 0, 1]) }],
  one: [{ pts: ringAt(0, 12, 0) }], three: [{ pts: ringAt(0, 12, 0) }, { pts: ringAt(5, 12, 0) }, { pts: ringAt(10, 12, 0) }],
  seamMarked: [{ pts: ringAt(0, 12, 0), seam2: 3 }, { pts: ringAt(10, 12, 0.3) }], seamNeg: [{ pts: ringAt(0, 12, 0, [2, 3]), seam2: -1 }, { pts: ringAt(10, 12, 0.3, [5]) }],
  short: [{ pts: ringAt(0, 3, 0) }, { pts: ringAt(10, 12, 0.3) }], arcOnly: [{ pts: ringAt(0, 12, 0).slice(0, 6) }, { pts: ringAt(10, 12, 0.3) }], none: [],
  flatNoDips: [{ pts: ringAt(0, 8, 0) }, { pts: ringAt(10, 8, 0) }],
};
for (const [name, loops] of Object.entries(SL)) K('seamStarts', { name, loops }, () => { const { S } = cyl('exact'); const L = loops.map((l) => ({ ...l, pts: l.pts.map((p) => [...p]) })); F.seamStarts(S, L); return L.map((l) => l.pts); });
process.stdout.write(JSON.stringify({ cases }));
