// Node oracle for drawing-dim-store.js, dim-figures.js and the reading half of drawing-color.js (0.17.0).
//   node tests/drawing_dim_store_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_dim_store_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const S = await import(url('drawing-dim-store.js'));
const F = await import(url('dim-figures.js'));
const K = await import(url('drawing-color.js'));
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const clone = (x) => (x === undefined ? undefined : JSON.parse(JSON.stringify(x)));
const U = '$undefined';
const un = (v) => (v === undefined ? U : v);

// ---- colors
for (const v of ['#FF0000', '#c0161c', '#000000', '#00000', '#gggggg', 'red', '', 5, null, undefined, '#AbCdEf', ' #ffffff', '#ffffff ', '#12345678', '#0000000']) C('readColor', { v: un(v) }, () => K.readColor(v));
for (const v of [{ notes: '#FF0000', dims: '#000000', balloons: '#abcdef', symbols: 'x', other: '#ffffff' }, {}, null, undefined, 5, { notes: '#000000' }]) { C('readColors', { v: un(v) }, () => K.readColors(v)); C('readLineColors', { v: un(v) }, () => K.readLineColors(v)); }
C('readLineColors', { v: { visible: '#112233', hidden: '#445566', center: '#778899', section: '#AABBCC', tangent: '#DDEEFF', x: '#ffffff' } }, () => K.readLineColors({ visible: '#112233', hidden: '#445566', center: '#778899', section: '#AABBCC', tangent: '#DDEEFF', x: '#ffffff' }));

// ---- dim-figures
for (const [v, d] of [[1.005, undefined], [12.3456, 2], [0, 0], [-0.004, undefined], [1e6, 3], [2.5, undefined], [1.235, 2], [100, undefined], [0.1 + 0.2, undefined], [-3.999, 1]]) C('fmtNum', { v, dec: un(d) }, () => F.fmtNum(v, d));
const tolIn = [{}, { plus: 0.1 }, { plus: 0.1, minus: 0.05 }, { upper: 40.1, lower: 39.9 }, { upper: 39, lower: 40 }, { upper: 40 }, { plus: 0.1, upper: 40 }, { plus: 'x' }, { plus: '' }, { plus: null, minus: 0.2 }, { plus: 1e7 }, { plus: -1e6 }, { plus: 0.1, dec: 2 }, { dec: 5 }, { dec: 1.5 }, { dec: '2' }, { dec: null }, { dec: '' }, { dec: 0 }, { dec: 4 }, { dec: -1 }, { lower: 1 }, { minus: -0.2, plus: -0.1 }, { plus: true }];
tolIn.forEach((s) => C('tolFields', { src: s }, () => F.tolFields(s)));
for (const f of ['H7', 'h6', 'JS7', 'js11', 'ZC18', 'zc01', 'H0', 'H19', 'H', '7', 'h', 'H07', 'A1', 'CD10', 'cd9', 'EF1', 'FG2', 'I7', 'L7', 'H18 ', ' H7', 'k5', 'Js7', 5, null, undefined, 'H8x', 'ZA1', 'za12', 'N0', 'n01']) C('isFit', { v: un(f) }, () => F.isFit(f));
const markIn = [{}, { fit: 'H7' }, { fit: ' h6 ' }, { fit: 'bad' }, { fit: 5 }, { fit: '' }, { fit: null }, { basic: true }, { ref: true }, { basic: true, ref: true }, { basic: true, fit: 'H7' }, { ref: true, plus: 0.1 }, { basic: true, upper: '' }, { basic: 1 }, { basic: true, minus: null }, { ref: true, lower: 0 }, { fit: 'H7', plus: 0.1 }];
markIn.forEach((s) => C('markFields', { src: s }, () => F.markFields(s)));
const T = I18N.t;
for (const a of [{ upper: 40.1, lower: 39.9 }, { upper: 40.1 }, { lower: 3 }, { plus: 0.1, minus: 0.05 }, { plus: -0.1 }, { minus: 0.25 }, { plus: 0, minus: 0 }, {}, { plus: 0.123456, minus: -0.1 }, { upper: 0.00001 }]) C('tolWords', { a }, () => F.tolWords(a, T));
const sk = [undefined, null, {}, { tol: { plus: 0.1 } }, { tol: { plus: 0.1, minus: 0.1 } }, { tol: { upper: 5, lower: 4 } }, { tol: { upper: 5 } }, { tol: { plus: 'x' } }, { tol: { plus: 0.1, upper: 5 } }, { tol: 5 }, { tol: [] }, { dec: 2 }, { dec: 5 }, { dec: 1.5 }, { tol: { minus: 0.3 }, dec: 0 }, { tol: { plus: 0.2, minus: 0.1 }, dec: 4 }, { tol: { plus: 0, minus: 0 } }, { tol: { lower: 0 } }, { tol: { plus: -0.1, minus: -0.1 } }];
sk.forEach((c) => { C('sketchTol', { c: un(c) }, () => F.sketchTol(c)); for (const v of [10, 0]) C('drawingTol', { c: un(c), value: v }, () => F.drawingTol(c, v, T)); });
const sp = [[], [{ at: 5 }], [{ at: 0 }, { at: 1 }, { at: 2 }], [{ at: 10 }, { at: 0 }, { at: 5 }], [{ at: 0, fixed: 0 }, { at: 0.5 }, { at: 1 }], [{ at: 3 }, { at: 3 }, { at: 3 }, { at: 3 }], [{ at: 0 }, { at: 1, fixed: 20 }, { at: 2 }, { at: 30 }], [{ at: -5 }, { at: -5.1 }, { at: 20, fixed: 19 }, { at: 19.5 }], [{ at: 1 }, { at: 1 }, { at: 1, fixed: 1 }], [{ at: 0 }, { at: 100 }, { at: 50 }, { at: 51 }, { at: 52 }, { at: 53 }]];
sp.forEach((items) => { C('spread', { items }, () => F.spread(items)); C('spread', { items, gap: 1 }, () => F.spread(items, 1)); });

