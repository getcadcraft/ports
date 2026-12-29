// Oracle for drawing-model.js (PartCraft 0.17.0), run unchanged under node (its private helpers exported by the copy).
//   node tests/drawing_model_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/drawing_model_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, copy, rnd, finish } = await start(import.meta, process.argv);
const M = await copy('drawing-model.js', 'isViewRef, builtIn, cleanHidden, readPerBody, readSaved, dropFrom, overlaps');
const clone = (x) => JSON.parse(JSON.stringify(x));
const D1 = {
  sheet: 'a3', section: { of: 'front', at: 3 }, detail: { of: 'front', at: [10, 10], r: 5, scale: 2 },
  views: [{ id: 'v1', type: 'section', of: 'front', line: [[0, 0], [10, 0]], letter: 'C' }, { id: 'v2', type: 'detail', of: 'v1', at: [1, 1], r: 2, scale: 4, letter: 'D' },
    { id: 'v3', type: 'aux', of: 'front', edge: [[0, 0], [1, 1]], letter: 'E' }, { id: 'v4', type: 'proj', of: 'front', side: 'right' }, { id: 'v5', type: 'standard', std: 'back' },
    { id: 'v6', type: 'section', of: 'v1', cross: 'revolved', line: [[0, 0], [1, 0]], letter: 'F' }, { id: 'v7', type: 'aux', face: { name: 'f1', at: [0, 0] }, letter: 'G' }],
  sheets: [{ id: 's2', size: 'a4' }],
  layout: { front: { scale: 0.5 }, v1: { sheet: 's2', at: [5, 5], hideBodies: ['a', 'b'], name: 'My view', perBody: { b1: { hiddenEdges: 'on' } } }, v3: { align: { to: 'front', axis: 'h' } }, top: { hidden: true }, v4: { free: true }, v5: { saved: { id: 'v3', follow: true, hide: { bodies: ['x'] } }, shade: 'only' }, v6: { sheet: 's2' } },
  breaks: [{ id: 'b1', of: 'front', axis: 'u', from: 1, to: 3 }, { id: 'b2', of: 'top', axis: 'u', from: 2, to: 4 }, { id: 'b3', of: 'front', axis: 'v', from: 0, to: 1 }, { id: 'b4', of: 'right', axis: 'v', from: 5, to: 6 }],
  breakouts: [{ id: 'k1', of: 'front', at: [1, 1], r: 2 }, { id: 'k2', of: 'v1', at: [2, 2], r: 3, shape: 'rect', pts: [[0, 0], [4, 4]] }],
  notes: [{ view: 'v1' }, { view: 'front' }, { view: 'v2', kind: 'weld' }], dims: [{ id: 'd1', view: 'v3' }, { id: 'd2', view: 'front' }], marks: [{ id: 'm1', view: 'v2' }], items: [{ id: 'i1' }, { id: 'i2', view: 'v1', sheet: 's2' }], ordinates: [],
  holeTable: { view: 'v2' }, partsList: { sheet: 's2', at: [1, 1] }, nextId: 9, margins: { l: 5, r: 5, t: 5, b: 5 } };
