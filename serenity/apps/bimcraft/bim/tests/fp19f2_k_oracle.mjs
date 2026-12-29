// The Node oracle for the rule logic of view-filters.js (BimCraft 0.17.0).
//   node tests/fp19f2_k_oracle.mjs <out-file> <bimcraft-0.17.0 release folder> <scratch dir>
// view-filters.js reads and writes through the ModelWriter and imports the views: a copy of the unchanged source is written into the scratch dir with
// those imports replaced by stubs (`op`, `ids`, `readPlanViews`, `templateOfView`, `readLevels`) and `project` giving `w.project`.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
let src = fs.readFileSync(path.join(APP, 'view-filters.js'), 'utf8');
src = src.replace(/^import .*$/gm, '').replace(/^const project = .*$/m, 'const project = (w) => w.project; const op = (fn) => (ed) => fn(ed); const readPlanViews = () => new Map(), templateOfView = () => "", readLevels = () => [];');
const copy = path.join(path.resolve(process.argv[4]), 'view-filters-x.mjs');
fs.writeFileSync(copy, src);
const VF = await import(pathToFileURL(copy).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const FX = new Map();
const add = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args: args.map((a) => (a !== null && typeof a === 'object' && FX.has(a) ? { $fx: FX.get(a) } : a)), out }); };
const mkW = (ps) => ({ project: 7, readPset: () => ps, rows: null, upsertPset(id, name, rows) { this.rows = [id, name, rows]; } });
const G = 'ABCDEFGHIJKLMNOPQRSTUV';
const KEYS = ['3d', '3d:saved view', '3d:', '3d:' + 'x'.repeat(80), '3d:' + 'x'.repeat(81), '3d:a\nb', 'plan:' + G, 'plan:' + G.slice(1), 'rcp:' + G, 'section:' + G, 'elevation:north', 'elevation:up', 'callout:callout-3', 'callout:callout-', 'callout:callout-x', 'tpl:Floor', 'tpl:', 'tpl:' + 'y'.repeat(100), 'tpl:' + 'y'.repeat(101), 'ref:3d', 'ref:2d', '', 'junk', 'tpl:\u00e9\u00e9', '3d:\ud83d\ude00'.repeat(1)];
for (const k of KEYS) add('isFilterKey', [k], VF.isFilterKey);
for (const k of [null, 0, 5, true, ['3d']]) add('isFilterKey', [k], VF.isFilterKey);
for (const n of ['Floor', '', null, 5, 'a:b']) add('tplKey', [n], VF.tplKey);
const R = (o) => ({ name: 'n', field: 'Wall.FireRating', test: 'is', value: '60', color: '#AABBCC', hidden: false, ...o });
const RULES = [[R({}), R({ test: 'isnot', color: '#00ff00' }), R({ test: 'contains', value: 'Ab', hidden: true }), R({ test: 'gt', value: '3.5' }), R({ test: 'lt', value: 'x' }), R({ test: 'empty', value: 'zzz' }), R({ test: 'bogus' }), R({ field: '' }), R({ field: 5 }), R({ color: 'red' }), R({ color: null, hidden: false }), R({ color: null, hidden: true }), R({ hidden: 'yes', color: null }), R({ on: false }), R({ name: 'x'.repeat(100) }), R({ value: 'v'.repeat(400) }), R({ value: null }), R({ value: 5 }), R({ field: 'f'.repeat(301) }), 5, null, 'x', R({ field: 'f'.repeat(300) })], [], null, 'x', {}, Array.from({ length: 50 }, (_, i) => R({ name: 'r' + i, value: String(i) }))];
for (const l of RULES) add('cleanRules', [l], VF.cleanRules);
// matchRule over values
const VALS = [undefined, '', 'Ab', 'abc', '60', 60, 61.5, 'ABC', 0, '0', 'x', true];
for (const test of ['is', 'isnot', 'contains', 'gt', 'lt', 'empty', 'bogus']) for (const value of ['', '60', 'AB', '3.5', 'x', ' 60 ', '1e2', 'abc']) for (const v of VALS) {
  add('matchRule', [v === undefined ? { undef: true } : { v }, { test, value, field: 'f' }], (o, rule) => VF.matchRule({ value: () => (o.undef ? undefined : o.v) }, rule, 1));
}
// resolveFilters over a small index
const TABLE = { 1: { A: 'red', B: 5 }, 2: { A: 'Blue', B: 12 }, 3: { A: '', B: 7.5 }, 4: { B: 'x' }, 5: { A: 'redish', B: 0 }, 6: {} };
const ixOf = (kb) => ({ ids: [1, 2, 3, 4, 5, 6], keyBase: kb, value: (f, id) => TABLE[id]?.[f] });
const RR = (field, test, value, extra = {}) => ({ field, test, value, color: '#112233', hidden: false, on: true, ...extra });
const SETS = [[RR('A', 'is', 'red'), RR('B', 'gt', '6', { color: null, hidden: true })], [RR('A', 'contains', 'red', { color: '#ff0000' }), RR('A', 'is', 'red', { color: '#00ff00' })], [RR('A', 'empty', '', { hidden: true, color: null })], [RR('B', 'lt', '6', { on: false }), RR('B', 'lt', '8')], [RR('A', 'isnot', 'red')], [], [RR('A', 'is', 'x', { on: false })], [RR('B', 'is', '7.5'), RR('B', 'is', '0', { color: '#abcdef' })]];
for (const kb of [0, 1000]) for (const rs of SETS) add('resolveFilters', [kb, rs], (k, r) => { const o = VF.resolveFilters(ixOf(k), r); return { colorOf: [...o.colorOf], hidden: [...o.hidden], hits: o.hits }; });
add('resolveFilters', [0, null], (k, r) => { const o = VF.resolveFilters(ixOf(k), r); return { colorOf: [...o.colorOf], hidden: [...o.hidden], hits: o.hits }; });
// the property set
const T = (rules) => JSON.stringify({ format: 'cadcraft-viewfilters', version: 1, rules });
const PS = { '3d': T([R({})]), ['plan:' + G]: T([R({}), R({ test: 'bogus' })]), 'tpl:Floor': T([R({ hidden: true, color: null })]), 'ref:3d': 'Floor', junk: T([R({})]), ['rcp:' + G]: T([]), ['section:' + G]: 'not json', 'elevation:north': JSON.stringify({ format: 'other', rules: [R({})] }), 'callout:callout-1': '', 'elevation:east': 'null', 'tpl:Other': T([R({ name: 'o' })]) };
FX.set(PS, 'PS');
for (const ps of [PS, {}, null]) {
  add('readViewFilters', [ps], (p) => [...VF.readViewFilters(mkW(p))]);
  for (const [from, to] of [['3d', 'elevation:south'], ['plan:' + G, '3d:x'], ['plan:' + G, 'bad'], ['nope', '3d'], ['tpl:Floor', 'tpl:New'], ['rcp:' + G, '3d']]) add('copyFiltersIn', [ps, from, to], (p, f, t) => { const w = mkW(p); const n = VF.copyFiltersIn(w, f, t); return [n, w.rows]; });
}
for (const k of ['3d', 'plan:' + G, 'bad', 'tpl:Floor', 'ref:3d']) for (const rs of [null, [], [R({})], RULES[0]]) add('setFiltersIn', [k, rs], (key, r) => { const w = mkW({}); VF.setFiltersIn(w, key, r); return w.rows; });
const MAP = () => new Map([['tpl:Floor', [R({})]], ['3d', [R({ test: 'lt' })]], ['plan:' + G, [R({ hidden: true, color: null })]]]);
for (const [key, tpl] of [['3d', 'Floor'], ['3d', 'Nope'], ['3d', ''], ['plan:' + G, 'Floor'], ['plan:' + G, null], ['rcp:' + G, undefined], ['3d', 5]]) add('effectiveFilters', [key, tpl ?? null], (k, t) => VF.effectiveFilters(MAP(), k, t ?? undefined));
const VIEW = { lines: [[0, 0, 1, 1, 5], [0, 0, 2, 2, 6], [0, 0, 3, 3], [0, 0, 4, 4, null], [0, 0, 5, 5, 0]], fadedLines: [[0, 0, 1, 1, 5]], demoLines: 5, cuts: [{ key: 5 }, { key: 7 }, { key: null }, {}], fadedCuts: [], faces: [{ key: 6 }, { key: 5, z: 1 }], other: 'x' };
FX.set(VIEW, 'VIEW');
for (const ks of [[5], [6, 7], [], [0], [99]]) add('withoutKeys', [VIEW, ks], (v, k) => VF.withoutKeys(v, new Set(k)));
add('withoutKeys', [null, [5]], (v, k) => VF.withoutKeys(v, new Set(k)));
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_k_oracle.mjs', fixtures: { PS, VIEW }, cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
