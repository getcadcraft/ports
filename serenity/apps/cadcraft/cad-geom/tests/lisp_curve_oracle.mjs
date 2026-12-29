// Oracle for lisp_curve.rs (lisp/curve.js; CadCraft 0.17.0):
//   node lisp_curve_oracle.mjs <0.17.0 app dir> > data/lisp_curve_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const C = await import(path.join(APP, 'lisp/curve.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const clamped = (n, p) => { const k = []; for (let i = 0; i <= p; i++) k.push(0); for (let i = 1; i < n - p; i++) k.push(i); for (let i = 0; i <= p; i++) k.push(n - p); return k; };
const ents = {
  line: { type: 'line', x1: 0, y1: 0, x2: 30, y2: 40 },
  line3: { type: 'line', x1: 0, y1: 0, z1: 0, x2: 30, y2: 40, z2: 12 },
  linez: { type: 'line', x1: 1, y1: 1, x2: 5, y2: 1, z: 7 },
  lineZero: { type: 'line', x1: 5, y1: 5, x2: 5, y2: 5 },
  circle: { type: 'circle', cx: 10, cy: 5, r: 8, z: 2 },
  arc: { type: 'arc', cx: 0, cy: 0, r: 10, a0: 0.5, a1: 2.5 },
  arcWrap: { type: 'arc', cx: 3, cy: -4, r: 6, a0: 5, a1: 1 },
  polyOpen: { type: 'poly', closed: false, pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 12 }] },
  polyClosed: { type: 'poly', closed: true, pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }] },
  polyBulge: { type: 'poly', closed: false, z: 3, pts: [{ x: 0, y: 0, b: 0.5 }, { x: 10, y: 0, b: -0.7 }, { x: 10, y: 10, b: 1 }, { x: 0, y: 12 }] },
  polyBulgeClosed: { type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: 0.5 }, { x: 10, y: 0, b: -0.3 }, { x: 10, y: 10, b: 0.2 }, { x: 0, y: 10 }] },
  polyTwo: { type: 'poly', pts: [{ x: 0, y: 0 }, { x: 4, y: 3 }] },
  polyDup: { type: 'poly', pts: [{ x: 0, y: 0 }, { x: 0, y: 0 }, { x: 4, y: 3 }] },
  polyOne: { type: 'poly', pts: [{ x: 0, y: 0 }] },
  ellipse: { type: 'ellipse', cx: 0, cy: 0, mx: 10, my: 0, ratio: 0.5, t0: 0, t1: 6.283185307179586 },
  ellipseTilt: { type: 'ellipse', cx: 5, cy: 5, mx: 6, my: 6, ratio: 0.4, t0: 0.3, t1: 2.2, z: 1 },
  ellipseBad: { type: 'ellipse', cx: 0, cy: 0, mx: 0, my: 0, ratio: 0.5, t0: 0, t1: 1 },
  spline: { type: 'spline', degree: 3, closed: false, ctrl: [{ x: 0, y: 0 }, { x: 5, y: 10 }, { x: 10, y: -5 }, { x: 15, y: 8 }, { x: 20, y: 0 }, { x: 25, y: 6 }], knots: clamped(6, 3) },
  splineRat: { type: 'spline', degree: 2, closed: false, z: 4, ctrl: [{ x: 0, y: 0 }, { x: 5, y: 10 }, { x: 10, y: 0 }, { x: 15, y: 5 }], weights: [1, 2, 1, 0.5], knots: clamped(4, 2) },
  splineQuad: { type: 'spline', degree: 1, closed: false, ctrl: [{ x: 0, y: 0 }, { x: 5, y: 10 }, { x: 10, y: 0 }], knots: clamped(3, 1) },
  splineClosed: { type: 'spline', degree: 3, closed: true, ctrl: [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }, { x: 0, y: 0 }], knots: clamped(5, 3) },
  splineBad: { type: 'spline', degree: 3, ctrl: [{ x: 0, y: 0 }], knots: [0, 1] },
  text: { type: 'text', x: 0, y: 0, h: 1, s: 'a' },
  none: {}, constructor: { type: 'constructor' },
};
const cases = [];
const ops = ['GETSTARTPARAM', 'GETENDPARAM', 'GETSTARTPOINT', 'GETENDPOINT', 'GETPOINTATPARAM', 'GETPARAMATPOINT', 'GETPOINTATDIST', 'GETDISTATPOINT', 'GETDISTATPARAM', 'GETPARAMATDIST', 'GETFIRSTDERIV', 'GETSECONDDERIV', 'GETCLOSESTPOINTTO', 'GETCLOSESTPOINTTOPROJECTION', 'GETAREA', 'ISCLOSED', 'ISPERIODIC', 'ISPLANAR', 'BOGUS'];
for (const [name, e] of Object.entries(ents)) {
  const c = C.curveOf(e);
  const pts = [];
  const lo = c ? c.t0 : 0, hi = c ? c.t1 : 1, len = c ? c.length : 1;
  const params = [lo, hi, (lo + hi) / 2, lo + (hi - lo) * 0.123, hi + 1, lo - 1, hi + 1e-12, 'x', null, NaN];
  const dists = [0, len, len / 2, len * 0.3, len + 1, -1, len + 1e-12, 'x'];
  const points = [];
  if (c) {
    for (const t of [lo, (lo + hi) / 2, lo + (hi - lo) * 0.37]) { const p = c.point(t); points.push(p, [p[0], p[1]], [p[0] + 1e-13, p[1], p[2]], [p[0] + 0.5, p[1] - 0.4, p[2] + 0.1], [p[0] * 1.5 + 7, p[1] * 0.2 - 3, p[2]]); }
  }
  points.push([1000, -2000, 5], [0, 0, 0], [1, 2], [1], [1, 2, 3, 4], ['a', 2], null, 'p', [NaN, 1]);
  for (const op of ops) {
    const argsets = [[]];
    if (['GETPOINTATPARAM', 'GETDISTATPARAM', 'GETFIRSTDERIV', 'GETSECONDDERIV'].includes(op)) params.forEach((p) => argsets.push([p]));
    if (['GETPOINTATDIST', 'GETPARAMATDIST'].includes(op)) dists.forEach((p) => argsets.push([p]));
    if (['GETPARAMATPOINT', 'GETDISTATPOINT'].includes(op)) points.forEach((p) => argsets.push([p]));
    if (op === 'GETCLOSESTPOINTTO') points.forEach((p, i) => { argsets.push([p]); if (i < 8) argsets.push([p, true]); });
    if (op === 'GETCLOSESTPOINTTOPROJECTION') for (const p of points.slice(0, 6)) for (const n of [[0, 0, 1], [0, 0, -2], [1, 0, 0], [0.3, 0.4, 0.5], [0, 0, 0], null]) { argsets.push([p, n]); argsets.push([p, n, true]); }
    for (const args of argsets) cases.push({ name, op, args: fix(args), out: fix(C.curveCall(e, op, args)) });
  }
}
console.log(JSON.stringify({ ents: fix(ents), cases }));
