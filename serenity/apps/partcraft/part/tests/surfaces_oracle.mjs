// Oracle for surfaces.js (PartCraft 0.17.0), run unchanged under node.
//   node tests/surfaces_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/surfaces_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, rnd, finish } = await start(import.meta, process.argv);
const S = await imp('surfaces.js');
const rr = (a = -1, b = 1) => a + (b - a) * rnd();
const p3 = (s = 10) => [rr(-s, s), rr(-s, s), rr(-s, s)];
const unit = (d) => { const l = Math.hypot(...d); return d.map((x) => x / l); };
const ortho = (d) => { const a = Math.abs(d[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0]; const x = unit([d[1] * a[2] - d[2] * a[1], d[2] * a[0] - d[0] * a[2], d[0] * a[1] - d[1] * a[0]]); const y = [d[1] * x[2] - d[2] * x[1], d[2] * x[0] - d[0] * x[2], d[0] * x[1] - d[1] * x[0]]; return [x, y]; };
const range = [0, 6.283185307179586, -3, 3];
const recs = {};
recs.sphere = { type: 'sphere', c: [1, 2, 3], r: 4, range };
recs.cone = { type: 'cone', o: [0, 0, 0], d: unit([0.3, 0.5, 1]), r0: 3, k: 0.4, range };
recs.coneNeg = { type: 'cone', o: [1, 0, 0], d: [0, 0, 1], r0: 2, k: -0.5, range };
recs.torus = { type: 'torus', c: [0, 1, 0], d: unit([1, 1, 0.2]), R: 6, r: 1.5, range };
{ const d = unit([0.2, 0.1, 1]), [x, y] = ortho(d);
  recs.revCircle = { type: 'revolution', o: [0, 0, 0], d, curve: { kind: 'circle', c: x.map((v) => 5 * v), x, y: d, r: 2 }, range: [0, 6.28, 0, 6.28] };
  recs.revLine = { type: 'revolution', o: [0, 0, 0], d, curve: { kind: 'line', o: x.map((v) => 3 * v), d: unit(x.map((v, i) => v + 0.3 * d[i])) }, range: [0, 6.28, -4, 4] };
  recs.revNurbs = { type: 'revolution', o: [0, 0, 0], d, curve: { kind: 'nurbs', deg: 3, k: [0, 0, 0, 0, 0.5, 1, 1, 1, 1], P: [3, 0, 0, 3.5, 0, 1, 2.5, 0, 2, 4, 0, 3, 3, 0, 4], W: null }, range: [0, 6.28, 0, 1] };
  recs.revEllipse = { type: 'revolution', o: [1, 1, 0], d: [0, 0, 1], curve: { kind: 'ellipse', c: [5, 1, 0], x: [1, 0, 0], y: [0, 0, 1], a: 2, b: 1 }, range: [0, 6.28, 0, 6.283185307179586] };
  recs.extCircle = { type: 'extrusion', d, curve: { kind: 'circle', c: [0, 0, 0], x, y, r: 3 }, range: [0, 6.283185307179586, -5, 5] };
  recs.extEllipse = { type: 'extrusion', d: [0, 0, 1], curve: { kind: 'ellipse', c: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], a: 4, b: 2 }, range: [0, 6.283185307179586, -5, 5] };
  recs.extLine = { type: 'extrusion', d: [0, 0, 1], curve: { kind: 'line', o: [0, 0, 0], d: [1, 0, 0] }, range: [-5, 5, -5, 5] };
  recs.extNurbs = { type: 'extrusion', d: [0, 0, 1], curve: { kind: 'nurbs', deg: 2, k: [0, 0, 0, 1, 2, 2, 2], P: [0, 0, 0, 2, 3, 0, 4, 1, 0, 6, 4, 0], W: [1, 0.8, 1.2, 1] }, range: [0, 2, 0, 5] };
}
const kn = (n, p) => { const k = Array(p + 1).fill(0); for (let i = 1; i < n - p; i++) k.push(i / (n - p)); return k.concat(Array(p + 1).fill(1)); };
const patch = (nu, nv, ud, vd, rational, closedU = false) => {
  const P = [], W = rational ? [] : null;
  for (let i = 0; i < nu; i++) for (let j = 0; j < nv; j++) { const a = closedU ? 2 * Math.PI * (i % (nu - 1)) / (nu - 1) : i * 2; P.push(closedU ? 3 * Math.cos(a) : i * 2, closedU ? 3 * Math.sin(a) : j * 2, closedU ? j * 2 : Math.round(Math.sin(i + j * 1.3) * 100) / 100 * 1.5); if (W) W.push(0.7 + ((i * 3 + j) % 4) * 0.2); }
  return { type: 'bspline', ud, vd, nu, nv, uk: kn(nu, ud), vk: kn(nv, vd), P, W, range: [0, 1, 0, 1] };
};
recs.bs33 = patch(5, 4, 3, 3, false); recs.bsR = patch(5, 4, 3, 2, true); recs.bs11 = patch(3, 3, 1, 1, false); recs.bs22 = patch(4, 5, 2, 2, false);
recs.bsClosed = patch(7, 4, 3, 1, false, true); recs.bsClosed.P = recs.bsClosed.P.map((x, i) => x); // last row repeats the first: a closed surface in u
recs.bsSub = { ...patch(5, 4, 3, 3, false), range: [0.2, 0.7, 0.1, 0.9] };
for (const [name, s] of Object.entries(recs)) {
  for (let i = 0; i < 7; i++) { const p = p3(8); run('closest', { name, s, p }, () => S.closestOnSurface(s, p)); }
  run('closest', { name, s, p: [0, 0, 0] }, () => S.closestOnSurface(s, [0, 0, 0]));
  run('closest', { name, s, p: [1, 2, 3] }, () => S.closestOnSurface(s, [1, 2, 3]));
  if (s.type !== 'bspline') run('closest', { name, s, p: [NaN, 1, 1] }, () => S.closestOnSurface(s, [NaN, 1, 1]));   // a B-spline throws a TypeError in the JS
  for (const step of [0.05, 0.5, 2]) for (let i = 0; i < 3; i++) { const p = S.closestOnSurface(s, p3(6)).p; run('curv', { name, s, p, step }, () => S.curvatureRadius(s, p, step)); }
  run('dist', { name, s }, () => S.surfaceDistance(s, [3, 3, 3]));
}
for (const name of ['bs33', 'bsR', 'bs11', 'bs22', 'bsClosed', 'bsSub']) { const s = recs[name]; for (let i = 0; i < 6; i++) { const u = rnd(), v = rnd(); run('d2', { name, s, u, v }, () => S.bsplineD2(s, u, v)); } run('d2', { name, s, u: -1, v: 2 }, () => S.bsplineD2(s, -1, 2)); run('d2', { name, s, u: 0, v: 1 }, () => S.bsplineD2(s, 0, 1)); }
const curves = [recs.revNurbs.curve, recs.extNurbs.curve, recs.revCircle.curve, recs.extEllipse.curve, recs.extLine.curve, recs.revLine.curve];
for (const c of curves) for (const t of [-1, 0, 0.3, 0.5, 1, 1.7, 2.5, 6.2]) run('curve', { c, t }, () => S.curveD2(c, t));
for (const [n, p, U] of [[4, 3, [0, 0, 0, 0, 0.5, 1, 1, 1, 1]], [3, 2, [0, 0, 0, 1, 2, 2, 2]], [5, 2, [0, 0, 0, 1, 1, 2, 3, 3, 3]]]) for (const u of [-1, 0, 0.2, 0.5, 1, 1.5, 2, 2.9, 3, 4]) { run('span', { n, p, u, U }, () => S.findSpan(n, p, u, U)); const i = S.findSpan(n, p, u, U); run('ders', { i, u, p, nd: 2, U }, () => S.dersBasis(i, u, p, Math.min(2, p), U).map((a) => Array.from(a))); run('ders', { i, u, p, nd: 1, U }, () => S.dersBasis(i, u, p, 1, U).map((a) => Array.from(a))); }
// readSurface
const bad = [null, 5, {}, { type: 'sphere' }, { ...recs.sphere, r: -1 }, { ...recs.sphere, r: 0 }, { ...recs.sphere, c: [1, 2] }, { ...recs.sphere, c: [1, 2, NaN] }, { ...recs.sphere, range: [0, 1, 2] }, { ...recs.sphere, type: 'plane' },
  { ...recs.cone, k: 0 }, { ...recs.cone, k: 1e-10 }, { ...recs.cone, r0: 'x' }, { ...recs.torus, R: 0 }, { ...recs.torus, r: -2 }, { ...recs.revCircle, curve: null }, { ...recs.revCircle, curve: { kind: 'blob' } }, { ...recs.revCircle, curve: { kind: 'circle', c: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], r: 0 } },
  { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, deg: 0 } }, { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, deg: 26 } }, { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, deg: 2.5 } }, { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, P: [1, 2, 3, 4] } }, { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, k: [0, 1] } },
  { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, W: [1, 2] } }, { ...recs.revNurbs, curve: { ...recs.revNurbs.curve, W: [1, 1, 1, 1, 1] } }, { ...recs.extNurbs, d: [0, 0] }, { ...recs.bs33, ud: 0 }, { ...recs.bs33, nu: 3 }, { ...recs.bs33, P: recs.bs33.P.slice(1) }, { ...recs.bs33, uk: recs.bs33.uk.slice(1) },
  { ...recs.bs33, W: [1] }, { ...recs.bs33, ud: 26 }, { ...recs.bs33, nu: 300, nv: 300 }, { ...recs.bs33, P: recs.bs33.P.map(() => 'a') }, { type: 'sphere', c: [0, 0, 0], r: Infinity, range }];
for (const s of [...Object.values(recs), ...bad]) run('read', { s }, () => { const r = S.readSurface(s); return r === null ? null : r.type; });
finish();
