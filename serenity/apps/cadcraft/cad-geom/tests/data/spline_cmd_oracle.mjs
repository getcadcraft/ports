// CC_APP=<0.17.0 app folder> node spline_cmd_oracle.mjs > spline_cmd_oracle.json
// Runs app/splarcs.js (all of it) and app/spline-cmd.js (curvePoly, decurvePoly, reversePoly exported; toPoly, convertPts, polyVertices,
// nearest, unit, fmtNum reached through a loader hook) on splines made with spline.js (fit, CV, closed, weighted) and hostile polylines.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/spline-cmd.js')) r.source = String(r.source)+'\\nexport { toPoly, convertPts, polyVertices, nearest, unit, fmtNum };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const S = await import(A + '/spline.js');
const R = await import(A + '/splarcs.js');
const C = await import(A + '/spline-cmd.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const P = (...a) => a.map(([x, y]) => ({ x, y }));
const out = {};
const sets = [
  { name: 'fit5', e: S.fitSpline(P([0, 0], [10, 8], [20, -3], [35, 5], [50, 0])) },
  { name: 'fit5closed', e: S.fitSpline(P([0, 0], [10, 8], [20, -3], [35, 5], [50, 0]), { closed: true }) },
  { name: 'fit2', e: S.fitSpline(P([0, 0], [10, 10])) },
  { name: 'fitTan', e: S.fitSpline(P([0, 0], [10, 8], [20, 0]), { st: { x: 0, y: 1 }, et: { x: 0, y: -1 } }) },
  { name: 'cv4', e: S.cvSpline(P([0, 0], [5, 10], [10, -10], [15, 0]), { degree: 3 }) },
  { name: 'cv5d2', e: S.cvSpline(P([0, 0], [5, 10], [10, -10], [15, 0], [20, 5]), { degree: 2 }) },
  { name: 'cvclosed', e: S.cvSpline(P([0, 0], [10, 0], [10, 10], [0, 10]), { degree: 3, closed: true }) },
  { name: 'cvw', e: S.cvSpline(P([0, 0], [5, 10], [10, 0], [15, 10], [20, 0]), { degree: 3, weights: [1, 2, 0.5, 3, 1] }) },
  { name: 'cvbig', e: S.cvSpline(P([0, 0], [500, 1000], [1000, -1000], [1500, 0]), { degree: 3 }) },
  { name: 'cvtiny', e: S.cvSpline(P([0, 0], [0.005, 0.01], [0.01, -0.01], [0.015, 0]), { degree: 3 }) },
  { name: 'cvline', e: S.cvSpline(P([0, 0], [1, 1], [2, 2], [3, 3]), { degree: 3 }) },
];
out.splines = sets.map((s) => ({ name: s.name, e: J(s.e) }));
out.arcs = [];
for (const s of sets) {
  if (!s.e) continue;
  for (const tol of [0, 0.5, 0.01, 1e-4]) {
    const r = R.splineToArcs(s.e, { tol });
    const dev = r.segs.length < 400 ? R.deviation(s.e, r.segs) : null;
    const sm = (a) => ({ n: a.length, first: J(a[0] ?? null), last: J(a[a.length - 1] ?? null), sx: a.reduce((t, q) => t + (q.x ?? q.a.x) + (q.y ?? q.a.y) * 3, 0), sb: a.reduce((t, q) => t + (q.bulge !== undefined ? q.bulge : q.b) * (1 + (q.x ?? q.a.x) * 0.01), 0) });
    const big = r.segs.length <= 12;
    out.arcs.push({ name: s.name, tol, closed: r.closed, atLimit: r.atLimit, rtol: r.tol, segs: big ? J(r.segs) : null, segsSum: sm(r.segs), pts: big ? J(R.segsToPts(r.segs, r.closed)) : null, ptsSum: sm(R.segsToPts(r.segs, r.closed)), ptsOpen: sm(R.segsToPts(r.segs, false)), dev: J(dev), tan: J(r.segs.slice(0, 5).map(R.segTangents)) });
  }
  { const r2 = R.splineToArcs(s.e, { tol: 0.1, maxDepth: 2 }); out.arcs.push({ name: s.name, tol: 0.1, depth: 2, closed: r2.closed, atLimit: r2.atLimit, rtol: r2.tol, segs: J(r2.segs) }); }
  out.arcs.push({ name: s.name, defaultTol: R.defaultTol(s.e) });
}
{ const r3 = R.splineToArcs({ type: 'spline', degree: 3, ctrl: [], knots: [] }, {}); out.arcs.push({ name: 'invalid', closed: r3.closed, atLimit: r3.atLimit, rtol: r3.tol, segs: J(r3.segs) }); }
out.biarc = [];
const dirs = [[1, 0], [0, 1], [-1, 0], [0.6, 0.8]];
for (const [p0, p1] of [[[0, 0], [10, 0]], [[0, 0], [10, 5]], [[0, 0], [0, 0]], [[1, 1], [1, 1.0000001]], [[0, 0], [-5, 3]]]) for (const t0 of dirs) for (const t1 of dirs) {
  out.biarc.push({ p0, p1, t0, t1, r: J(R.biarc({ x: p0[0], y: p0[1] }, { x: t0[0], y: t0[1] }, { x: p1[0], y: p1[1] }, { x: t1[0], y: t1[1] })) });
}
out.dist = [];
for (const bulge of [0, 1e-13, 0.5, -0.5, 1, -2, 0.001]) for (const p of [[0, 0], [5, 2], [5, -2], [11, 3], [-3, -3], [5, 10], [10, 0]]) {
  out.dist.push({ p, bulge, r: R.distToSeg({ x: p[0], y: p[1] }, { x: 0, y: 0 }, { x: 10, y: 0 }, bulge) });
}
out.dist.push({ p: [1, 1], bulge: 1, a: [2, 2], b: [2, 2], r: R.distToSeg({ x: 1, y: 1 }, { x: 2, y: 2 }, { x: 2, y: 2 }, 1) });
out.convertPts = [];
for (const s of sets) {
  if (!s.e) continue;
  for (const how of [{ mode: 0, precision: 10 }, { mode: 0, precision: 3 }, { mode: 0 }, { mode: 0, precision: 200 }, { mode: 1, tol: 0.05 }, { mode: 1, tol: 0 }]) out.convertPts.push({ name: s.name, how, r: J(C.convertPts(s.e, how)) });
}
const poly = (pts, extra = {}) => ({ id: 1, type: 'poly', layer: 'L', color: 3, closed: false, pts, ...extra });
const polys = [
  poly(P([0, 0], [10, 0], [10, 10], [0, 10]).map((p, i) => ({ ...p, b: i === 1 ? 0.5 : 0 }))),
  poly(P([0, 0], [10, 0], [10, 10], [0, 10]).map((p, i) => ({ ...p, b: [0.2, 0, -0.4, 0.7][i] })), { closed: true }),
  poly(P([0, 0], [10, 5], [20, 0], [30, 10], [40, 0])), poly(P([0, 0], [10, 5], [20, 0], [30, 10], [40, 0]), { closed: true, lt: 'DASHED', lw: 0.5 }),
  poly(P([0, 0], [10, 5])), poly([]), poly(P([0, 0])), poly(P([0, 0], [10, 0], [10, 10], [0, 10], [0, 0]), { w: 2 }),
  poly([{ x: 0, y: 0 }, { x: 5, y: 5, b: null }, { x: 9, y: 1, b: 0.1 }]),
];
out.polys = J(polys);
out.curve = [];
for (const e of polys) for (const kind of ['fit', 'cubic', 'quad']) {
  const c = C.curvePoly(e, kind, 8);
  out.curve.push({ kind, r: J(c), back: J(C.decurvePoly(c)), rev: J(C.reversePoly(c)), per3: J(C.curvePoly(e, kind, 3).pts.length) });
}
out.reverse = polys.map((e) => J(C.reversePoly(e)));
out.decurve = polys.map((e) => J(C.decurvePoly(e)));
out.vertices = polys.map((e) => J(C.polyVertices(e)));
out.toPoly = [];
const others = [
  { id: 5, type: 'line', layer: 'A', color: null, x1: 0, y1: 0, x2: 3, y2: 4, lt: 'HIDDEN', lw: 0.25 }, { id: 6, type: 'line', layer: 'A', x1: 1, y1: 2, x2: 3, y2: 4 },
  { id: 7, type: 'arc', layer: 'B', color: 1, cx: 5, cy: 5, r: 3, a0: 0.3, a1: 2.1 }, { id: 8, type: 'arc', layer: 'B', cx: 0, cy: 0, r: 1, a0: 5, a1: 1 }, { id: 9, type: 'arc', layer: 'B', cx: 0, cy: 0, r: 1, a0: 1, a1: 1 },
  { id: 10, type: 'circle', cx: 0, cy: 0, r: 1 }, polys[0],
  { id: 11, ...sets[0].e, layer: 'S', color: 7, lt: '', lw: 0 }, { id: 12, ...sets[1].e, layer: 'S' },
];
for (const e of others) for (const how of [undefined, { mode: 1, precision: 10, tol: 0.2 }, { mode: 0, precision: 4 }]) { const r = C.toPoly(e, how); out.toPoly.push({ e: J(e), how: how ?? null, r: J(r) }); }
out.nearest = [[P([0, 0], [5, 5], [2, 2]), { x: 3, y: 3 }], [P([0, 0]), { x: 3, y: 3 }], [[], { x: 0, y: 0 }], [P([1, 1], [1, 1]), { x: 1, y: 1 }]].map(([l, p]) => ({ l, p, r: C.nearest(l, p) }));
out.unit = [[3, 4], [0, 0], [1e-13, 0], [-2, 0], [1e-11, 1e-11]].map(([x, y]) => ({ x, y, r: J(C.unit({ x, y })) }));
out.fmt = [0, 1, 1.23456, 0.00012345, 123456, 1e21, 1e-7, -2.5, 0.1 + 0.2, 99999.5, 0.000099995, NaN, Infinity].map((x) => ({ x: Number.isFinite(x) ? x : String(x), r: C.fmtNum(x) }));
console.log(JSON.stringify(out));
