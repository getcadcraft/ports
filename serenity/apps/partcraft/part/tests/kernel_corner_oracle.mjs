// Node oracle for the Corner chamfer (kernel.js cornerTools, 0.17.0) on the real manifold-3d wasm: boxes and an L-shaped block rebuilt
// with kernel.js, each result summarised (statuses and messages, volume, area, bounding box, face names and types):
//   node tests/kernel_corner_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/kernel_corner_oracle.json
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const wasm = await (await import(pathToFileURL(path.resolve(process.argv[3])).href)).default();
wasm.setup();
const K = await import(url('kernel.js'));

const poly = (P) => { const e = []; P.forEach(([x, y], i) => e.push({ id: 'ap' + i, type: 'point', x, y })); P.forEach((_, i) => e.push({ id: 'al' + i, type: 'line', p1: 'ap' + i, p2: 'ap' + ((i + 1) % P.length) })); return { seq: 99, entities: e, constraints: [] }; };
const BOX = [[0, 0], [20, 0], [20, 12], [0, 12]];
const LSHAPE = [[0, 0], [20, 0], [20, 10], [10, 10], [10, 20], [0, 20]];
const part = (shape, chamfer) => ({ format: 'partcraft', version: 2, name: 'B', units: 'mm', resolution: 32, seq: 100, rollback: null, features: [
  { id: 's1', type: 'sketch', name: 's1', plane: { kind: 'base', name: 'front' }, sketch: poly(shape) },
  { id: 'f2', type: 'extrude', name: 'Box', sketch: 's1', op: 'add', end: 'blind', depth: 8, two: false, reverse: false },
  ...(chamfer ? [{ id: 'f3', type: 'chamfer', name: 'Corner', mode: 'corner', d: 2, edges: [], ...chamfer }] : [])] });
const c = (faces, at) => ({ faces, at });
const TOP = c(['f2.end', 'f2.side:al1', 'f2.side:al2'], [20, 12, 8]);
const ORIGIN = c(['f2.side:al0', 'f2.side:al3', 'f2.start'], [0, 0, 0]);
const ORIGIN_X = c(['f2.side:al0', 'f2.side:al1', 'f2.start'], [20, 0, 0]);
const cases = [
  ['one corner', BOX, { corners: [TOP] }],
  ['three distances', BOX, { corners: [TOP], three: true, d: 2, d2: 3, d3: 1.5 }],
  ['two corners', BOX, { corners: [TOP, ORIGIN], d: 1.5 }],
  ['same corner twice', BOX, { corners: [TOP, TOP], d: 1.5 }],
  ['both ends of an edge fit', BOX, { corners: [ORIGIN, ORIGIN_X], d: 7 }],
  ['both ends of an edge do not fit', BOX, { corners: [ORIGIN, ORIGIN_X], three: true, d: 2, d2: 11, d3: 2 }],
  ['both ends of an edge, three distances fit', BOX, { corners: [ORIGIN, ORIGIN_X], three: true, d: 2, d2: 10, d3: 2 }],
  ['too long', BOX, { corners: [TOP], d: 15 }],
  ['whole edge', BOX, { corners: [TOP], d: 8 }],
  ['corner gone', BOX, { corners: [c(['f2.end', 'f2.side:al1', 'nope'], [20, 12, 8])] }],
  ['no corner picked', BOX, { corners: [] }],
  ['distance zero', BOX, { corners: [TOP], d: 0 }],
  ['one distance negative', BOX, { corners: [TOP], three: true, d: 2, d2: -1, d3: 2 }],
  ['inside corner of an L', LSHAPE, { corners: [c(['f2.end', 'f2.side:al2', 'f2.side:al3'], [10, 10, 8])] }],
  ['outside corner of an L', LSHAPE, { corners: [c(['f2.end', 'f2.side:al1', 'f2.side:al2'], [20, 10, 8])] }],
  ['no position kept', BOX, { corners: [{ faces: ['f2.end', 'f2.side:al1', 'f2.side:al2'] }] }],
  ['no chamfer', BOX, null],
];
const r6 = (x) => +x.toFixed(6);
const out = [];
for (const [name, shape, ch] of cases) {
  const p = part(shape, ch);
  const r = K.regenerate(p, wasm, { batch: false });
  const results = Object.fromEntries([...r.results].map(([k, v]) => { const { lost, solve, ...rest } = v; return [k, rest]; }));
  const st = r.stats ? { volume: r6(r.stats.volume), area: r6(r.stats.area), tris: r.stats.tris, bodies: r.stats.bodies, bbox: { min: r.stats.bbox.min.map(r6), max: r.stats.bbox.max.map(r6) }, faces: r.stats.faces } : null;
  out.push({ name, part: p, results, stats: st, faces: (r.faces || []).map((f) => f.name + '|' + f.type).sort() });
}
process.stdout.write(JSON.stringify({ cases: out }));