const D2 = { views: [{ id: 'v1', type: 'standard', std: 'front' }], layout: { v1: { hideBodies: ['q'] } }, nextId: 2 };
const D3 = { sheet: 'custom:300x200', textHeight: 3, scale: 0.37, grid: { step: 5 }, tangent: 'thin', status: 'x' };
const drawings = { empty: {}, D1, D2, D3, tiny: { sheets: Array.from({ length: 19 }, (_, i) => ({ id: 's' + (i + 2) })) }, many: { views: Array.from({ length: 60 }, (_, i) => ({ id: 'v' + (i + 1), type: 'standard', std: 'front' })) }, manyB: { breaks: Array.from({ length: 40 }, (_, i) => ({ id: 'b' + (i + 1), of: 'front', axis: 'u', from: i * 2, to: i * 2 + 1 })), breakouts: Array.from({ length: 40 }, (_, i) => ({ id: 'k' + (i + 41), of: 'front', at: [0, 0], r: 1 })) } };
const OPS = {
  nextLetter: (d) => M.nextLetter(d), newId: (d, p) => M.newId(d, p), setLayout: (d, id, patch) => M.setLayout(d, id, patch), viewSheet: (d, id) => M.viewSheet(d, id), viewIds: (d) => M.viewIds(d),
  descendants: (d, id) => M.descendants(d, id), defaultAlign: (d, id) => M.defaultAlign(d, id), alignOf: (d, id) => M.alignOf(d, id), addView: (d, def, sh) => M.addView(d, def, sh),
  setHideBodies: (d, id, l) => M.setHideBodies(d, id, l), inheritHidden: (d, id, f) => M.inheritHidden(d, id, f), removeView: (d, id) => M.removeView(d, id), showView: (d, id) => M.showView(d, id), moveToSheet: (d, id, s) => M.moveToSheet(d, id, s),
  copyView: (d, id, sh) => M.copyView(d, id, sh), addSheet: (d, p) => M.addSheet(d, p), setSheet: (d, id, p) => M.setSheet(d, id, p), removeSheet: (d, id) => M.removeSheet(d, id),
  addBreak: (d, b) => M.addBreak(d, b), removeBreak: (d, id) => M.removeBreak(d, id), addBreakout: (d, b) => M.addBreakout(d, b), removeBreakout: (d, id) => M.removeBreakout(d, id), breaksFor: (d, id) => M.breaksFor(d, id),
  geometryKey: (d) => M.geometryKey(d), setPerBody: (d, id, b, p) => M.setPerBody(d, id, b, p), setViewName: (d, id, t) => M.setViewName(d, id, t), viewNameOf: (d, id) => M.viewNameOf(d, id),
  canShade: (d, id) => M.canShade(d, id), shadeOf: (d, id) => M.shadeOf(d, id), reshapeDetail: (d, id, spec) => { const v = d.views.find((x) => x.id === id) || d.detail; return M.reshapeDetail(v, spec); },
  readDetailRegion: (d, src) => { const out = { id: 'v9', type: 'detail' }; const need = (c) => { if (!c) throw new Error('need'); }; M.readDetailRegion(src, out, need); return out; },
  usesViewSet: (d) => M.usesViewSet(d), usesMargins: (d) => M.usesMargins(d), usesSheetControls: (d) => M.usesSheetControls(d), usesHiddenBodies: (d) => M.usesHiddenBodies(d), usesViewNames: (d) => M.usesViewNames(d),
  usesShadedViews: (d) => M.usesShadedViews(d), usesStepsFacesWindows: (d) => M.usesStepsFacesWindows(d), sheetsOf: (d) => M.sheetsOf(d), frameBox: (d, sh, W, H) => M.frameBox(M.sheetsOf(d).find((s) => s.id === sh), W, H),
};
const rec = (dn, op, ...args) => { const d = clone(drawings[dn] || {}), before = JSON.stringify(d); run('op', { dn, op, args }, () => { const ret = OPS[op](d, ...args); return { ret: ret === undefined ? null : ret, ...(JSON.stringify(d) !== before ? { d } : {}) }; }); };   // the drawing is echoed only when the operation changed it
for (const dn of Object.keys(drawings)) run('drawing', { dn }, () => drawings[dn]);
// 1. each op on the drawings
for (const dn of ['empty', 'D1', 'D2', 'D3']) {
  rec(dn, 'nextLetter'); for (const p of ['v', 's', 'b', 'k']) rec(dn, 'newId', p);
  for (const id of ['front', 'top', 'section', 'detail', 'v1', 'v2', 'v3', 'v4', 'v5', 'v6', 'v7', 'nope']) {
    rec(dn, 'viewSheet', id); rec(dn, 'descendants', id); rec(dn, 'defaultAlign', id); rec(dn, 'alignOf', id); rec(dn, 'breaksFor', id); rec(dn, 'canShade', id); rec(dn, 'shadeOf', id); rec(dn, 'viewNameOf', id);
    rec(dn, 'removeView', id); rec(dn, 'showView', id); rec(dn, 'copyView', id, 's1'); rec(dn, 'copyView', id, 's2'); rec(dn, 'setHideBodies', id, ['k1', 'k2', 'k1']); rec(dn, 'moveToSheet', id, 's2'); rec(dn, 'inheritHidden', id, 'v1');
  }
  rec(dn, 'viewIds'); rec(dn, 'geometryKey'); for (const f of ['usesViewSet', 'usesMargins', 'usesSheetControls', 'usesHiddenBodies', 'usesViewNames', 'usesShadedViews', 'usesStepsFacesWindows', 'sheetsOf']) rec(dn, f);
  rec(dn, 'frameBox', 's1', 420, 297); rec(dn, 'frameBox', 's2', 100, 100); rec(dn, 'frameBox', 's1', 10, 10);
  rec(dn, 'setLayout', 'v1', { at: [1, 2], scale: 0.5 }); rec(dn, 'setLayout', 'v1', { sheet: 's1', hidden: false, free: true }); rec(dn, 'setLayout', 'front', { scale: null, at: null }); rec(dn, 'setLayout', 'x', { name: '' });
  rec(dn, 'setPerBody', 'v1', 'b1', { hiddenEdges: 'on' }); rec(dn, 'setPerBody', 'v1', 'b1', { hiddenEdges: null, tangent: 'thin' }); rec(dn, 'setPerBody', 'front', 'bx', { tangent: 'on' });
  for (const t of ['Top view', '  a\tb\nc  ', 'x'.repeat(90), 'l1\r\nl2', '\u0001abc\u0085d', '', 5, null, 'ünï😀'.repeat(30)]) { rec(dn, 'setViewName', 'v1', t); }
}
for (const dn of ['empty', 'D1', 'D2', 'many']) {
  for (const def of [{ type: 'standard', std: 'top' }, { type: 'section', of: 'v1', line: [[0, 0], [1, 1]] }, { type: 'detail', of: 'front', at: [1, 1], r: 2, scale: 2 }, { type: 'aux', face: { name: 'f', at: [0, 0] } }, { id: 'zz', type: 'section', look: 'front' }, { type: 'section', look: 'v1', letter: 'Q' }]) {
    rec(dn, 'addView', def, 's1'); rec(dn, 'addView', def, 's2');
  }
}
for (const dn of ['empty', 'D1', 'tiny']) { rec(dn, 'addSheet', {}); rec(dn, 'addSheet', { size: 'a4', name: 'x' }); }
for (const dn of ['empty', 'D1']) {
  for (const [id, p] of [['s1', { size: 'a4', portrait: true, dimEnd: 'dot' }], ['s1', { size: 'a3', scale: 0.5, leaderEnd: 'none' }], ['s2', { size: 'a2', name: '', portrait: false }], ['s9', { size: 'a2' }], ['s1', { portrait: false, scale: null }]]) rec(dn, 'setSheet', id, p);
  for (const id of ['s1', 's2', 's7']) rec(dn, 'removeSheet', id);
}
for (const dn of ['empty', 'D1', 'manyB']) {
  for (const b of [{ of: 'front', axis: 'u', from: 5, to: 8 }, { of: 'front', axis: 'u', from: 2.5, to: 1 }, { of: 'front', axis: 'u', from: 2, to: 2 }, { of: 'front', axis: 'u', from: 'a', to: 3 }, { of: 'v1', axis: 'v', from: 1, to: 4 }, { of: 'front', axis: 'u', from: 1.5, to: 2.5 }]) rec(dn, 'addBreak', b);
  for (const id of ['b1', 'b9', 'k1']) { rec(dn, 'removeBreak', id); rec(dn, 'removeBreakout', id); }
  for (const b of [{ of: 'front', at: [1, 2], r: 3 }, { of: 'front', at: [1, 2], r: 3, depth: 4 }, { of: 'v1', at: [0, 0], r: 1, shape: 'rect', pts: [[0, 0], [3, 3]] }, { of: 'v1', at: [0, 0], r: 1, shape: 'rect', pts: [[0, 0], [3, 0]] },
    { of: 'v1', at: [0, 0], r: 1, shape: 'outline', pts: [[0, 0], [4, 0], [4, 4], [0, 4]] }, { of: 'v1', at: [0, 0], r: 1, shape: 'outline', pts: [[0, 0], [4, 4], [4, 0], [0, 4]] }, { of: 'v1', at: [0, 0], r: 1, shape: 'outline', smooth: true, pts: [[0, 0], [4, 0], [4, 4], [0, 4], [-1, 2]] },
    { of: 'v1', at: [0, 0], r: 1, shape: 'outline', pts: [[0, 0], [4, 0]] }, { of: 'v1', at: [0, 0], r: 1, shape: 'circle' }, { of: 'v1', at: [0, 0], r: 1, shape: 'blob', pts: [] }]) rec(dn, 'addBreakout', b);
}
for (const spec of [{ shape: 'rect', pts: [[0, 0], [5, 3]] }, { shape: 'outline', pts: [[0, 0], [4, 0], [4, 4]] }, { shape: 'outline', pts: [[0, 0], [4, 4], [4, 0], [0, 4]] }, { shape: 'rect', pts: [[0, 0], [5, 0]] }, { shape: 'circle', at: [3, 3], r: 9 }, { at: [1, 1] }, {}]) { rec('D1', 'reshapeDetail', 'v2', spec); rec('D1', 'reshapeDetail', 'detail', spec); }
for (const src of [{ shape: 'rect', pts: [[0, 0], [5, 3]] }, { shape: 'outline', pts: [[0, 0], [4, 0], [4, 4]] }, { shape: 'outline', pts: [[0, 0], [4, 4], [4, 0], [0, 4]] }, { shape: 'rect', pts: [[0, 0]] }, { shape: 'rect', pts: [[0, 0], [5, 0]] }, { shape: 'oval', pts: [] }, { shape: 'circle', border: 'circle' }, { border: 'none' }, { border: 'shape' }, { border: 'x' }, {},
  { shape: 'outline', pts: Array.from({ length: 61 }, (_, i) => [i, i * i % 7]) }, { shape: 'rect', pts: [[0, 0], [1e8, 1]] }]) rec('D1', 'readDetailRegion', src);
