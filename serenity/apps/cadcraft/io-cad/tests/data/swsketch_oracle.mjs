// CC_APP=<0.17.0 app folder> node swsketch_oracle.mjs > swsketch_oracle.json
// Runs readSwExport of app/swsketch.js on SolidWorks sketch exports (valid, several sketches, suppressed, hostile lists, bad ids, bad
// refs, wrong format / version / units, strings with and without a BOM). Error texts come from the app's own catalog through t();
// the port gives the catalog key and the fills, so the oracle re-reads them from the English catalog is not needed: the port is
// compared on `ok`, the sketches and the error KEY (found by looking the text up in the 0.17.0 English catalog).
import { readFileSync } from 'node:fs';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const I = await import(A + '/i18n.js');
// every message is "<key> v=<version> n=<name> w=<what>": the key and the fills the app gave t() are visible in the error text
const src = readFileSync(A + '/swsketch.js', 'utf8');
const keys = new Set([...src.matchAll(/t\('(swsketch\.[a-z_.]+)'/g)].map((m) => m[1]).concat(['swsketch.bad.globals', 'swsketch.bad.equations']));
I.init({ locale: 'en', strings: Object.fromEntries([...keys].map((k) => [k, k + ' v={version} n={name} w={what}'])) });
const S = await import(A + '/swsketch.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const pt = (id, x, y, extra = {}) => ({ id, x, y, ...extra });
const good = { format: 'cadcraft-sw-export', version: 1, units: 'mm', features: [{ type: 'sketch', name: 'Sketch1', plane: 'Front', points: [pt('p1', 0, 0), pt('p2', 10, 0), pt('p3', 5, 5, { construction: true })], segments: [{ id: 's1', type: 'line', a: 'p1', b: 'p2' }, { id: 's2', type: 'arc', c: 'p1', s: 'p2', e: 'p3' }, { id: 's3', type: 'circle', c: 'p3', r: 2 }], relations: [{ type: 'horizontal', refs: ['s1'] }, { type: 'coincident', refs: ['p1', 'O'] }], dimensions: [{ type: 'distance', value: 10, refs: ['p1', 'p2'], name: 'D1' }] }], globals: [{ name: 'w', expr: '10' }], equations: [{ lhs: '"D1@Sketch1"', rhs: '"w"*2' }] };
const clone = (o) => JSON.parse(JSON.stringify(o));
const mod = (f) => { const o = clone(good); f(o); return o; };
const cases = {
  good, goodString: JSON.stringify(good), bom: '\ufeff' + JSON.stringify(good), notJson: '{oops', bigString: 'x'.repeat(50_000_001), nullIn: null, number: 5, array: [], noFormat: {}, wrongFormat: { format: 'other', version: 1 }, v2: mod((o) => { o.version = 2; }), vStr: mod((o) => { o.version = '1'; }), vLong: mod((o) => { o.version = 'x'.repeat(30); }),
  unitsIn: mod((o) => { o.units = 'in'; }), unitsNone: mod((o) => { delete o.units; }), noFeatures: mod((o) => { delete o.features; }), featuresObj: mod((o) => { o.features = {}; }), tooManyFeatures: mod((o) => { o.features = Array.from({ length: 5001 }, () => ({ type: 'other' })); }),
  noSketch: mod((o) => { o.features = [{ type: 'extrude' }, null, 5]; }), unnamed: mod((o) => { o.features[0].name = ''; }), blankName: mod((o) => { o.features[0].name = '   '; }), nameNum: mod((o) => { o.features[0].name = 5; }),
  listsBad: mod((o) => { o.features[0].points = {}; }), tooManyPts: mod((o) => { o.features[0].points = Array.from({ length: 50001 }, (_, i) => pt('q' + i, 0, 0)); }),
  pointNoId: mod((o) => { o.features[0].points[0].id = ''; }), pointBadId: mod((o) => { o.features[0].points[0].id = 'a b'; }), pointDup: mod((o) => { o.features[0].points[1].id = 'p1'; }), pointNaN: mod((o) => { o.features[0].points[0].x = 'x'; }), pointHuge: mod((o) => { o.features[0].points[0].y = 1e9; }), pointNull: mod((o) => { o.features[0].points[0] = null; }), pointLongId: mod((o) => { o.features[0].points[0].id = 'a'.repeat(61); }), pointDotId: mod((o) => { o.features[0].points[0].id = 'a.b@c-d_e'; }),
  segDup: mod((o) => { o.features[0].segments[1].id = 's1'; }), segPtId: mod((o) => { o.features[0].segments[0].id = 'p1'; }), lineMissing: mod((o) => { o.features[0].segments[0].b = 'zz'; }), arcMissing: mod((o) => { o.features[0].segments[1].e = 'zz'; }), circleNoR: mod((o) => { delete o.features[0].segments[2].r; }), circleR0: mod((o) => { o.features[0].segments[2].r = 0; }), circleMissing: mod((o) => { o.features[0].segments[2].c = 'zz'; }), segType: mod((o) => { o.features[0].segments[0].type = 'spline'; }),
  relBad: mod((o) => { o.features[0].relations[0].refs = 'x'; }), relMany: mod((o) => { o.features[0].relations[0].refs = ['s1', 's1', 's1', 's1']; }), relMissing: mod((o) => { o.features[0].relations[0].refs = ['nope']; }), relNoType: mod((o) => { delete o.features[0].relations[0].type; }), relNull: mod((o) => { o.features[0].relations.push(null); }), rel3: mod((o) => { o.features[0].relations[0].refs = ['s1', 'p1', 'O']; }),
  dimBad: mod((o) => { o.features[0].dimensions[0].value = 'x'; }), dimNameNum: mod((o) => { o.features[0].dimensions[0].name = 5; }), dimNoName: mod((o) => { delete o.features[0].dimensions[0].name; }), dimRefs: mod((o) => { o.features[0].dimensions[0].refs = ['p1', 'p2', 'p3', 's1']; }), dimMissing: mod((o) => { o.features[0].dimensions[0].refs = ['zzz']; }),
  suppressed: mod((o) => { o.features[0].suppressed = 1; }), noPlane: mod((o) => { delete o.features[0].plane; }), longName: mod((o) => { o.features[0].name = 'N'.repeat(200); }), noLists: mod((o) => { const f = o.features[0]; delete f.points; delete f.segments; delete f.relations; delete f.dimensions; }),
  two: mod((o) => { o.features.push({ type: 'sketch', name: 'Sketch2', points: [pt('a', 1, 1)], segments: [] }); }), twoFirstBad: mod((o) => { o.features.push({ type: 'sketch', name: '', points: [] }); }),
  globalsBad: mod((o) => { o.globals = {}; }), equationsBad: mod((o) => { o.equations = 'x'; }), globalsMany: mod((o) => { o.globals = Array.from({ length: 2001 }, () => ({})); }), equationsMany: mod((o) => { o.equations = Array.from({ length: 5001 }, () => ({})); }), globalsNone: mod((o) => { delete o.globals; delete o.equations; }),
};
const out = { cases: [] };
for (const [name, v] of Object.entries(cases)) {
  let r; try { r = J(S.readSwExport(v)); } catch (e) { r = { threw: String(e).slice(0, 60) }; }
  const big = JSON.stringify(v ?? null).length > 20000;
  if (r.exp) r.exp = true;
  out.cases.push({ name, input: big ? { gen: name } : J(v), r });
}
console.log(JSON.stringify(out));
