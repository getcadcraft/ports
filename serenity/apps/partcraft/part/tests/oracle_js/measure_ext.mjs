// Node oracle for measure.js (0.17.0) and diameter.js: faceInfo (+ boundaryOf, loopLength, facetStrip), trueArc, axisAngles, exactEdges,
// boundsOf, roundPair / roundOf / mainOf, the words in every unit system (lengthWords, areaWords, volumeWords, plateRow, plateWords,
// quickWords, stabilityRows), diameterText, stripDiameter. measure.js does not export faceInfo, trueArc, plateRow, words and wordsOf:
// a copy with one more export line runs from a temporary folder whose other modules are links to the app's.
//   node tests/oracle_js/measure_ext.mjs <partcraft-0.17.0>/app > tests/data/measure_ext_oracle.json
import { pathToFileURL, fileURLToPath } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync, statSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const here = path.dirname(fileURLToPath(import.meta.url));
const tmp = mkdtempSync(path.join(tmpdir(), 'measure-ext-'));
for (const f of readdirSync(appDir)) if (f !== 'measure.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'measure.js'), readFileSync(path.join(appDir, 'measure.js'), 'utf8') + '\nexport { faceInfo, facetStrip, trueArc, plateRow, words, wordsOf, loopLength };\n');
const url = (f) => pathToFileURL(path.join(tmp, f)).href;
// the strings the Rust t() has (lang/en.json and lang/0.14.0/en.json): the others come back as their key on both sides
const strings = { ...JSON.parse(readFileSync(path.join(here, '../../lang/en.json'), 'utf8')), ...JSON.parse(readFileSync(path.join(here, '../../lang/0.14.0/en.json'), 'utf8')) };
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings });
const Me = await import(url('measure.js'));
const Dm = await import(url('diameter.js'));
rmSync(tmp, { recursive: true, force: true });

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v))));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, input, fn) => cases.push({ op, input: J(input), out: run(fn) });