// ---- the store
const rd = (n) => ({ k: 'uv', uv: [n, n + 1] });
const il = (a, b) => ({ k: 'il', uv: [[a, 0], [b, 1]] });
const ring = { k: 'ring', c: [0, 0], r: 10, n: 4, holes: [] };
const rA = [rd(1)];
const base = (o = {}) => ({ id: 'm1', view: 'front', type: 'h', off: [1, 2], refs: [rd(1), rd(2)], ...o });
const dimsOk = [
  base(), base({ type: 'v', refs: [rd(1)] }), base({ type: 'aligned' }), base({ type: 'angle', refs: [il(0, 5), il(1, 6), rd(3)] }), base({ type: 'angle' }), base({ type: 'angle', refs: [rd(1)] }),
  base({ type: 'radius', refs: [rd(1)] }), base({ type: 'diameter', refs: [rd(1)] }), base({ type: 'callout', refs: [rd(1)], basic: true }), base({ type: 'radius', refs: [rd(1), rd(2)] }),
  base({ type: 'along', refs: [rd(1), rd(2)], dir: { ref: il(0, 4), square: true } }), base({ type: 'along', refs: [rd(1), rd(2)], dir: { ref: rd(1) } }), base({ type: 'along', refs: [rd(1), rd(2)] }), base({ type: 'along', refs: [rd(1), rd(2)], dir: 5 }), base({ type: 'along', refs: [rd(1), rd(2)], dir: { ref: { k: 'fb', uv: [[0, 0], [1, 1]] }, square: false } }),
  { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', k: 'k3' }, last: { value: 5, text: 'x\u0001y', at: [1, 2] } }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', field: 'depth' } }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', field: 'bad' } },
  { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'g12', k: 'k3' } }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', k: 3 } }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', k: 'k3' }, noTol: true }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', k: 'k3' }, last: { value: 'x', text: 'a', at: [0, 0] } }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f1234567890123456', k: 'k1' } }, { id: 'm2', view: 'iso', type: 'model', off: [0, 0], src: { f: 'f12', k: 'k1234567890' } },
  { id: 'm2', view: 'iso', type: 'model', off: [0, 0] }, base({ noTol: true }),
  base({ last: { text: 'hello\u0007 world'.repeat(20) } }), base({ last: { text: 5 } }), base({ last: null }), base({ last: {} }),
  base({ tol: { kind: 'sym', v: 0.1 } }), base({ tol: { kind: 'sym', v: -0.1 } }), base({ tol: { kind: 'dev', plus: 0.1, minus: -0.1 } }), base({ tol: { kind: 'limits', plus: 1, minus: 'x' } }), base({ tol: { kind: 'fit', code: 'H7' } }), base({ tol: { kind: 'fit', code: 7 } }), base({ tol: { kind: 'fit', code: 'H7'.repeat(10) } }), base({ tol: { kind: 'x' } }), base({ tol: 5 }), base({ tol: null }), base({ tol: 0 }),
  base({ dec: 2 }), base({ dec: 5 }), base({ dec: 1.5 }), base({ dec: null }), base({ pre: 'Ø', post: ' typ' }), base({ pre: '' }), base({ pre: 5 }), base({ post: 'p'.repeat(60) }), base({ pre: null }),
  base({ tan: 'near' }), base({ tan: 'far' }), base({ tan: 'x' }), base({ tan: null }), base({ type: 'angle', refs: [il(0, 5), il(1, 6)], tan: 'near' }), base({ paren: true, basic: true }), base({ basic: true }), base({ basic: 1 }), base({ paren: 1 }), base({ type: 'callout', refs: [rd(1)], basic: true, paren: true }),
  base({ src: 'S_1-a' }), base({ src: 'bad src' }), base({ src: 5 }), base({ src: 'x'.repeat(25) }), base({ end: 'arrow' }), base({ end: 'bogus' }), base({ end: null }), base({ end1: 'dot', end2: 'slash' }), base({ ext1: 'hide', ext2: 'hide' }), base({ ext1: 'show' }), base({ ext1: null }),
  base({ color: '#FF0000' }), base({ color: '#000000' }), base({ color: 'x' }), base({ th: 5 }), base({ th: 1 }), base({ th: 25 }), base({ units: { unit: 'in' } }), base({ units: { unit: 'zz' } }), base({ units: 'in' }), base({ units: null }), base({ units: { unit: 'cm' } }), base({ units: { unit: 'own', name: 'a', mark: 'b', mm: 5 } }),
  base({ id: 'm0' }), base({ id: 'm01' }), base({ id: 'm1234567' }), base({ id: 'm123456' }), base({ id: 5 }), base({ id: 'c1' }), base({ id: undefined }), base({ view: 'v12345' }), base({ view: 'v123456' }), base({ view: 'v0' }), base({ view: 'bad' }), base({ view: 5 }), base({ type: 'nope' }), base({ off: [1] }), base({ off: [1, 2, 3] }), base({ off: [1, 4000] }), base({ off: [1, 'x'] }), base({ off: [1, 1e8] }), base({ off: 5 }), base({ off: [-3000, 3000] }),
  base({ refs: [] }), base({ refs: [rd(1), rd(2), rd(3)] }), base({ refs: [{ k: 'uv' }] }), base({ refs: 'x' }), base({ refs: undefined }), base({ refs: [ring] }), null, 5, 'x', [],
];
const mk = (list) => ({ dims: list });
dimsOk.forEach((m, i) => { C('readDims', { d: mk([m]) }, () => { const out = {}; S.readDims(mk([clone(m)].filter((x) => x !== undefined)), out); return out; }); });
C('readDims', { d: mk([base(), base()]) }, () => { const out = {}; S.readDims(mk([base(), base()]), out); return out; });
C('readDims', { d: mk([base(), base({ id: 'm2', type: 'v', refs: [rd(5)] })]) }, () => { const out = {}; S.readDims(mk([base(), base({ id: 'm2', type: 'v', refs: [rd(5)] })]), out); return out; });
const many = (n, f) => Array.from({ length: n }, (_, i) => f(i));
C('readDims', { many: 'dims800' }, () => { const out = {}; S.readDims({ dims: many(800, (i) => base({ id: `m${i + 1}`, refs: [rd(i)] })) }, out); return { n: out.dims.length }; });
C('readDims', { many: 'dims801' }, () => { const out = {}; S.readDims({ dims: many(801, (i) => base({ id: `m${i + 1}` })) }, out); return out; });
const dimsOnly = (v) => ({ dims: v });
for (const v of [null, [], 'x', {}, 5, undefined]) C('readDims', { d: { dims: un(v) } }, () => { const out = {}; S.readDims({ dims: v }, out); return out; });
const markIn2 = [
  { id: 'c1', view: 'front', kind: 'center', refs: [rd(1)] }, { id: 'c1', view: 'front', kind: 'axis', refs: [rd(1)], past: 3 }, { id: 'c1', view: 'front', kind: 'axis', refs: [rd(1)], past: 60 }, { id: 'c1', view: 'front', kind: 'axis', refs: [rd(1)], past: 0 }, { id: 'c1', view: 'front', kind: 'axis', refs: [rd(1)], past: -1 }, { id: 'c1', view: 'front', kind: 'axis', refs: [rd(1)], past: '3' },
  { id: 'c1', view: 'front', kind: 'line', refs: [rd(1), rd(2)] }, { id: 'c1', view: 'front', kind: 'line', refs: [rd(1)] }, { id: 'c1', view: 'front', kind: 'center', refs: [rd(1), rd(2)] },
  { id: 'c1', view: 'front', kind: 'boltCircle', refs: [ring] }, { id: 'c1', view: 'front', kind: 'boltCircle', refs: [rd(1)] }, { id: 'c1', view: 'front', kind: 'center', refs: [ring] },
  { id: 'm1', view: 'front', kind: 'center', refs: [rd(1)] }, { id: 'c1', view: 'bad', kind: 'center', refs: [rd(1)] }, { id: 'c1', view: 'front', kind: 'x', refs: [rd(1)] }, null, 5,
];
markIn2.forEach((m) => C('readDims', { d: { marks: [m] } }, () => { const out = {}; S.readDims({ marks: [clone(m)] }, out); return out; }));
C('readDims', { d: { marks: [{ id: 'c1', view: 'front', kind: 'center', refs: [rd(1)] }, { id: 'c1', view: 'front', kind: 'center', refs: [rd(2)] }] } }, () => { const out = {}; S.readDims({ marks: [{ id: 'c1', view: 'front', kind: 'center', refs: [rd(1)] }, { id: 'c1', view: 'front', kind: 'center', refs: [rd(2)] }] }, out); return out; });
for (const v of [null, [], 'x', {}]) C('readDims', { d: { marks: v } }, () => { const out = {}; S.readDims({ marks: v }, out); return out; });
const ord = (o = {}) => ({ id: 'o1', kind: 'ordinate', view: 'top', axis: 'x', origin: rd(0), points: [rd(1), rd(2), rd(3)], side: 1, offset: 10, ...o });
const ordIn = [ord(), ord({ axis: 'y', side: -1 }), ord({ axis: 'z' }), ord({ side: 0 }), ord({ side: '1' }), ord({ offset: -1 }), ord({ offset: 3001 }), ord({ offset: 0 }), ord({ kind: 'x' }), ord({ id: 'o0' }), ord({ id: 'm1' }), ord({ view: 'x' }), ord({ origin: null }), ord({ origin: ring }), ord({ points: [] }), ord({ points: undefined }), ord({ points: 'x' }), ord({ points: [rd(1), { k: 'bad' }] }),
  ord({ dec: 2 }), ord({ dec: 9 }), ord({ basic: true }), ord({ basic: 1 }), ord({ jog: { 1: 2.5, 3: -4 } }), ord({ jog: { 0: 1 } }), ord({ jog: { 4: 1 } }), ord({ jog: { 1: 3001 } }), ord({ jog: { 1: 'x' } }), ord({ jog: { a: 1 } }), ord({ jog: { '01': 1 } }), ord({ jog: { 1000: 1 } }), ord({ jog: {} }), ord({ jog: [] }), ord({ jog: 5 }), ord({ jog: null }), ord({ jog: { 3: 1, 1: 2, 2: 3 } }), ord({ jog: { '-1': 1 } }), ord({ jog: { 1.5: 1 } }),
  ord({ color: '#00FF00' }), ord({ th: 4 }), ord({ th: 0 }), ord({ src: 'a_b' }), ord({ src: '' }), ord({ src: 'x'.repeat(30) }), ord({ points: many(200, (i) => rd(i)) }), ord({ points: many(201, (i) => rd(i)) }), null, 5];
