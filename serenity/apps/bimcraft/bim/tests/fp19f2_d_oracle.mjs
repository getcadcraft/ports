// The Node oracle for the pure part of mep-model.js and mep/fittings-catalog.js (BimCraft 0.17.0).
//   node tests/fp19f2_d_oracle.mjs <out-file> <bimcraft-0.17.0 release folder> <scratch dir>
// mep-model.js keeps `reducerFit`, `teeFit`, `zUnder`, ... private: a copy of the unchanged source is written into the scratch dir with
// its relative imports made absolute and one `export { ... }` line added, and that copy is the oracle for them.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const src = fs.readFileSync(path.join(APP, 'mep-model.js'), 'utf8').replace(/from '(\.\.?\/[^']+)'/g, (m, p) => `from '${pathToFileURL(path.resolve(APP, p)).href}'`) + '\nexport { catalogSize, reducerFit, teeFit, sameSpec, zUnder, condensateTees, reseatTees, CARRIER_CLASS, tableOf };\n';
const copy = path.join(path.resolve(process.argv[4]), 'mep-model-x.mjs');
fs.writeFileSync(copy, src);
const MM = await import(pathToFileURL(copy).href), FC = await imp('mep/fittings-catalog.js'), PS = await imp('mep/pipe-specs.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? (Number.isNaN(v) ? null : null) : v)));
const cases = [];
const dc = (a) => (a === undefined ? undefined : JSON.parse(JSON.stringify(a)));
const add = (fn, args, f) => { let out; try { out = clean(f(...args.map(dc))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: clean(args), out }); };

// ---------------------------------------------------------------- stored fields
const VALS = ['first', 'second', 'both', 'x', '', 'FIRST', ' first', null, undefined, 5, true, ['first']];
for (const v of VALS) { add('okMatChange', [v], MM.okMatChange); add('okIndirect', [v], MM.okIndirect); }
for (const v of ['flow', 'return', 'Flow', '', null, undefined, 1]) add('okLeg', [v], MM.okLeg);
for (const v of [' ABC  ', 'a\u0001b\u007fc\u0085d', '\u0000', 'x'.repeat(100), ' ' + 'y'.repeat(79) + ' z', '\u{1F600}'.repeat(90), 'tab\tin\u009fside', null, undefined, 12, '  ', 'ab ' + ' '.repeat(10) + 'cd']) add('okCoupling', [v], MM.okCoupling);
for (const [a, b] of [[50, 80], [50, 30], [-5, 10], [0, 10], [50, 50], [10, -3], [NaN, 5], [5, NaN]]) add('fixtureSweep', [a, b], MM.fixtureSweep);
const PARTS = [{ at: [0, 0, 0], d: [1, 0, 0], m: 100, down: 0, ext: 0 }, { at: [10, 20, 30], d: [0, 1, 0], m: 100, down: 1, ext: 40 }, { at: [10, 20, 30], d: [0, 0, 1], m: 100, down: -1, ext: 40 }, { at: [1, 2, 3], d: [0.6, 0.8, 0], m: 55.5, down: 1 }, { at: [1, 2, 3], d: [1, 0, 0], m: 5, down: -1 }, { at: [1, 2, 3], d: [1, 0, 0], m: 5, down: 0, ext: 7 }, { at: [0, 0, 0], d: [1, 0, 0], m: 5, ext: null }];
for (const p of PARTS) { add('runEnds', [p], MM.runEnds); add('runLen', [p], MM.runLen); }
for (const r of [{ kind: 'pipe' }, { kind: 'duct', system: 'supply' }, { kind: 'duct', system: 'tray' }, { kind: 'duct', system: 'conduit' }, { kind: 'duct' }, { kind: 'duct', system: 'constructor' }, {}, { kind: 'carrier', system: 'tray' }]) { add('runWordKey', [r], MM.runWordKey); add('carrierOf', [r], MM.carrierOf); }
add('carrierOf', [null], MM.carrierOf);
for (const form of ['wye', 'fixture', 'tee', undefined, null, '']) for (const sys of ['san', 'storm', 'cond', 'vent', 'cw', 'hw', 'gas', 'zzz', undefined]) add('doubleKey', [form, sys], MM.doubleKey);
MM.SYSTEM_LOOK.set('pipe:cw', { color: '#1f77b4', name: 'Cold water' }); MM.SYSTEM_LOOK.set('duct:supply', { name: 'Supply' }); MM.SYSTEM_LOOK.set('pipe:hw', { color: '', name: 'HW' });
const LOOK = { 'pipe:cw': '#1f77b4', 'duct:supply': null, 'pipe:hw': '' };
for (const [k, key] of [['pipe', 'cw'], ['duct', 'supply'], ['pipe', 'hw'], ['pipe', 'zz'], ['duct', 'cw']]) add('systemColor', [LOOK, k, key], (look, a, b) => MM.systemColor(a, b));
for (const v of [{ lossPa: 50 }, { lossK: 2.5 }, { lossPa: 50, lossK: 2 }, { lossPa: '', lossK: 3 }, { lossPa: null, lossK: '4' }, { lossPa: -1, lossK: 3 }, { lossPa: 1e5 }, { lossPa: 100001, lossK: 1000 }, { lossK: 1000.0000004 }, { lossK: 1001 }, { lossPa: 'x' }, { lossPa: 0 }, { lossPa: 1.23456789 }, {}, null, undefined, { lossK: '0.0000001' }, { lossPa: ' 5 ' }, { lossPa: [] }, { lossPa: true }]) add('inlineLossOf', [v], MM.inlineLossOf);
for (const pre of ['CABLETRAYSEGMENT', 'CONDUITSEGMENT', '']) add('CARRIER_CLASS', [pre], MM.CARRIER_CLASS);

// ---------------------------------------------------------------- the ASME catalogue
const SIZES = ['1/2', '3/4', '1', '1-1/4', '1-1/2', '2', '2-1/2', '3', '3-1/2', '4', '5', '6', '8', '10', '12', '14', '', 'x', '0.5', 1, null, undefined];
for (const s of SIZES) { add('nps', [s], FC.nps); add('flange', [s], (z) => FC.flange(z)); for (const [a, r] of [[90, 'long'], [90, 'short'], [45, 'long'], [45, 'short'], [30, 'long'], [90, 'weird']]) add('elbow', [s, a, r], (z, an, ra) => FC.elbow(z, { angle: an, radius: ra })); }
add('flange', ['4', 300], (z, c) => FC.flange(z, c)); add('flange', ['2', 150], (z, c) => FC.flange(z, c));
for (const a of ['1/2', '1', '2', '4', '12', '14', 'x']) for (const b of ['1/2', '3/4', '1', '2', '4', '12', '99']) { add('tee', [a, b], (x, y) => FC.tee(x, y)); add('reducer', [a, b], (x, y) => FC.reducer(x, y)); }

// ---------------------------------------------------------------- a spec's fittings table
const RAW = [
  { name: 'Tbl', id: 'ts1', sizes: [{ name: '1', od: 33.4, wall: 3.4, e90: 38, teeRun: 40, teeBranch: 40 }, { name: '2', od: 60.3, wall: 3.9, e90: 76, teeRun: 64, teeBranch: 64 }, { name: '3', od: 88.9, wall: 5.5, e90: 114, teeRun: 86, teeBranch: 86 }, { name: '4', od: 114.3, wall: 6, e90: 152 }], pairs: [{ from: '2', to: '1', length: 76, run: 64, branch: 57 }, { from: '3', to: '2', length: 89 }, { from: '4', to: '1', run: 100, branch: 70 }] },
  { name: 'Plain', id: 'ps1', sizes: [{ name: '1', od: 33.4, wall: 3.4 }, { name: '2', od: 60.3, wall: 3.9 }] },
  { name: 'Odd', id: 'os1', sizes: [{ name: '1', od: 33.4, wall: 3.4, teeRun: 40, teeBranch: 0.5 }, { name: '2', od: 60.3, wall: 3.9, e90: 76 }], pairs: [{ from: '2', to: '1', branch: 5 }] },
];
const SPECS = PS.setModelSpecs(RAW);
const specFx = Object.fromEntries(SPECS.map((s) => [s.id, s]));
const sp = (id) => PS.specById(id);
for (const id of ['ts1', 'ps1', 'os1']) {
  add('hasFittings', [specFx[id]], PS.hasFittings);
  for (const z of ['1', '2', '3', '4', 'x', 1, null]) add('specElbow', [specFx[id], z], PS.specElbow);
  for (const [a, b] of [['1', '1'], ['2', '2'], ['3', '3'], ['2', '1'], ['1', '2'], ['3', '2'], ['4', '1'], ['4', '2'], ['4', '4'], ['x', 'x'], ['1', 'x']]) { add('specTee', [specFx[id], a, b], PS.specTee); add('specReducer', [specFx[id], a, b], PS.specReducer); }
}
for (const s of [null, undefined, { sizes: [] }, { sizes: [{ e90: null }] }, { sizes: [{}], pairs: [] }, { sizes: [{}], pairs: [{}] }]) add('hasFittings', [s], PS.hasFittings);

// ---------------------------------------------------------------- reducerFit / teeFit
const R = (o) => ({ kind: 'pipe', mat: 'steel', size: '4', sec: { p: {} }, ...o });
const SR = (id, size, o = {}) => ({ kind: 'pipe', mat: 'spec:' + id, size, sec: { p: { spec: id, size } }, ...o });
const RUNS = [R({}), R({ size: '2' }), R({ size: '1', catalogue: true }), R({ size: '4', catalogue: true }), R({ size: '2', catalogue: true }), R({ size: '12', catalogue: true }), R({ size: '1/2', catalogue: true }), R({ size: '3/4', catalogue: true }), R({ size: '99', catalogue: true }), R({ size: '4', catalogue: true, noFit: true }), R({ mat: 'copper', size: '4', catalogue: true }), R({ size: '4', catalogue: true, sec: { p: { spec: 'x' } } }), { kind: 'duct', mat: 'steel', size: '4', catalogue: true, sec: { p: {} } },
  SR('ts1', '1'), SR('ts1', '2'), SR('ts1', '3'), SR('ts1', '4'), SR('ts1', '2', { noFit: true }), SR('ps1', '1'), SR('ps1', '2'), SR('os1', '1'), SR('os1', '2'), SR('zz', '1')];
const RUNFX = RUNS;
const specOf = (mat) => (typeof mat === 'string' && mat.startsWith('spec:') ? sp(mat.slice(5)) : null);
void specOf;
for (const a of RUNS) add('catalogSize', [a], MM.catalogSize);
for (const [i, a] of RUNS.entries()) for (const [j, b] of RUNS.entries()) if ((i + j) % 2 === 0 || i < 4 || j < 4) { add('sameSpec', [a, b], MM.sameSpec); add('reducerFit', [a, b], MM.reducerFit); for (const wye of [false, true]) add('teeFit', [a, b, wye], MM.teeFit); }

// ---------------------------------------------------------------- condensate branches
const CR = (guid, pts, slope, o = {}) => ({ guid, system: 'cond', slope, points: pts, ends: [null, null], ...o });
const SETS = [
  [CR('main', [[0, 0, 100], [10000, 0, 100]], 0.01), CR('b1', [[5000, 3000, 250], [5000, 0.5, 80]], 0.01)],
  [CR('main', [[0, 0, 100], [10000, 0, 100]], 0.01), CR('b1', [[5000, 3000, 250], [5000, 0.5, 80]], 0.01), CR('b2', [[2000, 2000, 300], [2000, 0, 120]], 0.02), CR('b3', [[8000, 100, 300], [8000, 0, 100.5]], 0.005)],
  [CR('main', [[0, 0, 100], [10000, 0, 100]], 0.01), CR('b1', [[5000, 3000, 250], [5000, 0.5, 80]], 0.01, { ends: [null, { eq: 'e', port: 'p' }] })],
  [CR('main', [[0, 0, 100], [10000, 0, 100]], 0.01), CR('b1', [[5000, 3000, 250], [5000, 0.5, 80]], 0.01)],
  [CR('a', [[0, 0, 100], [4000, 0, 60]], 0.01), CR('b', [[4000, 0, 60], [8000, 0, 20]], 0.01), CR('c', [[6000, 2000, 200], [6000, 0, 80]], 0.03)],
  [CR('main', [[0, 0, 100], [10000, 0, 100]], 0.01), CR('b1', [[5000, 3000, 250], [5000, 0.5, 80]], 0.01, { system: 'san' })],
  [CR('m', [[0, 0, 0], [0, 0, 0.2], [3000, 0, 50]], 0.02), CR('b', [[1000, 5000, 400], [1000, 0, 49]], 0.01)],
  [],
];
for (const set of SETS) {
  add('condensateTees', [set], (runs) => MM.condensateTees(runs).map((t) => [runs.indexOf(t.br), runs.indexOf(t.main)]));
  add('reseatTees', [set], (runs) => { const tees = MM.condensateTees(runs); const ch = MM.reseatTees(tees); return { changed: [...ch].map((r) => runs.indexOf(r)), slopes: runs.map((r) => r.slope) }; });
}
for (const set of SETS.slice(0, 2).concat([SETS[4], SETS[6]])) for (const [ri, q, tol] of [[0, [5000, 0, 50], 1], [0, [5000, 0, 52], 1], [0, [5000, 0, 53], 'inf'], [0, [5000, 2, 50], 1], [0, [5000, 0.9, 50], 1], [0, [-1, 0, 100], 1], [0, [0, 0, 100], 0], [0, [10000, 0, 0], 1], [0, [10001, 0, 0], 1], [0, [3000, 0, 100], 'inf'], [1, [5000, 2000, 197], 5], [1, [5000, 3000, 250], 1], [1, [5000, 3000, 0], 'inf'], [1, [5000, 0.5, 90], 1]]) if (set[ri]) add('zUnder', [set[ri], q, tol], (r, qq, t) => MM.zUnder(r, qq, t === 'inf' ? Infinity : t));

// ---------------------------------------------------------------- sizing
const PFF = [['steel', '40', 10, 8], ['steel', '40', 100, 8], ['steel', '40', 1000, 5], ['steel', '80', 5, 4], ['copper', 'L', 5, 8], ['copper', 'M', 20, 6], ['pvc', '40', 15, 5], ['pvc-sold', 'PN750', 5, 3], ['acr', 'coil', 1, 8], ['spec:ts1', '', 1, 8], ['spec:ts1', '', 1e-5, 8], ['spec:zz', '', 1, 8], ['nope', 'x', 1, 1], ['steel', '40', 0, 8], ['steel', '40', 10, 0], ['steel', '40', -1, 8], ['steel', '40', 1e9, 8]];
for (const [m, c, q, v] of PFF) for (const u of ['in', 'mm']) add('pipeForFlow', [m, c, q, v, u], MM.pipeForFlow);
for (const o of [{ q: 500, rate: 0.08, shape: 'round' }, { q: 500, rate: 0.08, shape: 'rect', h: 10 }, { q: 500, rate: 0.08, shape: 'oval', h: 8 }, { q: 500, rate: 0.08, shape: 'round', flex: true }, { q: 2000, rate: 0.1, shape: 'rect', h: 12, u: 'in' }, { q: 250, rate: 1, shape: 'round', u: 'mm' }, { q: 250, rate: 1, shape: 'rect', h: 300, u: 'mm' }, { q: 250, rate: 1, shape: 'rect', u: 'mm' }, { q: 0, rate: 1, shape: 'round', u: 'mm' }, { q: 100, rate: 0, shape: 'round' }, { q: 1e6, rate: 5, shape: 'round', u: 'mm' }, { q: 800, rate: 0.08, shape: 'rect', h: 0 }, { q: 800, rate: 0.08, shape: 'zzz' }]) add('ductForFlow', [o], MM.ductForFlow);
for (const [r, u] of [[{ kind: 'duct', flow: 500, shape: 'round', w: 254, h: 254 }, 'in'], [{ kind: 'duct', flow: 500, shape: 'rect', w: 400, h: 300 }, 'in'], [{ kind: 'duct', flow: 250, shape: 'round', w: 300, h: 300, flex: true }, 'mm'], [{ kind: 'duct', flow: 250, shape: 'oval', w: 500, h: 250 }, 'mm'], [{ kind: 'duct', flow: 250, shape: 'rect', w: 500, h: 250, flex: true }, 'mm'], [{ kind: 'duct', flow: 0, shape: 'round', w: 300 }, 'mm'], [{ kind: 'pipe', flow: 5, shape: 'round', w: 300 }, 'mm'], [{ kind: 'duct', flow: 100, shape: 'round', w: 300 }, 'in'], [{ kind: 'duct', flow: 'x', shape: 'round', w: 300 }, 'mm'], [{ kind: 'duct', flow: 300, shape: 'rect', w: 0, h: 300 }, 'mm']]) add('ductLoss', [r, u], MM.ductLoss);

fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_d_oracle.mjs', fixtures: { specs: specFx, raw: RAW }, cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