// ---- builds
const f32 = (a) => Array.from(Float32Array.from(a));
function meshOf(verts, tris, face) {
  return { positions: f32(verts.flat()), indices: tris.flat(), triFace: face };
}
const boxV = (x, y, z) => [[0, 0, 0], [x, 0, 0], [x, y, 0], [0, y, 0], [0, 0, z], [x, 0, z], [x, y, z], [0, y, z]];
const boxT = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
const boxF = [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5];
const box = (x, y, z) => meshOf(boxV(x, y, z), boxT, boxF);
// a prism on an n-gon (radius r, height h): top, bottom and n side quads
function prism(n, r, h, cx = 0, cy = 0) {
  const v = [], t = [], f = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; v.push([cx + r * Math.cos(a), cy + r * Math.sin(a), 0]); }
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; v.push([cx + r * Math.cos(a), cy + r * Math.sin(a), h]); }
  const cb = v.length; v.push([cx, cy, 0], [cx, cy, h]);
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; t.push([cb, j, i]); f.push(0); }
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; t.push([cb + 1, n + i, n + j]); f.push(1); }
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; t.push([i, j, n + j], [i, n + j, n + i]); f.push(2 + i, 2 + i); }
  return meshOf(v, t, f);
}
// a plate with a square hole: top face only (z = h), as quads between the outer and the hole
function plate(o, ih, h) {
  const O = [[-o, -o], [o, -o], [o, o], [-o, o]], I = [[-ih, -ih], [ih, -ih], [ih, ih], [-ih, ih]], v = [], t = [], f = [];
  O.forEach((p) => v.push([p[0], p[1], h])); I.forEach((p) => v.push([p[0], p[1], h]));
  for (let k = 0; k < 4; k++) { const k2 = (k + 1) % 4; t.push([k, k2, 4 + k2], [k, 4 + k2, 4 + k]); f.push(0, 0); }
  return meshOf(v, t, f);
}
const idsOf = (m, face) => m.triFace.map((x, i) => (x === face ? i : -1)).filter((i) => i >= 0);
const IDM = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const MOVED = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 10, 5, -3, 1];
const edgeOf = (a, b, id) => ({ a, b, at: a.map((x, i) => (x + b[i]) / 2), len: Math.hypot(...a.map((x, i) => x - b[i])), type: 'line', key: 'e' + id });
function exactBox(x, y, z) {
  const V = boxV(x, y, z), pairs = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
  const edges = pairs.map(([a, b], i) => edgeOf(V[a], V[b], i));
  const edgeSegs = f32(pairs.flatMap(([a, b]) => [...V[a], ...V[b]]));
  const m = box(x, y, z); m.edgeSegs = edgeSegs; m.segEdge = pairs.map((_, i) => i);
  const planes = [{ n: [0, 0, -1], o: [0, 0, 0], at: [x / 2, y / 2, 0], area: x * y }, { n: [0, 0, 1], o: [0, 0, z], at: [x / 2, y / 2, z], area: x * y }, { n: [0, -1, 0], o: [0, 0, 0], at: [x / 2, 0, z / 2], area: x * z }, { n: [1, 0, 0], o: [x, 0, 0], at: [x, y / 2, z / 2], area: y * z }, { n: [0, 1, 0], o: [0, y, 0], at: [x / 2, y, z / 2], area: x * z }, { n: [-1, 0, 0], o: [0, 0, 0], at: [0, y / 2, z / 2], area: y * z }];
  return { exact: true, mesh: m, edges, faces: planes.map((p, i) => ({ type: 'plane', name: 'f' + i, ...p })) };
}
const builds = {
  box: { exact: false, mesh: box(10, 20, 30) },
  prism: { exact: false, mesh: prism(24, 5, 10) },
  coarse: { exact: false, mesh: prism(6, 5, 10) },
  plate: { exact: false, mesh: plate(10, 4, 2) },
  'exact-box': exactBox(10, 20, 30),
  'krn-exact': { ...exactBox(10, 20, 30), exact: false, krn: { method: 'exact' } },
  'named-cyl': { exact: false, named: true, mesh: prism(24, 5, 10), faces: [{ type: 'cylinder', r: 5, area: 300, at: [5, 0, 5], name: 'wall', axis: { o: [0, 0, 0], d: [0, 0, 1] } }, { type: 'plane', n: [0, 0, 1], o: [0, 0, 10], at: [0, 0, 10], area: 78.5, name: 'top' }, { type: 'revolution-face', area: 12, at: [3, 0, 4], name: 'turned', surf: { type: 'revolution', o: [0, 0, 0], d: [0, 0, 1], curve: { kind: 'nurbs', deg: 1, P: [4, 0, 0, 3, 0, 8], k: [0, 0, 1, 1] }, range: [0, 6.283185307179586, 0, 1] } }] },
  empty: { exact: false, mesh: { positions: [], indices: [], triFace: [] } },
  nomesh: { exact: false },
};
const picks = [];
for (const [name, b] of Object.entries(builds)) {
  const m = b.mesh;
  const fs = m ? [...new Set(m.triFace || [])].slice(0, 6) : [];
  for (const fc of fs) {
    picks.push([name, { kind: 'face', index: fc, matrix: IDM, local: [1, 2, 3] }]);
    picks.push([name, { kind: 'face', tris: idsOf(m, fc), matrix: MOVED, local: [1, 2, 3] }]);
  }
  picks.push([name, { kind: 'face', index: 0, matrix: MOVED, local: [4, 0.5, 3] }], [name, { kind: 'face', index: 99, tris: [0, 1], local: [0, 0, 0] }], [name, { kind: 'face', index: -1, local: [0, 0, 0] }], [name, { kind: 'face', index: 0.5, tris: [0], local: [0, 0, 0] }]);
}
for (const [name, pick] of picks) K('faceInfo', { name, pick }, () => Me.faceInfo(builds[name], pick));
K('faceInfo', { name: 'named-cyl', pick: { kind: 'face', index: 2, matrix: MOVED, local: [4.5, 0.2, 5] } }, () => Me.faceInfo(builds['named-cyl'], { kind: 'face', index: 2, matrix: MOVED, local: [4.5, 0.2, 5] }));
K('faceInfo', { name: 'named-cyl', pick: { kind: 'face', index: 2, local: [4.5, 0.2, 5] } }, () => Me.faceInfo(builds['named-cyl'], { kind: 'face', index: 2, local: [4.5, 0.2, 5] }));
for (const [name, b] of Object.entries(builds)) {
  K('exactEdges', { name }, () => Me.exactEdges(b));
  if (b.mesh) for (const fc of [0, 1, 2]) K('facetStrip', { name, face: fc }, () => Me.facetStrip(b, idsOf(b.mesh, fc)));
}
K('exactEdges', { name: 'null' }, () => Me.exactEdges(null));