// 2. pure helpers
const val = (name, fn, inputs) => { for (const i of inputs) run(name, { i }, () => fn(i)); };
val('validScale', M.validScale, [0, 0.001, 0.0009999999999, 100, 100.0000001, 100.1, 0.5, -1, NaN, Infinity, '1', null, undefined, 3, 0.00099999999999]);
val('isViewRef', M.isViewRef, ['front', 'iso', 'section', 'detail', 'v1', 'v12345', 'v123456', 'v0', 'v01', 'x1', '', null, 5, 'V1', 'v99999', 'v100000']);
val('validFrame', M.validFrame, [{ right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] }, { right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, -1] }, { right: [1, 0, 0], up: [0, 1, 0] }, { right: [0.6, 0.8, 0], up: [-0.8, 0.6, 0], dir: [0, 0, 1] }, { right: [2, 0, 0], up: [0, 1, 0], dir: [0, 0, 2] }, { right: [1, 0, 0], up: [1, 0, 0], dir: [0, 0, 1] }, null, 5, { right: [1, 0, 'a'], up: [0, 1, 0], dir: [0, 0, 1] }, { right: [1, 0, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] }, { right: [NaN, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] }, { right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1.0000001] }]);
val('readMargins', M.readMargins, [null, 5, { l: 10, r: 10, t: 10, b: 10 }, { l: 1, r: 2, t: 3, b: 4 }, { l: 1, r: 2, t: 3 }, { l: -1, r: 2, t: 3, b: 4 }, { l: 10001, r: 2, t: 3, b: 4 }, { l: '1', r: 2, t: 3, b: 4 }, { l: NaN, r: 2, t: 3, b: 4 }, { l: 0, r: 0, t: 0, b: 0, extra: 1 }, [], 'x']);
for (const [m, W, H] of [[{ l: 10, r: 10, t: 10, b: 10 }, 100, 100], [{ l: 50, r: 50, t: 0, b: 0 }, 100, 100], [{ l: 40, r: 10, t: 10, b: 40 }, 100, 100], [{ l: 1, r: 1, t: 1, b: 1 }, 10, 10], [{ l: 'a' }, 10, 10]]) run('marginsFit', { m, W, H }, () => M.marginsFit(m, W, H));
val('cleanViewName', (t) => M.cleanViewName(t), ['abc', ' a b ', 'x'.repeat(100), 'x'.repeat(80), 'x'.repeat(81), 'a\nb', 'a\r\n\r\nb', '\n', 'a\u2028b', '\u0001\u007f\u009fz', '\t\tq\t', 5, null, undefined, 'ab'.repeat(39) + '😀😀😀', ' '.repeat(100)]);
val('readPerBody', M.readPerBody, [null, 5, [], {}, { b1: { hiddenEdges: 'on' } }, { b1: { hiddenEdges: 'maybe' } }, { 'bad key!': { hiddenEdges: 'on' } }, { b1: null }, { b1: 5 }, { b1: { tangent: 'thin', hiddenEdges: 'off', x: 1 } }, { b1: { tangent: 'x' } }, { a: [] }, { ['k'.repeat(121)]: { tangent: 'on' } }, { 'a:b@c#d-e_f': { tangent: 'off' } }]);
val('readSaved', M.readSaved, [null, 5, [], {}, { id: 'v1' }, { id: 'v123456789' }, { id: 'v12345678' }, { id: 'x1' }, { id: 'v1', follow: true }, { id: 'v1', follow: true, gone: true }, { id: 'v1', gone: true, hide: { bodies: ['a', '', 5, 'b'] } }, { id: 'v1', hide: { bodies: 'x' } }, { id: 'v1', hide: { bodies: ['x'.repeat(401), 'y'] } }, { id: 'v0' }]);
val('cleanHidden', M.cleanHidden, [null, 'a', [], ['a', 'a', 'b'], ['a', 5, '', null, 'c'], Array.from({ length: 2100 }, (_, i) => 'k' + i), ['x'.repeat(400), 'x'.repeat(401)]]);
for (const d of [null, {}, { dims: [{ refs: [{ k: 'fc' }] }] }, { dims: [{ refs: [{ k: 'fb' }] }] }, { dims: [{ refs: [{ k: 'axis' }], type: 'angle' }] }, { dims: [{ refs: [{ k: 'axis' }], type: 'linear' }] }, { dims: [{}] }, { dims: [{ refs: [{ k: 'il' }] }] }, { notes: [{ kind: 'edge' }] }, { notes: [{ kind: 'weld' }] }, { notes: [] }]) { run('flat', { d }, () => M.usesFlatDims(d)); run('edgeSym', { d }, () => M.usesEdgeSymbol(d)); }
val('snapTo', (a) => M.snapTo(...a), [[1.23, 0.5], [1.26, 0.5], [-1.26, 0.5], [7, 0], [7, -1], [0.3333333, 0.1], [1e9, 3], [NaN, 1], [2.5, 1], [3.5, 1], [-2.5, 1]]);
val('snapMove', (a) => M.snapMove(...a), [[[1, 1], 0.4, 0.4, 0.5], [[1, 1], 0.4, 0.4, 0], [[0.3, 0.7], -2.2, 3.3, 2.5], [[0, 0], 0.5, 0.5, 1]]);
for (const k of ['a4', 'a3x3', 'custom:300x200', 'custom:100x200', 'custom:1000.5x2000.25', 'custom:300.1234x200', 'custom:5001x200', 'custom:30x20', 'custom:300x', null, 5]) run('sheetCtl', { k }, () => M.usesSheetControls({ sheet: k }));
for (const d of [null, undefined, 0, {}, { dims: [{ th: 2 }] }, { ordinates: [{ th: 1 }] }, { sheets: [{ size: 'a3x4' }] }, { sheets: [{ size: 'custom:200x200' }] }, { lineColors: {} }, { revisions: [{ issued: 1 }] }, { revisions: [{}] }, { notes: [{ kind: 'edge' }] }, { notes: [{ kind: 'x' }] }, { notes: [{ lay: 1 }] }, { partsList: {} }, { stamp: true }, { layout: {} }, { layout: { a: {} } }, { dimEnd: 'dot' }, { items: [] }, { favorites: [1] }, { noOverall: 1 }, { units: { unit: 'in' } }, { portrait: true }]) run('viewSet', { d }, () => M.usesViewSet(d));
// 3. sequences of operations
const seq = (dn, steps) => { const d = clone(drawings[dn]); const outs = steps.map(([op, ...args]) => { try { const r = OPS[op](d, ...args); return [op, r === undefined ? null : r]; } catch (e) { return [op, { error: e.message }]; } }); run('seq', { dn, steps }, () => ({ outs, d })); };
seq('empty', [['addView', { type: 'standard', std: 'top' }, 's1'], ['addView', { type: 'section', of: 'v1', line: [[0, 0], [1, 1]] }, 's1'], ['addSheet', {}], ['addView', { type: 'detail', of: 'v2', at: [1, 1], r: 2, scale: 2 }, 's2'], ['addBreak', { of: 'v1', axis: 'u', from: 0, to: 2 }], ['copyView', 'v1', 's2'], ['copyView', 'v2', 's1'], ['removeView', 'v1'], ['viewIds'], ['removeSheet', 's2'], ['geometryKey'], ['breaksFor', 'top']]);
seq('D1', [['copyView', 'front', 's2'], ['copyView', 'section', 's1'], ['copyView', 'detail', 's2'], ['removeView', 'front'], ['viewIds'], ['showView', 'front'], ['viewIds'], ['removeView', 'v1'], ['setLayout', 'top', { hidden: null }], ['breaksFor', 'front'], ['breaksFor', 'top'], ['breaksFor', 'right'], ['geometryKey']]);
finish();
