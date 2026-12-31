// Oracle for swsketch_load.rs (swsketch.js loadSwSketch, CadCraft 0.17.0):
//   node tests/oracle_js/swsketch_load_oracle.mjs <0.17.0 app dir> [lang dir] > tests/data/swsketch_load_oracle.json
// Each export is opened as the drawing; the objects, layers, meta, constraints, parameters and the report are read back. The catalog is the
// English files laid over each other (en.json, then 0.12.1's), so the notes carry their words.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const LANG = path.resolve(process.argv[3] || path.join(here, '../../../../../assets/lang/cadcraft'));
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const I18n = await imp('i18n.js');
const strings = {};
for (const f of ['en.json', '0.12.1/en.json']) Object.assign(strings, JSON.parse(fs.readFileSync(path.join(LANG, f), 'utf8')));
I18n.init({ strings });
const { Doc } = await imp('doc.js');
const { loadSwSketch } = await imp('swsketch.js');
const pt = (id, x, y, extra = {}) => ({ id, x, y, ...extra });
const line = (id, a, b, extra = {}) => ({ id, type: 'line', a, b, ...extra });
const rel = (type, ...refs) => ({ type, refs });
const dim = (type, value, refs, extra = {}) => ({ type, value, refs, ...extra });
const sketch = (o) => ({ type: 'sketch', name: 'Sketch1', points: [], segments: [], relations: [], dimensions: [], ...o });
const exp = (features, extra = {}) => ({ format: 'cadcraft-sw-export', version: 1, units: 'mm', name: 'part', features, ...extra });
const rect = () => ({
  points: [pt('p1', 0, 0), pt('p2', 100, 0), pt('p3', 100, 50), pt('p4', 0, 50)],
  segments: [line('s1', 'p1', 'p2'), line('s2', 'p2', 'p3'), line('s3', 'p3', 'p4'), line('s4', 'p4', 'p1')],
});
const cases = {
  rect_relations: exp([sketch({ ...rect(), relations: [rel('horizontal', 's1'), rel('vertical', 's2'), rel('horizontal', 's3'), rel('vertical', 's4')] })]),
  rect_dims: exp([sketch({ ...rect(), relations: [rel('horizontal', 's1'), rel('vertical', 's2')], dimensions: [dim('distance', 100, ['s1'], { name: 'D1', full: 'D1@Sketch1' }), dim('distance', 50, ['s2'], { name: 'D2' })] })]),
  dims_all_kinds: exp([sketch({
    points: [pt('a', 0, 0), pt('b', 10, 0), pt('c', 5, 5), pt('d', 20, 20), pt('e', 30, 20), pt('f', 30, 30), pt('o1', 50, 50), pt('o2', 60, 50)],
    segments: [line('l1', 'a', 'b'), { id: 'ci', type: 'circle', c: 'c', r: 3 }, { id: 'ar', type: 'arc', c: 'd', s: 'e', e: 'f' }, line('l2', 'o1', 'o2')],
    dimensions: [dim('distance', 10, ['l1']), dim('hdistance', 10, ['a', 'b']), dim('vdistance', 4, ['a', 'c']), dim('radius', 3, ['ci']), dim('diameter', 6, ['ci']), dim('radius', 10, ['ar']), dim('angle', 45, ['l1', 'l2']), dim('distance', 7, ['l1', 'c']), dim('distance', 8, ['c', 'l1'])],
  })]),
  origin: exp([sketch({ points: [pt('a', 3, 4)], relations: [], dimensions: [dim('hdistance', 3, ['O', 'a']), dim('vdistance', 4, ['O', 'a'])] })]),
  construction: exp([sketch({ points: [pt('a', 0, 0, { construction: true }), pt('b', 5, 0), pt('c', 9, 9)], segments: [line('s1', 'a', 'b', { construction: true }), { id: 'c1', type: 'circle', c: 'b', r: 2, construction: true }] })]),
  shared_points: exp([sketch({ points: [pt('a', 0, 0), pt('b', 5, 0), pt('c', 5, 5)], segments: [line('s1', 'a', 'b'), line('s2', 'b', 'c'), { id: 'ar', type: 'arc', c: 'a', s: 'b', e: 'c' }] })]),
  relations_many: exp([sketch({
    points: [pt('a', 0, 0), pt('b', 10, 1), pt('c', 0, 10), pt('d', 10, 11), pt('m', 5, 0.5), pt('k', 20, 20), pt('k2', 25, 20)],
    segments: [line('l1', 'a', 'b'), line('l2', 'c', 'd'), { id: 'ci', type: 'circle', c: 'k', r: 3 }, { id: 'ci2', type: 'circle', c: 'k2', r: 3 }],
    relations: [rel('parallel', 'l1', 'l2'), rel('midpoint', 'm', 'l1'), rel('midpoint', 'a', 'ci'), rel('equal', 'ci', 'ci2'), rel('concentric', 'ci', 'ci2'), rel('tangent', 'l1', 'ci'), rel('tangent', 'ci', 'l1'), rel('coincident', 'l1', 'a'), rel('coincident', 'a', 'c'), rel('perpendicular', 'l1', 'l2'), rel('collinear', 'l1', 'l2'), rel('symmetric', 'a', 'b', 'l1'), rel('fix', 'l1'), rel('fix', 'a'), rel('fix', 'ci')],
  })]),
  relations_unknown: exp([sketch({ ...rect(), relations: [rel('horizontal', 's1'), rel('swirl', 's1'), rel('Zigzag'.repeat(10), 's2'), rel('swirl', 's3')], dimensions: [dim('ordinate', 5, ['s1']), dim('chamfer', 5, ['s1'], { name: 'x' })] })]),
  refused: exp([sketch({ ...rect(), relations: [rel('horizontal', 's1'), rel('horizontal', 's1'), rel('vertical', 's1'), rel('equal', 's1', 'p1'), rel('parallel', 's1', 's1')] })]),
  names: exp([sketch({ ...rect(), dimensions: [dim('distance', 100, ['s1'], { name: 'sin' }), dim('distance', 50, ['s2'], { name: 'W' }), dim('distance', 100, ['s3'], { name: 'W' }), dim('distance', 50, ['s4'], { name: '1bad' })] })]),
  globals_equations: exp([sketch({ ...rect(), relations: [rel('horizontal', 's1'), rel('vertical', 's2')], dimensions: [dim('distance', 100, ['s1'], { name: 'D1', full: 'D1@Sketch1' }), dim('distance', 50, ['s2'], { name: 'D2', full: 'D2@Sketch1' })] })], {
    globals: [{ name: 'W', expr: '120' }, { name: 'H', expr: '"W" / 2' }, { name: 'Bad', expr: '"Nope@Other" + 1' }, { name: 'sin', expr: '1' }, { name: 'Worse', expr: '2 +' }, { name: 'S', expr: 'sqr(4) + sgn(-2) + atn(1)' }, { name: 'odd name', expr: '1' }, { expr: '1' }, { name: 'Q', expr: '"D1@Sketch1" * 2' }],
    equations: [{ lhs: '"D1@Sketch1"', rhs: '"W"' }, { lhs: '"D2"', rhs: '"H" + "D1"' }, { lhs: '"W"', rhs: '5' }, { lhs: '"Nope"', rhs: '1' }, { lhs: 'D1@Sketch1', rhs: '"X@Y"' }, { lhs: '"D2@Sketch1"', rhs: '"1"' }, { rhs: '1' }],
  }),
  equation_quotes: exp([sketch({ ...rect(), dimensions: [dim('distance', 100, ['s1'], { name: 'D1' })] })], {
    globals: [{ name: 'A', expr: '"bad name here" + 1' }, { name: 'B', expr: '""' }, { name: 'C', expr: '"' }, { name: 'D', expr: '"D1" + "D1@Sketch1" + "D1@Other"' }],
    equations: [{ lhs: '"D1"', rhs: '"A@Sketch1"' }],
  }),
  several: exp([sketch({ name: 'First', ...rect() }), sketch({ name: 'Second', points: [pt('a', 1, 1)], plane: { name: 'Top' } }), sketch({ name: 'Third', suppressed: true, points: [pt('a', 2, 2)] })]),
  pick_second: { pick: 'Second', exp: exp([sketch({ name: 'First', ...rect() }), sketch({ name: 'Second', points: [pt('a', 1, 1)], plane: { name: 'Top' } })]) },
  pick_missing: { pick: 'Nope', exp: exp([sketch({ name: 'First', ...rect() }), sketch({ name: 'Second', points: [pt('a', 1, 1)] })]) },
  suppressed_plane: exp([sketch({ suppressed: true, plane: 'Front', points: [pt('a', 1, 1)] })]),
  unnamed_export: exp([sketch({ points: [pt('a', 1, 1)] })], { name: undefined }),
  bad_not_export: { format: 'nope' },
  bad_version: { format: 'cadcraft-sw-export', version: 2, features: [] },
  bad_no_sketches: exp([{ type: 'boss', name: 'x' }]),
  bad_point: exp([sketch({ points: [pt('a', NaN, 0)] })]),
  bad_segment: exp([sketch({ points: [pt('a', 0, 0)], segments: [line('s', 'a', 'zz')] })]),
};
const out = {};
for (const [name, c] of Object.entries(cases)) {
  const doc = new Doc();
  const e = c.exp || c;
  const r = loadSwSketch(doc, JSON.parse(JSON.stringify(e)), c.pick || 'First');
  const strip = (o) => { const x = { ...o }; delete x.id; delete x.key; return x; };
  out[name] = {
    input: e, pick: c.pick || 'First', result: r,
    ents: r.ok ? doc.all().map(strip) : [],
    layers: r.ok ? [...doc.layers.values()].map((l) => ({ name: l.name, color: l.color })) : [],
    meta: r.ok ? { name: doc.meta.name, units: doc.meta.units, source: doc.meta.source, format: doc.meta.format } : null,
    constraints: r.ok ? JSON.parse(JSON.stringify(doc.constraints)) : [],
    params: r.ok ? JSON.parse(JSON.stringify(doc.params)) : null,
    undo: r.ok ? [doc.undoStack.length, doc.redoStack.length] : null,
    ids: r.ok ? doc.all().map((x) => x.id) : [],
  };
}
console.log(JSON.stringify(out));