// ---- boundsOf
for (const [name, b] of Object.entries(builds)) {
  if (!b.mesh) continue;
  for (const mx of [null, MOVED]) {
    K('boundsOf', { name, what: {}, mx }, () => Me.boundsOf(b.mesh, {}, mx));
    K('boundsOf', { name, what: { tris: [0, 1] }, mx }, () => Me.boundsOf(b.mesh, { tris: [0, 1] }, mx));
    if (b.mesh.edgeSegs) K('boundsOf', { name, what: { edge: 3, points: [[1, 2, 3]] }, mx }, () => Me.boundsOf(b.mesh, { edge: 3, points: [[1, 2, 3]] }, mx));
    K('boundsOf', { name, what: { points: [[1, 2, 3], [-4, 5, -6]] }, mx }, () => Me.boundsOf(b.mesh, { points: [[1, 2, 3], [-4, 5, -6]] }, mx));
  }
}

// ---- arcs and angles
const circ = { c: [0, 0, 0], n: [0, 0, 1], r: 5 };
for (const [a, b, at, full] of [[[5, 0, 0], [0, 5, 0], [3.5355339059327378, 3.5355339059327378, 0], false], [[5, 0, 0], [0, 5, 0], [-3.5355339059327378, -3.5355339059327378, 0], false], [[5, 0, 0], [5, 0, 0], [-5, 0, 0], true], [[0, 5, 0], [5, 0, 0], [0, -5, 0], false]]) {
  const e = { a, b, at, circ };
  K('trueArc', { e, full }, () => Me.trueArc(e, full));
}
for (const d of [[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 1], [3, -4, 0], [0, 0, 0], [1e-9, 1, 0], [-1, 2, -3]]) K('axisAngles', { d }, () => Me.axisAngles(d));

// ---- round things
const cylInf = (o, d, r, p) => ({ kind: 'face', type: 'cylinder', r, axisLine: { o, d }, p });
const circInf = (c, ax, r) => ({ kind: 'edge', type: 'circle', centre: c, axis: ax, r });
const Z = [0, 0, 1];
const infs = {
  c1: cylInf([0, 0, 0], Z, 5, [5, 0, 2]), c2: cylInf([12, 0, 0], Z, 3, [15, 0, 2]), c3: cylInf([7, 0, 0], Z, 3, [10, 0, 1]), c4: cylInf([1, 0, 0], Z, 1, [2, 0, 1]), c5: cylInf([0, 0, 0], Z, 2, [2, 0, 0]),
  c6: cylInf([0, 0, 5], [0, 0, -1], 8, [8, 0, 5]), c7: cylInf([0, 0, 0], [1, 0, 0], 4, [0, 4, 0]), e1: circInf([0, 0, 3], Z, 5), e2: circInf([20, 0, 3], Z, 5), e3: circInf([0, 0, 0], Z, 0), spot: { kind: 'point', p: [1, 2, 3], face: cylInf([0, 0, 0], Z, 6, [6, 0, 0]) }, plane: { kind: 'face', type: 'plane', n: Z }, c8: cylInf([0, 0, 0], Z, 5, [0, 0, 0]),
};
for (const [a, b] of [['c1', 'c2'], ['c1', 'c3'], ['c1', 'c4'], ['c1', 'c5'], ['c1', 'c6'], ['c1', 'c7'], ['e1', 'e2'], ['c1', 'e2'], ['e1', 'e3'], ['spot', 'c2'], ['plane', 'c1'], ['c8', 'c5'], ['c4', 'c1']]) {
  K('roundPair', { a, b, ia: infs[a], ib: infs[b] }, () => Me.roundPair(infs[a], infs[b]));
  K('mainOf', { a, b, ia: infs[a], ib: infs[b] }, () => ['nearest', 'centre', 'farthest', 'zzz'].map((m) => Me.mainOf(Me.roundPair(infs[a], infs[b]), m)));
}
for (const k of Object.keys(infs)) K('roundOf', { k, inf: infs[k] }, () => Me.roundOf(infs[k]));

