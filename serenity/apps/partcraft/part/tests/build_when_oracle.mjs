// Node oracle for build-when.js (conditionStates, whenOff) and pattern-extent.js (usesExtent, usesPatternExtent, extentOf) (0.17.0).
//   node tests/build_when_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/build_when_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const BW = await import(url('build-when.js'));
const PE = await import(url('pattern-extent.js'));
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const v = (name, expr) => ({ name, expr });
const f = (id, buildWhen, o = {}) => ({ id, type: 'extrude', ...(buildWhen === undefined ? {} : { buildWhen }), ...o });
const parts = [
  { features: [] }, { features: [f('f1')] }, { features: [f('f1', 'holes > 0')], params: { vars: [v('holes', '0')] } }, { features: [f('f1', 'holes > 0')], params: { vars: [v('holes', '2')] } },
  { features: [f('f1', 'holes > 0'), f('f2', 'w - 5'), f('f3', 'w - 10'), f('f4', '')], params: { vars: [v('holes', '0'), v('w', '10')] } }, { features: [f('f1', 'nope > 0')], params: { vars: [v('holes', '1')] } }, { features: [f('f1', 'nope > 0')] },
  { features: [f('f1', '1 +')] }, { features: [f('f1', '1 / 0')] }, { features: [f('f1', '0')] }, { features: [f('f1', '-0')] }, { features: [f('f1', '0 * 1')] }, { features: [f('f1', 'x')], params: { vars: [v('x', 'y'), v('y', 'x')] } },
  { features: [f('f1', 'a'), f('f1', 'b')], params: { vars: [v('a', '0'), v('b', '1')] } }, { features: [f('f1', 'a'), f('f1', 'b')], params: { vars: [v('a', '1'), v('b', '0')] } }, { features: [f('f1', 5)] }, { features: [f('f1', true)] }, { features: [f('f1', ' 0 ')] }, { features: [f('f1', 'sqrt(-1)')] }, { features: [f('f1', 'floor(x) - 3')], params: { vars: [v('x', '3.5')] } },
  { features: [f('f1', 'n')], params: { vars: [v('n', '0')] } }, { features: [f('f1', 'n')], params: {} }, { features: [f('f1', 'n')], params: { vars: [] } }, { features: [f('f1', 'n')], params: null }, { features: [f('f1', 'x == 2')], params: { vars: [v('x', '2')] } }, { features: [f('f1', 'x > 1 ? 1 : 0')], params: { vars: [v('x', '0')] } },
  { features: [f('f1', 'x > 1')], params: { vars: [v('x', '0'), v('x', '5')] } }, { features: [f('f1', 'x')], params: { vars: [v('x', '')] } },
];
parts.forEach((p) => { C('conditionStates', { part: p }, () => [...BW.conditionStates(p)].map(([id, s]) => ({ id, ...s }))); C('whenOff', { part: p }, () => [...BW.whenOff(p)]); });
const lp = (o = {}) => ({ id: 'f1', type: 'lpattern', count: 3, ...o });
const feats = [lp(), lp({ both: true }), lp({ both: 1 }), lp({ extent: 'length' }), lp({ extent: 'face' }), lp({ extent: 'point' }), lp({ extent: 'spacing' }), lp({ extent: 'bogus' }), lp({ extent: 5 }), lp({ count2: 2 }), lp({ count2: 2, both2: true }), lp({ count2: 1, both2: true }), lp({ count2: 1, extent2: 'length' }), lp({ count2: 3, extent2: 'face' }), lp({ count2: 2.5, extent2: 'face' }), lp({ count2: '3', extent2: 'face' }), lp({ count2: 3, extent2: 'spacing', both: true }), lp({ count2: 3, extent2: 'nope' }),
  { id: 'f2', type: 'extrude', both: true, extent: 'length' }, { id: 'f2', type: 'cpattern', extent: 'length' }, {}, lp({ both2: true }), lp({ count2: 0, both2: true, extent2: 'point' })];
feats.forEach((x) => { C('usesExtent', { f: x }, () => PE.usesExtent(x)); for (const s of ['', '2']) C('extentOf', { f: x, s }, () => PE.extentOf(x, s)); });
C('usesPatternExtent', { part: { features: [] } }, () => PE.usesPatternExtent({ features: [] }));
C('usesPatternExtent', { part: { features: [lp(), lp({ both: true })] } }, () => PE.usesPatternExtent({ features: [lp(), lp({ both: true })] }));
C('usesPatternExtent', { part: { features: [lp(), { id: 'f2', type: 'extrude' }] } }, () => PE.usesPatternExtent({ features: [lp(), { id: 'f2', type: 'extrude' }] }));
C('consts', {}, () => ({ EXTENTS: PE.EXTENTS }));
console.log(JSON.stringify({ cases }));
