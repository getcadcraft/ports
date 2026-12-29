// Node oracle for sketch-round.js (0.17.0).
//   node tests/sketch_round_oracle.mjs <partcraft-0.17.0>/app > tests/data/sketch_round_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const SR = await import(pathToFileURL(path.join(appDir, 'sketch-round.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(J(args))) });
const vertOf = (tris) => (ti, k) => tris[ti][k];
// triangles of a cylinder (o, d unit, r) from angle a0 for span, height h0..h1, n steps; outward = true: counter-clockwise seen from outside
function cylTris(o, d, r, a0, span, h0, h1, n, outward = true) {
  const w = Math.abs(d[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  const dd = d[0] * w[0] + d[1] * w[1] + d[2] * w[2];
  let x = w.map((c, i) => c - d[i] * dd); const xl = Math.hypot(...x); x = x.map((c) => c / xl);
  const y = [d[1] * x[2] - d[2] * x[1], d[2] * x[0] - d[0] * x[2], d[0] * x[1] - d[1] * x[0]];
  const P = (a, h) => o.map((c, i) => c + d[i] * h + r * (x[i] * Math.cos(a) + y[i] * Math.sin(a)));
  const t = [];
  for (let i = 0; i < n; i++) {
    const a = a0 + span * i / n, b = a0 + span * (i + 1) / n;
    const q = [P(a, h0), P(b, h0), P(b, h1), P(a, h1)];
    t.push(outward ? [q[0], q[1], q[2]] : [q[0], q[2], q[1]], outward ? [q[0], q[2], q[3]] : [q[0], q[3], q[2]]);
  }
  return t;
}
function coneTris(apex, d, k, a0, span, s0, s1, n, outward = true) {   // k = tan(half angle); s: axial height from apex
  const w = Math.abs(d[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  const dd = d[0] * w[0] + d[1] * w[1] + d[2] * w[2];
  let x = w.map((c, i) => c - d[i] * dd); const xl = Math.hypot(...x); x = x.map((c) => c / xl);
  const y = [d[1] * x[2] - d[2] * x[1], d[2] * x[0] - d[0] * x[2], d[0] * x[1] - d[1] * x[0]];
  const P = (a, h) => apex.map((c, i) => c + d[i] * h + k * h * (x[i] * Math.cos(a) + y[i] * Math.sin(a)));
  const t = [];
  for (let i = 0; i < n; i++) {
    const a = a0 + span * i / n, b = a0 + span * (i + 1) / n;
    const q = [P(a, s0), P(b, s0), P(b, s1), P(a, s1)];
    t.push(outward ? [q[0], q[1], q[2]] : [q[0], q[2], q[1]], outward ? [q[0], q[2], q[3]] : [q[0], q[3], q[2]]);
  }
  return t;
}
const U = (v) => { const l = Math.hypot(...v); return v.map((c) => c / l); };
const axes = [[0, 0, 1], [0, 1, 0], [0, 0, -1], [-1, 2, 0.5]];
const meas = [];
axes.forEach((a, i) => {
  const d = U(a), o = [1 + i, -2, 3];
  const full = cylTris(o, d, 5, 0.3, 2 * Math.PI, -2, 7, 12), part = cylTris(o, d, 5, 1.0, 1.7, 0, 4, 5), inward = cylTris(o, d, 5, 0.3, 2 * Math.PI, -2, 7, 12, false);
  const fc = { type: 'cylinder', axis: { o, d }, r: 5 };
  K('measure', { fc, tris: full }, (x) => SR.measureRound(x.fc, x.tris.map((_, k) => k), vertOf(x.tris)), 'cylinder full ' + i);
  K('measure', { fc, tris: part }, (x) => SR.measureRound(x.fc, x.tris.map((_, k) => k), vertOf(x.tris)), 'cylinder part ' + i);
  K('measure', { fc, tris: inward }, (x) => SR.measureRound(x.fc, x.tris.map((_, k) => k), vertOf(x.tris)), 'cylinder inward ' + i);
  const apex = [i, 0.5, -1], kk = 0.4 + 0.1 * i;
  const cf = coneTris(apex, d, kk, 0, 2 * Math.PI, 2, 9, 10), cp = coneTris(apex, d, kk, 0.5, 2.2, 1, 6, 6);
  if (i < 2) meas.push([fc, full], [fc, part], [{ type: 'cone', axis: { o: apex, d }, k: kk }, cf], [{ type: 'cone', axis: { o: apex, d }, surf: { k: kk }, k: 99 }, cp]);
  K('measure', { fc: { type: 'cone', axis: { o: apex, d }, k: kk }, tris: cf }, (x) => SR.measureRound(x.fc, x.tris.map((_, k) => k), vertOf(x.tris)), 'cone full ' + i);
  K('measure', { fc: { type: 'cone', axis: { o: apex, d }, surf: { k: kk }, k: 99 }, tris: cp }, (x) => SR.measureRound(x.fc, x.tris.map((_, k) => k), vertOf(x.tris)), 'cone part ' + i);
  K('fit', { type: 'cylinder', axis: { o, d }, tris: part }, (x) => SR.fitRound(x.type, x.axis, x.tris.map((_, k) => k), vertOf(x.tris)), 'fit cylinder ' + i);
  K('fit', { type: 'cone', axis: { o: [i, 0.5, -1 + 0], d }, tris: cp }, (x) => SR.fitRound(x.type, x.axis, x.tris.map((_, k) => k), vertOf(x.tris)), 'fit cone ' + i);
  K('fit', { type: 'cone', axis: { o: apex, d: d.map((c) => -c) }, tris: cp }, (x) => SR.fitRound(x.type, x.axis, x.tris.map((_, k) => k), vertOf(x.tris)), 'fit cone backwards ' + i);
});
K('measure', { fc: null, tris: [] }, (x) => SR.measureRound(x.fc, [], vertOf([])), 'null face');
K('measure', { fc: { type: 'plane' }, tris: [[[0, 0, 0], [1, 0, 0], [0, 1, 0]]] }, (x) => SR.measureRound(x.fc, [0], vertOf(x.tris)), 'plane');
K('measure', { fc: { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 1 }, tris: [[[1, 0, 0], [0, 1, 0], [-1, 0, 0]]] }, (x) => SR.measureRound(x.fc, [0], vertOf(x.tris)), 'no height');
K('measure', { fc: { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 1 }, tris: [] }, (x) => SR.measureRound(x.fc, [], vertOf([])), 'no triangles');
K('fit', { type: 'cone', axis: { o: [0, 0, 0], d: [0, 0, 1] }, tris: cylTris([0, 0, 0], [0, 0, 1], 2, 0, 6, 0, 5, 8) }, (x) => SR.fitRound(x.type, x.axis, x.tris.map((_, k) => k), vertOf(x.tris)), 'fit cone of a cylinder');
K('fit', { type: 'sphere', axis: { o: [0, 0, 0], d: [0, 0, 1] }, tris: [] }, (x) => SR.fitRound(x.type, x.axis, [], vertOf([])), 'fit sphere');
// steady, frame, map, outline
const frames = [];
const places = [{}, { angle: 30, shift: 2.5 }, { angle: -120, shift: -1, flip: true }, { angle: 400, shift: 0 }];
for (const [fc, tris] of meas) {
  const m = SR.measureRound(fc, tris.map((_, k) => k), vertOf(tris));
  if (!m) continue;
  K('steady', m, (x) => SR.steady(x), 'steady ' + fc.type);
  for (const [pi, pl] of places.entries()) {
    K('frame', { m, pl }, (x) => { const f = SR.roundFrame(x.m, x.pl, 'f1.face'); const mp = SR.roundMap(f.round); const o = SR.roundOutline(f.round);
      const pts = [[0, 0], [1, 2], [-3, 0.5], [4, -4]]; return { f, o, flat: pts.map((p) => mp.toFlat(mp.at(p[0], p[1], 0))), at: pts.map((p) => [mp.at(p[0], p[1], 0.5), mp.normal(p[0], p[1]), mp.angleOf(p[0], p[1])]), poly: SR.wrapPolyline(mp, [[0, 0], [8, 3], [-5, 6]], 0.05), poly2: SR.wrapPolyline(mp, [[0, 0], [40, 0]], 0.5), polyE: SR.wrapPolyline(mp, []), polyOne: SR.wrapPolyline(mp, [[1, 1]]) }; }, 'frame ' + fc.type + ' ' + pi);
    if (pi === 1) K('mirror', { m, pl }, (x) => { const f = SR.roundFrame(x.m, x.pl, ''); const r = { ...f.round, mirrored: true }; const mp = SR.roundMap(r); return { a: mp.at(1, 2, 0), n: mp.normal(1, 2), t: mp.toFlat(mp.at(1, 2, 0)), o: SR.roundOutline(r) }; }, 'mirrored ' + fc.type);
  }
}
for (const [r, s] of [[0.001, 6.283185307179586], [1, 6.283185307179586], [50, 3], [1000, 0.1], [0, 1]]) K('steps', { r, s }, (x) => [SR.arcSteps(x.r, x.s), SR.arcSteps(x.r)], 'arcSteps');
K('is', null, () => [SR.isRoundSketch({ type: 'sketch', plane: { kind: 'round' } }), SR.isRoundSketch({ type: 'sketch', plane: { kind: 'base' } }), SR.isRoundSketch({ type: 'sketch' }), !!SR.isRoundSketch(null), SR.usesRoundSketch({ features: [{ type: 'box' }, { type: 'sketch', plane: { kind: 'round' } }] }), SR.usesRoundSketch({ features: [] })], 'isRoundSketch');
console.log(JSON.stringify({ cases }));