// ---- words
const UNITS = [null, {}, { unit: 'mm' }, { unit: 'mm', places: 2 }, { unit: 'cm' }, { unit: 'cm', places: 1 }, { unit: 'm' }, { unit: 'ft' }, { unit: 'in' }, { unit: 'in', places: 3 }, { unit: 'in', style: 'fraction', step: 16 }, { unit: 'in', style: 'fraction', step: 8 }, { unit: 'ftin' }, { unit: 'ftin', places: 1 }, { unit: 'ftin', style: 'fraction', step: 16 },
  { unit: 'own', name: 'span', mark: 'sp', mm: 250 }, { unit: 'in', both: true }, { unit: 'mm', both: true }, { both: true }, { unit: 'cm', both: true }, { unit: 'ft', both: true }, { unit: 'in', style: 'fraction', step: 16, both: true }, { unit: 'mm', places: 1, both: true }];
const NUMS = [0, 1, 12.34567, -5.5, 25.4, 304.8, 1234.5, 1e6, 0.0001, 3.14159, 100, NaN, Infinity, -0.00001, 1e-7];
for (const u of UNITS) for (const x of NUMS) {
  K('lengthWords', { u, x }, () => Me.lengthWords(x, u));
  K('areaWords', { u, x }, () => Me.areaWords(x, u));
  K('volumeWords', { u, x }, () => Me.volumeWords(x, u));
}
for (const u of UNITS) {
  K('words', { u }, () => { const w = Me.words(u); return { len: [1.5, 25.4, 33.3333, NaN].map((v) => w.len(v)), point: [[1, 2, 3], [-25.4, 0.5, 1000], [NaN, 1, 2]].map((p) => w.point(p)), area: w.area(1000, 3), volume: w.volume(50000, 3), row: [3.3, 25.4, 12.7].map((v) => w.row('L', v)), has: !!w.u }; });
  K('plateRow', { u }, () => [-3.5, 0, 3e-5, 5e-5, 2.25, -1e-3].map((y) => { const r = []; Me.plateRow(r, Me.words(u), y); return r; }));
  K('plateWords', { u }, () => [undefined, NaN, 0, 1e-5, 5e-5, 2.5, -2.5, 1234].map((y) => Me.plateWords(y, u)));
  K('quickWords', { u }, () => [[{ length: 12.3456 }], [{ length: 31.4159, r: 5, full: true }], [{ length: 7.85, r: 2.5, full: false }], [{ length: 1 }, { length: 2.005, r: 1, full: true }], Array.from({ length: 21 }, (_, i) => ({ length: i + 0.5 })), [{ length: 5, r: 0, full: true }]].map((e) => Me.quickWords(e, u)));
  K('stabilityRows', { u }, () => [null, { unstable: 'line', height: 12.5, area: 0 }, { unstable: 'point', height: 3 }, { area: 400, height: 25, inside: false }, { area: 400, height: 25, inside: true, tipAngle: 31.4159 }].map((s) => Me.stabilityRows(s, u)));
}
K('quickWords', { u: null, empty: true }, () => Me.quickWords([], null));
for (const s of ['12', 'Ø12', '⌀12', 'ø 12', ' = Ø12', '=ø  3', '  Ø', 'x Ø1', 'ØØ1', '', '= =Ø1', '\u00a0Ø5']) K('stripDiameter', { s }, () => Dm.stripDiameter(s));
for (const [v, g] of [['12', undefined], ['5 mm', ' '], ['', '']]) K('diameterText', { v, g }, () => (g === undefined ? Dm.diameterText(v) : Dm.diameterText(v, g)));
console.log(JSON.stringify({ builds: J(builds), cases }));