ordIn.forEach((m) => C('readDims', { d: { ordinates: [m] } }, () => { const out = {}; S.readDims({ ordinates: [clone(m)] }, out); return out; }));
C('readDims', { d: { ordinates: [ord(), ord()] } }, () => { const out = {}; S.readDims({ ordinates: [ord(), ord()] }, out); return out; });
for (const v of [null, [], 'x', {}]) C('readDims', { d: { ordinates: v } }, () => { const out = {}; S.readDims({ ordinates: v }, out); return out; });
// the settings beside them
const st = [{ noOverall: 1 }, { noOverall: 0 }, { textHeight: 5 }, { textHeight: 1 }, { textHeight: '5' }, { labelHeight: 3.5 }, { labelHeight: 4 }, { labelHeight: 11 }, { centers: { past: 5, cross: 2, pattern: [8, 1.5, 1.5, 1.5] } }, { centers: { past: 55, cross: 0.1, pattern: [8, 1.5, 1.5] } }, { centers: { pattern: [8, 1.5, 1.5, 0.01] } }, { centers: [] }, { centers: 5 }, { centers: {} }, { centers: { past: 0 } }, { rings: true }, { rings: 1 }, { rings: false }, {}];
st.forEach((d) => C('readDims', { d }, () => { const out = {}; S.readDims(clone(d), out); return out; }));
const hex = 'abcdef0123456789';
const stamps = [{ kernel: 'mesh', part: hex, views: { front: hex, v12: hex, bad: hex, top: 'zz', iso: hex.toUpperCase() } }, { kernel: 'exact', part: hex, views: {} }, { kernel: 'x', part: hex, views: {} }, { kernel: 'mesh', part: 'abc', views: {} }, { kernel: 'mesh', part: hex }, { kernel: 'mesh', part: hex, views: [] }, { kernel: 'mesh', part: hex, views: ['a'] }, { kernel: 'mesh', part: hex, views: 'x' }, { kernel: 'mesh', part: hex, views: Object.fromEntries(many(100, (i) => [`v${i + 1}`, hex])) }, null, 5, [], undefined, { kernel: 'mesh', part: hex, views: { 1: hex, front: hex } }];
stamps.forEach((s) => { C('readStamp', { s: un(s) }, () => S.readStamp(s)); C('readDims', { d: { stamp: un(s) } }, () => { const out = {}; S.readDims({ stamp: s }, out); return out; }); });
// small readers
for (const v of [1.5, 3.5, 20, 21, '3', null, undefined, NaN, 0]) { C('readTextHeight', { v: un(v) }, () => S.readTextHeight(v)); C('readLabelHeight', { v: un(v) }, () => S.readLabelHeight(v)); }
for (const c of [undefined, null, 5, [], {}, { past: 1 }, { cross: 31 }, { past: 0, cross: 0.5, pattern: [1, 1, 1, 1] }, { pattern: [1, 1, 1, 1, 1] }, { pattern: [0.1, 50, 0.1, 50] }, { pattern: [0, 1, 1, 1] }, { pattern: 'abcd' }]) C('readCenters', { c: un(c) }, () => S.readCenters(c));
C('consts', {}, () => ({ DIM_TYPES: S.DIM_TYPES, LINEAR: S.LINEAR, DIR_KINDS: S.DIR_KINDS, TOL_KINDS: S.TOL_KINDS, MARK_KINDS: S.MARK_KINDS, CENTER_PATTERN: S.CENTER_PATTERN, CENTER_LIMITS: S.CENTER_LIMITS, TEXT_HEIGHT: S.TEXT_HEIGHT, TEXT_HEIGHT_LIMITS: S.TEXT_HEIGHT_LIMITS, LABEL_HEIGHT: S.LABEL_HEIGHT, LABEL_HEIGHT_LIMITS: S.LABEL_HEIGHT_LIMITS, MAX_DIMS: S.MAX_DIMS, MAX_MARKS: S.MAX_MARKS, MAX_ORDINATES: S.MAX_ORDINATES, MAX_ORD_POINTS: S.MAX_ORD_POINTS, ORD_TEXT: F.ORD_TEXT, ORD_GAP: F.ORD_GAP, TOL_KEYS: F.TOL_KEYS, MARK_KEYS: F.MARK_KEYS }));

