// Node oracle for import-place.js (0.17.0).
//   node tests/import_place_oracle.mjs <partcraft-0.17.0>/app > tests/data/import_place_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const IP = await import(url('import-place.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(args)) });
const rz = (d) => { const c = Math.cos(d * Math.PI / 180), s = Math.sin(d * Math.PI / 180); return [c, -s, 0, s, c, 0, 0, 0, 1]; };
// cleanPlace
const places = [
  { r: IP.IDENTITY, t: [0, 0, 0] }, { r: rz(30), t: [1, 2, 3] }, { r: rz(90), t: [1e-13, 5, -2] }, { r: [2, 0, 0, 0, 1, 0, 0, 0, 1], t: [0, 0, 0] },
  { r: [1, 0, 0, 0, 1, 0, 0, 0, -1], t: [0, 0, 0] }, { r: IP.IDENTITY, t: [2e7, 0, 0] }, { r: IP.IDENTITY, t: [0, 0] }, null, [1], { r: 'x', t: [0, 0, 0] },
  { r: [0, 1, 0, -1, 0, 0, 0, 0, 1], t: [0, 0, 0] }, { r: [1.0000001, 0, 0, 0, 1, 0, 0, 0, 1], t: [0, 0, 0] },
];
for (const p of places) K('clean', p, (a) => IP.cleanPlace(a), 'cleanPlace');
for (const p of places) K('zero', p, (a) => IP.isZero(a), 'isZero');
// point / direction / stepMaps / compose / inverse / matrix4
const P1 = IP.cleanPlace({ r: rz(30), t: [1, 2, 3] }), P2 = IP.cleanPlace({ r: rz(90), t: [5, 0, -2] });
K('point', { p: P1, q: [1, 2, 3] }, (a) => [IP.point(a.p, a.q), IP.direction(a.p, a.q), IP.point(IP.noPlace(), a.q), IP.direction(null, a.q)], 'point direction');
K('maps', {}, () => { const out = []; for (const f of [{ up: 'y' }, { up: 'z' }, {}, { up: 'y', place: P1 }, { up: 'z', place: P2 }, { up: 'y', place: IP.noPlace() }]) for (const s of [1, 25.4, 0.001]) { const m = IP.stepMaps(f, s); out.push(m.at(1, 2, 3), m.dir(1, 2, 3)); } return out; }, 'stepMaps');
K('compose', { a: P1, b: P2 }, (a) => [IP.compose(a.a, a.b), IP.compose(a.b, a.a), IP.inverse(a.a), IP.compose(a.a, IP.inverse(a.a)), IP.matrix4(a.a), IP.transpose(a.a.r)], 'compose inverse matrix4 transpose');
K('uses', {}, () => [IP.usesImportPlace({ features: [{ type: 'import', place: P1 }] }), IP.usesImportPlace({ features: [{ type: 'import', place: IP.noPlace() }] }), IP.usesImportPlace({ features: [{ type: 'extrude', place: P1 }] }), IP.usesImportPlace({}), IP.usesImportPlace({ features: [null, { type: 'import' }] })], 'usesImportPlace');
K('move', {}, () => { const a = Float32Array.from([1, 2, 3, 4, 5, 6.5]); IP.movePositions(a, P1); const b = Float32Array.from([1, 2, 3]); const c = IP.movePositions(b, IP.noPlace()); return [Array.from(a), Array.from(b), c === b]; }, 'movePositions');
// angles
for (const ang of [[0, 0, 0], [90, 0, 0], [0, 90, 0], [0, 0, 90], [30, 40, 50], [180, 0, 0], [-45, 10, 270], [10, 90, 20], [10, -90, 20], [0, 450, 0], [360, 360, 360], [12.5, -33.3, 77.7]]) {
  K('angles', ang, (a) => { const r = IP.fromAngles(a); return { r, back: IP.anglesOf(r), turnAngle: IP.turnAngle(r) }; }, 'fromAngles/anglesOf/turnAngle');
}
for (const [pl, pv] of [[P1, [0, 0, 0]], [P1, [10, 20, 30]], [null, [1, 1, 1]], [P2, [0, 0, 0]]]) {
  K('typed', { pl, pv }, (a) => { const t = IP.typedOf(a.pl, a.pv); return { t, back: IP.fromTyped(t, a.pv) }; }, 'typedOf/fromTyped');
}
// three point
const tri = (p) => p;
const sets = [
  [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[0, 0, 0], [1, 0, 0], [0, 1, 0]]],
  [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[1, 2, 3], [1, 2, 4], [1, 3, 3]]],
  [[[0, 0, 0], [10, 0, 0], [0, 10, 0]], [[5, 5, 5], [5, 15, 5], [-5, 5, 5]]],
  [[[0, 0, 0], [1, 0, 0], [2, 0, 0]], [[0, 0, 0], [1, 0, 0], [0, 1, 0]]],
  [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[0, 0, 0], [1, 1, 1], [2, 2, 2]]],
  [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[0, 0, 0], [2, 0, 0], [0, 1, 0]]],
  [[[1, 1, 1], [1, 1, 1], [1, 1, 1]], [[0, 0, 0], [1, 0, 0], [0, 1, 0]]],
  [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[0, 0, 0], [-1, 0, 0], [0, -1, 0]]],
  [[[3, 4, 5], [10, 4, 5], [3, 12, 5]], [[3, 4, 5], [3, 4, 12], [3, 12, 5]]],
  [[[0, 0, 0], [100, 0, 0], [0, 100, 0]], [[0, 0, 0], [0, 0, 100], [0, 100, 0]]],
];
for (const [f, t] of sets) K('three', { f, t }, (a) => [IP.threePoint(a.f, a.t), IP.inLine(a.f), IP.inLine(a.t)], 'threePoint');
// flatRegion: a cube-ish mesh with a bumpy top, and a noisy plane
function grid(nx, ny, f, step = 1) {
  const P = [], I = [];
  for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) P.push(i * step, j * step, f(i, j));
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { const a = j * (nx + 1) + i, b = a + 1, c = a + nx + 1, d = c + 1; I.push(a, b, d, a, d, c); }
  return { P, I };
}
const flat = grid(6, 5, () => 0), tilt = grid(6, 5, (i, j) => 0.01 * i), bump = grid(8, 8, (i, j) => (i >= 4 ? 3 : 0)), noisy = grid(10, 10, (i, j) => 0.001 * ((i * 7 + j * 3) % 5)), steep = grid(6, 6, (i, j) => i * 1.2);
const soup = { P: [0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0], I: [0, 1, 2, 3, 4, 5, 6, 7, 8] };
const degenerate = { P: [0, 0, 0, 1, 0, 0, 2, 0, 0], I: [0, 1, 2] };
for (const [nm, m] of [['flat', flat], ['tilt', tilt], ['bump', bump], ['noisy', noisy], ['steep', steep], ['soup', soup], ['degenerate', degenerate]]) {
  for (const [seed, angle] of [[0, undefined], [3, 3], [5, 20], [1, 0], [2, 100], [-1, 3], [1000, 3], [1.5, 3]]) {
    K('flat', { m: nm, seed, angle, P: m.P, I: m.I }, () => IP.flatRegion(Float32Array.from(m.P), Uint32Array.from(m.I), seed, angle), 'flatRegion ' + nm);
  }
}
// turnOnto / ontoPlane
for (const [a, b] of [[[0, 0, 1], [0, 0, 1]], [[0, 0, 1], [0, 0, -1]], [[1, 0, 0], [-1, 0, 0]], [[0, 1, 0], [0, 0, 1]], [[0.6, 0.8, 0], [0, 0, 1]], [[0, 0, 1], [1e-13, 0, 1]]]) {
  const u = (v) => { const l = Math.hypot(...v); return v.map((x) => x / l); };
  K('onto', { a: u(a), b: u(b) }, (x) => IP.turnOnto(x.a, x.b), 'turnOnto');
}
for (const [area, plane, opt] of [
  [{ o: [1, 2, 3], n: [0, 0, 1] }, { o: [0, 0, 10], n: [0, 0, 1] }, {}],
  [{ o: [1, 2, 3], n: [0, 0, 1] }, { o: [0, 0, 10], n: [0, 0, 1] }, { toward: 'plane', flip: true }],
  [{ o: [1, 2, 3], n: [0, 0, -1] }, { o: [0, 0, 10], n: [0, 0, 1] }, { toward: 'plane' }],
  [{ o: [1, 2, 3], n: [0, 0, -1] }, { o: [0, 0, 10], n: [0, 0, 1] }, { toward: 'face' }],
  [{ o: [0, 0, 0], n: [0, 1, 0] }, { o: [4, 5, 6], n: [3, 0, 4] }, { toward: 'plane' }],
  [{ o: [0, 0, 0], n: [0, 1, 0] }, { o: [4, 5, 6], n: [3, 0, 4] }, { flip: true }],
]) K('plane', { area, plane, opt }, (x) => IP.ontoPlane(x.area, x.plane, x.opt), 'ontoPlane');
// fitPlane lives in refgeom.js, used by flatRegion: checked through it and directly
const RG = await import(url('refgeom.js'));
for (const pts of [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[0, 0, 0], [1, 0, 0.01], [0, 1, 0], [1, 1, -0.01]], [[0, 0, 0], [1, 0, 0], [2, 0, 0]], [[0, 0, 0], [1, 1, 1]], [[0, 0, 0], [4, 0, 0], [0, 3, 0], [4, 3, 0.5], [2, 1, 0.1]]]) K('fit', pts, (a) => RG.fitPlane(a), 'fitPlane');
console.log(JSON.stringify({ cases }));
