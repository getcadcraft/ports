// The Node oracle for fcstd/brep.js (PartCraft 0.17.0): parseBrep over small hand-made "CASCADE Topology" texts (a
// plane-bounded sheet with lines and circles, a periodic B-spline curve and surface, offsets, trims, a triangulation and
// compositions of locations) and over mutations of them (a token cut off, a token replaced by hostile text), plus the
// matrix helpers. The JS is imported as shipped. Writes tests/data/fcstd_brep_oracle.json; tests/fcstd_brep_oracle.rs reads
// it, builds the same mutated texts and compares at 1e-9 (relative).
//   node tests/fcstd_brep_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/fcstd_brep_oracle.json
import { writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node fcstd_brep_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const B = await import(new URL('fcstd/brep.js', appDir).href);

// token lists (the Rust test joins them with one space, as here)
const head = (v) => ['CASCADE', 'Topology', 'V' + v + ',', '(c)', 'Open', 'Cascade'];
const locs = ['Locations', '3', '1', 0, 1, 0, 5, -1, 0, 0, 7, 0, 0, 1, 9, '1', 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, '2', 1, 1, 2, 1, 0];
const c2 = ['Curve2ds', '2', '1', 0, 0, 1, 0, '2', 0, 0, 1, 0, 0, 1, 2.5];
const curves = ['Curves', '6',
  '1', 0, 0, 0, 1, 0, 0,
  '2', 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 5,
  '3', 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 5, 3,
  '6', 1, 2, 0, 0, 0, 1, 1, 0, 1, 2, 0, 2, 0, 3,
  '7', 0, 0, 2, 4, 3, 0, 0, 0, 1, 0, 0, 1, 1, 0, 2, 1, 0, 0, 3, 1, 1, 2, 3,
  '8', 0, 6.28, '1', 0, 0, 0, 0, 0, 1];
const poly = ['Polygon3D', '1', 2, 0, 0.1, 0, 0, 0, 1, 0, 0, 'PolygonOnTriangulations', '1', 2, 0, 1, 'p', 0.1, 1, 0, 1];
const pole3 = (nu, nv, w) => Array.from({ length: nu }, (_, a) => Array.from({ length: nv }, (_, b) => [a, b, a * b, ...(w ? [1 + a + b] : [])])).flat(2);
const surfaces = ['Surfaces', '5',
  '1', 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0,
  '2', 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 2,
  '3', 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 2, 0.5,
  '9', 0, 0, 1, 0, 3, 3, 4, 3, 5, 2, ...pole3(4, 3, false), 0, 1, 1, 1, 2, 1, 3, 1, 4, 1, 0, 4, 1, 4,
  '10', 0, 1, 0, 1, '11', 0.5, '1', 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0];
const tri = ['Triangulations', '1', 3, 1, 1, 0, 0.1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 0, 1, 2];
const shapes = (ns = 7) => ['TShapes', '' + ns,
  'Ve', 0.001, 0, 0, 0, 0, 0, '0101101', '*',
  'Ve', 0.001, 1, 0, 0, 0, 0, '0101101', '*',
  'Ed', 0.001, 1, 1, 0, 1, 1, 0, 0, 5, 0, '0101101', '+7', 0, '-6', 0, '*',
  'Wi', '0101101', '+5', 0, '*',
  'Fa', 0, 0.001, 1, 0, '0101101', '+4', 0, '*',
  'Sh', '0100101', '+3', 0, '-3', 1, '*',
  'So', '0100101', '+2', 0, '*',
  '+1', 2];
const base = (v, extra = {}) => [...head(v), ...locs, ...c2, ...curves, ...poly, ...surfaces, ...(extra.tri ? tri : ['Triangulations', '0']), ...shapes()];
const bases = [base(1), base(2), base(3), base(3, { tri: true })];
const periodic = [...head(3), 'Locations', '0', 'Curve2ds', '0', 'Curves', '2',
  '7', 0, 1, 3, 4, 5, 0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 2, 1, 3, 1, 4, 1,
  '7', 1, 1, 2, 3, 4, 0, 0, 0, 1, 1, 0, 0, 2, 1, 1, 0, 3, 0, 1, 1, 1, 2, 1, 3, 1,
  'Polygon3D', '0', 'PolygonOnTriangulations', '0', 'Surfaces', '2',
  '9', 1, 0, 1, 1, 2, 2, 3, 3, 4, 4, ...pole3(3, 3, true), 0, 1, 1, 1, 2, 1, 3, 1, 0, 1, 1, 1, 2, 1, 3, 1,
  '9', 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, ...pole3(2, 2, false), 0, 2, 1, 2, 0, 1, 1, 1, 2, 1,
  'Triangulations', '0', 'TShapes', '0'];
bases.push(periodic);
const empty = [...head(1), 'Locations', '0', 'Curve2ds', '0', 'Curves', '0', 'Polygon3D', '0', 'PolygonOnTriangulations', '0', 'Surfaces', '0', 'Triangulations', '0', 'TShapes', '0'];
bases.push(empty, [...empty, '*']);

const text = (toks) => toks.join(' ');
const run = (f) => { try { return { ok: f() }; } catch (e) { return { error: e.code, what: e.vars?.what ?? null, msg: e.message }; } };
const cases = [];
const enc = (o) => JSON.parse(JSON.stringify(o, (k, v) => (v === undefined ? null : typeof v === 'number' && !Number.isFinite(v) ? null : v)));
bases.forEach((toks, b) => cases.push({ kind: 'base', b, tokens: toks, out: enc(run(() => B.parseBrep(text(toks)))) }));
// header and whitespace variants: whole texts
const raw = [
  '', 'hello', 'CASCADE Topology V4', 'CASCADE Topology V1 no more', 'CASCADE Topology V1\nLocations 0 Curve2ds',
  'CASCADE Topology V4 CASCADE Topology V2 Locations 0 Curve2ds 0 Curves 0 Polygon3D 0 PolygonOnTriangulations 0 Surfaces 0 Triangulations 0 TShapes 0',
  '  \n\t CASCADE Topology V2\r\n Locations 0\r\n Curve2ds 0\r\n Curves 0\r\n Polygon3D 0\r\n PolygonOnTriangulations 0\r\n Surfaces 0\r\n Triangulations 0\r\n TShapes 0\r\n\r\n',
  text(empty).replace('Locations 0', 'Locations 1 1 0 0 0 0 0 0 0 0 0 0 0 0').replace('V1', 'V2'),
  text(empty).replace('Locations 0', 'Locations 2 1 1 0 0 0 0 1 0 0 0 0 1 0 0 2 1 -1 1 1 0'),
  text(empty).replace('Locations 0', 'Locations 2 1 1 0 0 0 0 0 0 0 0 0 0 0 2 1 -1 0'),
  text(empty).replace('Locations 0', 'Locations 1 3'),
  text(empty).replace('Locations 0', 'Locations 1 2 1 1 0'),
  text(empty).replace('Locations 0', 'Locations 1 2 0'),
  text(empty).replace('Locations 0', 'Locations 99999'),
  text(empty).replace('Locations 0', 'Locations 1 1 0x10 0 0 0 0 0 0 0 0 0 0 0'),
  text(empty).replace('Locations 0', 'Locations 1 1 1e0 0 0 0 0 1 0 0 0 0 1 0'),
  text(empty).replace('Curves 0', 'Curves 1 1 0 0 0 1 0 0').replace('Locations 0', 'Locations 0 '),
  text(empty).replace('Curves 0', 'Curves 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 1 0 0 0 0 0 0'),
  text(empty).replace('Curve2ds 0', 'Curve2ds 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1 9 1'),
  text(empty).replace('Surfaces 0', 'Surfaces 1 6 1 2 3 8 0 0 2 1 1 0 0 0 0 0 0'),
  text(empty).replace('Curves 0', 'Curves 1 7 0 1 2 2 2 0 0 0 1 0 0 0 1 1 1 1'),
  text(empty).replace('Curves 0', 'Curves 1 7 0 1 1 2 2 0 0 0 1 0 0 0 1 1 1 1'),
  text(empty).replace('Curves 0', 'Curves 1 7 0 0 1 2 2 0 0 0 1 0 0 0 1 101 1 1'),
  text(empty).replace('Curves 0', 'Curves 1 7 0 0 1 2 2 0 0 0 1 0 0 0 1 100 0'),
  text(empty).replace('TShapes 0', 'TShapes 1 Qq 0 0 0 0'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 0000000 * * '),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 000000 *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 0000010 *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 0000000 * +1'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 0000000 * +1 0'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 5 1 0 1 0 0 0 0 0 0 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 3 0.5 1 2 0 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 9 0 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Wi 0000000 +1 0 * *'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 +1 0 * +1 0'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 +2 0 * +1 0'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 x2 0 * +1 0'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 +1 0 * i2 0'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 +1.5 0 * *'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 + 0 * *'),
  text(empty).replace('TShapes 0', 'TShapes 2 Wi 0000000 * Wi 0000000 +1 5 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ed 0.1 0 0 1 0 *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ed 0.1 0 0 0 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ed 0.1 0 0 0 8 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ed 0.1 0 0 0 4 x 1 2 3 4 5 6 7 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Fa 0 0.1 5 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Fa 0 0.1 0 4 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Fa 0 0.1 0 0 2 7 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Fa 0 0.1 0 0 0000000 * *'),
  text(empty).replace('TShapes 0', 'TShapes 1 Ve 0.1 1 2 3 0 0 0000000 4C0 3G1 0 *'),
  text(empty).replace('Locations 0', 'Locations 1C0').replace('Curve2ds 0', 'Curve2ds 0CN'),
  text(empty).replace('Locations 0', 'Locations 0C1').replace('Curve2ds 0', 'Curve2ds -0C2'),
  text(empty).replace('Locations 0', 'Locations C0').replace('Curve2ds 0', 'Curve2ds 0'),
  text(empty).replace('Locations 0', 'Locations 0').replace('Curves 0', 'Curves 0x').replace('Curve2ds 0', 'Curve2ds Infinity'),
  text(empty).replace('Triangulations 0', 'Triangulations 1 0 0 0 0.1').replace('V1', 'V3'),
  text(empty).replace('Triangulations 0', 'Triangulations 1 0 0 0 0 0.1').replace('V1', 'V3'),
  text(empty).replace('Polygon3D 0', 'Polygon3D 1 1 1 0.1 0 0 0 0'),
  text(empty).replace('PolygonOnTriangulations 0', 'PolygonOnTriangulations 1 1 0 p 0.1 0'),
  text(empty).replace('PolygonOnTriangulations 0', 'PolygonOnTriangulations 1 1 0 q 0.1 0'),
];
raw.forEach((t, i) => cases.push({ kind: 'raw', text: t, out: enc(run(() => B.parseBrep(t))) }));
// mutations: a token cut off at k (the text ends there), a token replaced
const hostile = ['x', '-1', '1e999', 'NaN', '0.5', '99999', '0', '1', '2', '7', '+3', '*', 'Locations', '-0', ''];
let seed = 12345;
const rnd = (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n; };
for (let b = 0; b < 5; b++) {
  const toks = bases[b];
  for (let k = 3; k < toks.length; k += 11) cases.push({ kind: 'cut', b, at: k, out: enc(run(() => B.parseBrep(text(toks.slice(0, k))))) });
  for (let m = 0; m < 28; m++) {
    const at = 6 + rnd(toks.length - 6), v = hostile[rnd(hostile.length)];
    const t2 = toks.slice(); t2[at] = v;
    cases.push({ kind: 'rep', b, at, val: v, out: enc(run(() => B.parseBrep(text(t2)))) });
  }
}
// the matrix helpers
const mats = [null, [1, 0, 0, 5, 0, 1, 0, 6, 0, 0, 1, 7], [0, -1, 0, 1, 1, 0, 0, 2, 0, 0, 1, 3], [2, 0, 0, 0, 0, 3, 0, 0, 0, 0, 4, 1], [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], [1, 2, 3, 4, 2, 4, 6, 8, 3, 6, 9, 12]];
const helpers = [];
for (const a of mats) {
  const o = { m: a, inv: run(() => B.invert(a)), scale: B.scaleOf(a), point: B.movePoint(a, [1, 2, 3]), dir: B.moveDir(a, [1, -2, 0.5]) };
  for (const b of mats) o['mul' + JSON.stringify(b)] = B.mulM(a, b);
  helpers.push(enc(o));
}
// unwrap
const unw = [
  [[[0, 0], [1, 0], [1, 1], [0, 1]], null, [0, 1, 2, 3, 4], [1, 1, 1, 1, 1], 3, 1],
  [[[0, 0], [1, 0], [1, 1], [0, 1]], [1, 2, 3, 4], [0, 1, 2, 3, 4], [3, 1, 1, 1, 1], 3, 1],
  [[[0, 0], [1, 0]], null, [0, 1], [2, 2], 1, 0],
  [[[0, 0], [1, 0], [1, 1]], null, [0, 1, 2, 3], [1, 1, 1, 1], 3, 1],
  [[[0, 0], [1, 0], [1, 1]], null, [0, 1, 2, 3], [1, 1, 1, 1], 1, 1],
  [[], null, [], [], 2, 1],
  [[[0, 0]], null, [5], [2], 1, 1],
];
const unwrapCases = unw.map(([P, W, K, M, p, periodic]) => enc({ in: { P, W, K, M, p, periodic }, out: run(() => B.unwrap(P, W, K, M, p, periodic)) }));
writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', hostile, cases, helpers, unwrapCases }));
const bad = cases.filter((c) => c.out.error).length;
console.log('ok', cases.length, 'cases,', bad, 'errors');
