// The Node oracle for sketch3d-mesh.js (PartCraft 0.17.0): meshPathFeature, sketch3dOf and stationsOf (private ones through a
// copy of the source under the OS temp directory with the imports made absolute and the functions exported; the JS under
// test is unchanged). Paths are made of lines and NURBS curves (a cubic, a rational quarter circle, a curve with an inner
// knot) joined smoothly or at a corner. The page's catalog is the one the Rust has. Writes tests/data/sketch3d_mesh_oracle.json.
//   node tests/sketch3d_mesh_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/sketch3d_mesh_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node sketch3d_mesh_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const CRV = await import(new URL('nurbs/curve.js', appDir).href);
let src = readFileSync(new URL('sketch3d-mesh.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { sketch3dOf };\n';
const dir = mkdtempSync(join(tmpdir(), 's3m-'));
writeFileSync(join(dir, 'copy.mjs'), src);
const M = await import('file://' + join(dir, 'copy.mjs'));
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : typeof x === 'number' && !Number.isFinite(x) ? null : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const fail = (m) => { throw new Error(m); };

// meshPathFeature
const s3 = (id) => ({ id, type: 'sketch3d' });
const part = { features: [s3('a'), s3('b'), { id: 'c', type: 'sketch' }, { id: 'L', lref: true }, { id: 'M', lref: false }] };
const fs = [
  { type: 'sweep', path: [{ sketch: 'a' }] }, { type: 'sweep', path: [{ sketch: 'a' }, { sketch: 'b' }] }, { type: 'sweep', path: [{ sketch: 'c' }] }, { type: 'sweep', path: [] }, { type: 'sweep' }, { type: 'extrude', path: [{ sketch: 'a' }] },
  { type: 'pipe', path: [{ sketch: 'a' }] }, { type: 'pipe', path: [{ sketch: 'a' }], bend: 2 }, { type: 'pipe', path: [{ sketch: 'a' }], bend: 0 },
  { type: 'sweep', path: [{ sketch: 'a' }], helix: true }, { type: 'sweep', path: [{ sketch: 'a' }], twist: 10 }, { type: 'sweep', path: [{ sketch: 'a' }], twist: 0 }, { type: 'sweep', path: [{ sketch: 'a' }], scale: 1 }, { type: 'sweep', path: [{ sketch: 'a' }], scale: 2 }, { type: 'sweep', path: [{ sketch: 'a' }], scale: null }, { type: 'sweep', path: [{ sketch: 'a' }], taper: 3 },
  ...['guide', 'fixed', 'binormal', 'frenet', ''].map((o) => ({ type: 'sweep', path: [{ sketch: 'a' }], orient: o })),
  { type: 'sweep', path: [{ edge: { faces: ['L.start', 'L.end'] } }] }, { type: 'sweep', path: [{ edge: { faces: ['L.start', 'M.end'] } }] }, { type: 'sweep', path: [{ edge: { faces: ['M.start'] } }] }, { type: 'sweep', path: [{ edge: { faces: [] } }] }, { type: 'sweep', path: [{ edge: { faces: [12, 'L.x'] } }] }, { type: 'sweep', path: [{ edge: { faces: ['L.s'] } }, { sketch: 'b' }] },
  { type: 'sweep', path: [{ edge: null, sketch: 'a' }] }, { type: 'sweep', path: [{ sketch: 7 }] },
];
for (const f of fs) run('meshPathFeature', { f, part }, () => M.meshPathFeature(f, part));

// sketch3dOf
{
  const features = [{ id: 'a', type: 'sketch3d', sketch3d: { n: 1 } }, { id: 'b', type: 'sketch3d' }, { id: 'c', type: 'sketch', sketch3d: { n: 3 } }];
  const results = new Map([['a', { sketch3d: { n: 10 } }], ['b', {}], ['c', { sketch3d: { n: 30 } }], ['z', { sketch3d: { n: 99 } }]]);
  const resObj = { a: { sketch3d: { n: 10 } }, b: {}, c: { sketch3d: { n: 30 } }, z: { sketch3d: { n: 99 } } };
  for (const it of [{ sketch: 'a' }, { sketch: 'b' }, { sketch: 'c' }, { sketch: 'q' }, { sketch: 5 }, {}, { sketch: 'z' }]) {
    const ctx = { part: { features }, results };
    run('sketch3dOf', { features, results: resObj, it }, () => M.sketch3dOf(ctx, it));
  }
  const ctx2 = { part: { features }, results: new Map() };
  run('sketch3dOf', { features, results: {}, it: { sketch: 'a' } }, () => M.sketch3dOf(ctx2, { sketch: 'a' }));
}

// stationsOf
const line = (a, b) => ({ a, b });
const withCurve = (c, a, b) => ({ a: a || CRV.point(c, CRV.domain(c)[0]), b: b || CRV.point(c, CRV.domain(c)[1]), curve: c });
const cubic = { deg: 3, knots: [0, 0, 0, 0, 1, 1, 1, 1], cvs: [[0, 0, 0], [1, 0, 0], [2, 1, 0], [3, 1, 0]], w: null };
const cubic2 = { deg: 3, knots: [0, 0, 0, 0, 0.5, 1, 1, 1, 1], cvs: [[0, 0, 0], [1, 0, 0], [2, 1, 0], [3, 1, 1], [4, 1, 1]], w: null };
const quarter = CRV.arc([0, 0, 0], [1, 0, 0], [0, 1, 0], 2, 0, Math.PI / 2);
const half = CRV.arc([0, 0, 0], [1, 0, 0], [0, 1, 0], 2, 0, Math.PI);
const straightQ = { deg: 2, knots: [0, 0, 0, 2, 2, 2], cvs: [[0, 0, 0], [1, 0, 0], [3, 0, 0]], w: null };
const chains = {
  'one line': [line([0, 0, 0], [3, 0, 0])],
  'two lines straight': [line([0, 0, 0], [3, 0, 0]), line([3, 0, 0], [5, 0, 0])],
  'two lines at a corner': [line([0, 0, 0], [3, 0, 0]), line([3, 0, 0], [3, 2, 0])],
  'line then straight curve': [line([-1, 0, 0], [0, 0, 0]), withCurve(straightQ)],
  'cubic': [withCurve(cubic)],
  'cubic with an inner knot': [withCurve(cubic2)],
  'quarter circle': [withCurve(quarter)],
  'quarter circle then a line along its end tangent': [withCurve(quarter), line([0, 2, 0].map((x, i) => (i === 0 ? 0 : x)), [-3, 2, 0])],
  'quarter circle then a line at a corner': [withCurve(quarter), line([0, 2, 0], [0, 2, 3])],
  'line along the start tangent then a quarter circle': [line([2, -3, 0], [2, 0, 0]), withCurve(quarter)],
  'half circle': [withCurve(half)],
  'cubic into a line': [withCurve(cubic), line([3, 1, 0], [6, 1, 0])],
  'cubic into a line at a corner': [withCurve(cubic), line([3, 1, 0], [3, 4, 0])],
  'three pieces': [line([-2, 0, 0], [0, 0, 0]), withCurve(cubic), line([3, 1, 0], [6, 1, 0])],
  'empty': [],
  'zero length line': [line([1, 1, 1], [1, 1, 1])],
  'two zero length lines': [line([1, 1, 1], [1, 1, 1]), line([1, 1, 1], [1, 1, 1])],
  'curve with one knot': [{ a: [0, 0, 0], b: [1, 0, 0], curve: { deg: 1, knots: [0, 0, 0, 0], cvs: [[0, 0, 0], [1, 0, 0]], w: null } }],
};
for (const [name, order] of Object.entries(chains)) run('stationsOf', { name, order }, () => M.stationsOf(order, fail));
writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', cases }));
console.log('ok', cases.length, 'cases,', cases.filter((c) => c.out.error).length, 'errors');
for (const c of cases) if (c.out.error) console.log(c.fn, JSON.stringify(c.input.name ?? ''), c.out.error.slice(0, 80));