// ---- uses*
const ds = [undefined, null, {}, { dims: [] }, { dims: [{ type: 'along' }] }, { dims: [{ type: 'h' }] }, { marks: [{ kind: 'boltCircle' }] }, { marks: [{ kind: 'center' }] }, { dims: [{ refs: [{ k: 'ring' }] }] }, { dims: [{ refs: [{ k: 'uv' }] }] }, { dims: [{ ext1: 'hide' }] }, { dims: [{ ext2: 'hide' }] }, { dims: [{}], notes: [{ dim: 'm1' }] }, { notes: [{ id: 'a1' }] }, { notes: [{ dim: 0 }] }];
ds.forEach((d) => { for (const op of ['usesAlongDims', 'usesBoltCircle', 'usesDimExtras']) C(op, { d: un(d) }, () => S[op](d)); });

// ---- edits
const doc0 = () => ({ views: [{ id: 'v3' }], sheets: [{ id: 's7' }], items: [{ id: 'a9' }], dims: [{ id: 'm2', view: 'front', refs: [] }], marks: [{ id: 'c4' }], ordinates: [{ id: 'o5', view: 'top', points: [rd(1), rd(2), rd(3)], jog: { 1: 1, 2: 2, 3: 3 } }], notes: [{ id: 'n1', dim: 'm2', view: 'front' }, { id: 'n2' }, { id: 'n3', dim: 'm9' }] });
const edit = (name, args, fn) => C(name, args, () => { const d = doc0(); const r = fn(d); return { d, r: r === undefined ? null : r }; });
edit('nextOf', { prefix: 'm' }, (d) => [S.nextOf(d, 'm'), S.nextOf(d, 'c')]);
edit('addDim', { def: { type: 'h', view: 'front', off: [1.23456, 2] } }, (d) => S.addDim(d, { type: 'h', view: 'front', off: [1.23456, 2] }));
edit('addDim', { def: { type: 'h', view: 'front' } }, (d) => S.addDim(d, { type: 'h', view: 'front' }));
edit('addDim', { def: { type: 'h', view: 'front', off: ['x', 1] } }, (d) => S.addDim(d, { type: 'h', view: 'front', off: ['x', 1] }));
edit('addMark', { def: { kind: 'center' } }, (d) => S.addMark(d, { kind: 'center' }));
edit('addMark', { def: { kind: 'center' }, twice: true }, (d) => [S.addMark(d, { kind: 'center' }), S.addMark(d, { kind: 'axis' }), S.nextOf(d, 'x')]);
C('addDim', { many: 800 }, () => { const d = { dims: many(800, (i) => ({ id: `m${i + 1}` })) }; try { S.addDim(d, {}); return 'no error'; } catch (e) { return e.message; } });
C('addMark', { many: 800 }, () => { const d = { marks: many(800, (i) => ({ id: `c${i + 1}` })) }; try { S.addMark(d, {}); return 'no error'; } catch (e) { return e.message; } });
C('addOrdinate', { many: 100 }, () => { const d = { ordinates: many(100, (i) => ({ id: `o${i + 1}` })) }; try { S.addOrdinate(d, {}); return 'no error'; } catch (e) { return e.message; } });
edit('removeDim', { id: 'm2' }, (d) => S.removeDim(d, 'm2'));
edit('removeDim', { id: 'zz' }, (d) => S.removeDim(d, 'zz'));
edit('removeMark', { id: 'c4' }, (d) => S.removeMark(d, 'c4'));
edit('removeMark', { id: 'zz' }, (d) => S.removeMark(d, 'zz'));
edit('removeOrdinate', { id: 'o5' }, (d) => S.removeOrdinate(d, 'o5'));
edit('addOrdinate', { def: { view: 'top', axis: 'x', origin: rd(0), points: [rd(1)], side: 1, offset: 12.34567, dec: 2 } }, (d) => S.addOrdinate(d, { view: 'top', axis: 'x', origin: rd(0), points: [rd(1)], side: 1, offset: 12.34567, dec: 2 }));
edit('addOrdinate', { def: { view: 'top', axis: 'y', origin: rd(0), side: -1, offset: 'x' } }, (d) => S.addOrdinate(d, { view: 'top', axis: 'y', origin: rd(0), side: -1, offset: 'x' }));
edit('addOrdPoint', { id: 'o5' }, (d) => S.addOrdPoint(d, 'o5', rd(9)));
edit('addOrdPoint', { id: 'zz' }, (d) => S.addOrdPoint(d, 'zz', rd(9)));
C('addOrdPoint', { many: 200 }, () => { const d = { ordinates: [{ id: 'o1', points: many(200, (i) => rd(i)) }] }; try { S.addOrdPoint(d, 'o1', rd(1)); return 'no error'; } catch (e) { return e.message; } });
for (const n of [0, 1, 2, 3, 4, 1.5, -1]) edit('removeOrdPoint', { id: 'o5', n }, (d) => S.removeOrdPoint(d, 'o5', n));
edit('removeOrdPoint', { id: 'zz', n: 1 }, (d) => S.removeOrdPoint(d, 'zz', 1));
edit('dropFramesOf', {}, (d) => S.dropFramesOf(d));
edit('pruneFrames', {}, (d) => { const o = clone(d); S.pruneFrames(o); return o; });
edit('pruneFrames', { other: 1 }, (d) => { const o = { dims: [{ id: 'm1', view: 'top' }, { id: 'm2', view: 'front' }], notes: [{ dim: 'm1', view: 'front' }, { dim: 'm2', view: 'front' }, { dim: 'm3' }, {}] }; S.pruneFrames(o); return o; });
for (const id of ['m2', 'zz', undefined]) { C('dimById', { id: un(id) }, () => S.dimById(doc0(), id)); C('markById', { id: un(id) }, () => S.markById(doc0(), id)); C('ordById', { id: un(id) }, () => S.ordById(doc0(), id)); }
console.log(JSON.stringify({ cases }));
