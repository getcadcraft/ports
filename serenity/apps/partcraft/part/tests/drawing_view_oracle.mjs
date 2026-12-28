// Node oracle for drawing-map.js, drawing-ends.js and drawing-body-hide.js (0.17.0) (with drawing-model.js viewHide, parentOf, ownHidden).
//   node tests/drawing_view_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_view_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const M = await import(url('drawing-map.js'));
const E = await import(url('drawing-ends.js'));
const H = await import(url('drawing-body-hide.js'));
const D = await import(url('drawing-model.js'));

const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });

// ---- the view map
const basisFront = { right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] };
const basisIso = { right: [Math.SQRT1_2, 0, -Math.SQRT1_2], up: [-0.4082482904638631, 0.8164965809277261, -0.4082482904638631], dir: [0.5773502691896258, 0.5773502691896258, 0.5773502691896258], turned: true };
const box = { u0: -10, v0: -5, u1: 90, v1: 45 };
const views = [
  { id: 'front', x: 20, y: 30, s: 0.5, box, basis: basisFront, kind: 'front' },
  { id: 'v1', x: 20, y: 30, s: 2, box, basis: basisIso, kind: 'iso', breaks: [{ axis: 'u', from: 10, to: 60 }] },
  { id: 'v2', x: 0, y: 0, s: 1, box, basis: basisFront, breaks: [{ axis: 'u', from: 50, to: 70 }, { axis: 'u', from: 10, to: 30 }, { axis: 'v', from: 5, to: 6 }, { axis: 'v', from: 20, to: 20 }, { axis: 'u', from: 5, to: 1 }] },
  { id: 'flat', x: 5, y: 5, s: 1.5, box, kind: 'flat' },
  { id: 'v3', x: 5, y: 5, s: 1, box, basis: basisFront, kind: 'detail', parent: 'front', breaks: [{ axis: 'v', from: 0, to: 40 }] },
];
const pts = [[0, 0, 0], [10, 20, 30], [-5, 7.5, 2], [60, 40, -3], [35, -3, 9]];
const uvs = [[0, 0], [-10, -5], [5, 5], [20, 10], [55, 12], [90, 45], [100, 50], [12, 20.5]];
views.forEach((e, i) => {
  const m = M.viewMap(e);
  C('viewMap', { view: i }, () => ({ w: m.w, h: m.h }));
  for (const uv of uvs) {
    C('toSheet', { view: i, uv }, () => m.toSheet(...uv));
    C('fromSheet', { view: i, uv }, () => m.fromSheet(...uv));
    C('roundTrip', { view: i, uv }, () => m.fromSheet(...m.toSheet(...uv)));
    C('hidden', { view: i, uv }, () => m.hidden(...uv));
    C('ray', { view: i, uv }, () => m.ray(...uv));
  }
  for (const p of pts) { C('project', { view: i, p }, () => m.project(p)); C('modelToSheet', { view: i, p }, () => m.modelToSheet(p)); }
  const segs = [[0, 0, 100, 0], [20, 3, 20, 40], [60, 10, 5, 10], [-5, 0, 80, 25], [11, 0, 12, 2], [50, 50, 60, 60], [25, 1, 25, 1], [0, 15, 90, 15]];
  C('split', { view: i, segs }, () => m.split(segs));
});
C('splitAtBreaks', { none: true }, () => M.splitAtBreaks([[0, 0, 1, 1]], undefined));
C('splitAtBreaks', { many: true }, () => M.splitAtBreaks([[0, 0, 100, 100], [100, 0, 0, 100]], [{ axis: 'u', from: 20, to: 40 }, { axis: 'v', from: 30, to: 50 }, { axis: 'u', from: 45, to: 47 }]));
C('paperSize', {}, () => M.paperSize(box, 0.5, []));
C('paperSize', { breaks: 1 }, () => M.paperSize(box, 2, [{ axis: 'u', from: 10, to: 60 }, { axis: 'v', from: 0, to: 4 }]));
C('consts', {}, () => ({ BREAK_GAP: M.BREAK_GAP }));

// ---- ends
C('consts', { ends: 1 }, () => ({ END_KINDS: E.END_KINDS, S1_KEYS: E.S1_KEYS }));
for (const v of ['arrow', 'open', 'slash', 'dot', 'none', 'x', '', null, undefined, 5, 'ARROW']) C('isEnd', { v: v === undefined ? '$undefined' : v }, () => E.isEnd(v));
const drawing = { dimEnd: 'dot', leaderEnd: 'open', s1DimEnd: 'slash', s1LeaderEnd: 'none', sheets: [{ id: 's2', dimEnd: 'none' }, { id: 's3', leaderEnd: 'zz', dimEnd: 'open' }] };
for (const own of ['slash', 'bad', null]) for (const dim of [{ end: 'open' }, { end: 'junk' }, null]) for (const sheet of [{ dimEnd: 'none' }, null]) for (const dr of [{ dimEnd: 'dot' }, {}, null])
  C('resolveEnd', { own, dim, sheet, drawing: dr }, () => E.resolveEnd(own === null ? undefined : own, dim || undefined, sheet || undefined, dr || undefined));
for (const head of ['dot', 'x', undefined]) for (const sheet of [{ leaderEnd: 'slash' }, {}, null]) for (const dr of [{ leaderEnd: 'none' }, null])
  C('resolveLeader', { head: head === undefined ? '$undefined' : head, sheet, drawing: dr }, () => E.resolveLeader(head, sheet || undefined, dr || undefined));
for (const id of ['s1', 's2', 's3', 's9']) C('sheetEnds', { id }, () => E.sheetEnds(drawing, id));
C('sheetEnds', { id: 'none' }, () => E.sheetEnds(undefined));
for (const k of [...E.END_KINDS, 'x']) C('needsTail', { k }, () => E.needsTail(k));
const dirs = [[1, 0], [0, 1], [-1, 0], [0, -1], [Math.SQRT1_2, Math.SQRT1_2], [-Math.SQRT1_2, Math.SQRT1_2], [Math.SQRT1_2, -Math.SQRT1_2], [-Math.SQRT1_2, -Math.SQRT1_2], [0.6, 0.8], [0, 0]];
for (const k of [...E.END_KINDS, 'x']) for (const d of dirs) {
  C('endShape', { kind: k, at: [3, 4], dir: d }, () => E.endShape(k, [3, 4], d));
  C('endShape', { kind: k, at: [3, 4], dir: d, L: 1.5, w: 0.45 }, () => E.endShape(k, [3, 4], d, { L: 1.5, w: 0.45 }));
}
C('putEnd', {}, () => { const f = [{ pts: [[9, 9]] }], s = [[0, 0, 1, 1]]; E.putEnd(f, s, 'arrow', [1, 2], [1, 0], { L: 3, w: 0.9 }); E.putEnd(f, s, 'open', [1, 2], [0, 1], { L: 3, w: 0.9 }); return { f, s }; });
const ud = [
  {}, { dimEnd: 'dot' }, { s1LeaderEnd: 'open' }, { sheets: [{ id: 's2' }, { id: 's3', leaderEnd: 'dot' }] }, { sheets: [{ id: 's2' }] }, { dims: [{ id: 'm1' }, { id: 'm2', end1: 'dot' }] }, { dims: [{ id: 'm1', end: '' }] },
  { items: [{ kind: 'leader', head: 'open' }] }, { items: [{ kind: 'leader', head: 'arrow' }, { kind: 'leader', head: 'dot' }, { kind: 'leader', head: 'none' }] }, { items: [{ kind: 'leader' }] }, { items: [{ kind: 'note', head: 'open' }] },
  { notes: [{ head: 'x' }] }, { notes: [{}] }, { notes: [{ head: null }] }, null, undefined, { leaderEnd: '' },
];
ud.forEach((d, i) => C('usesDrawingEnds', { d: d === undefined ? '$undefined' : d }, () => E.usesDrawingEnds(d)));

// ---- viewHide, parentOf, ownHidden and the body-hide test
const dr = {
  views: [{ id: 'v1', of: 'front', type: 'section' }, { id: 'v2', of: 'v1' }, { id: 'v3' }, { id: 'v4', of: 'v4' }],
  detail: { of: 'v2' },
  layout: { front: { hideBodies: ['f1'] }, v1: { saved: { hide: { bodies: ['f7', 'f8'] } } }, v2: { hideBodies: ['f9'] }, detail: { hideBodies: ['f2'] }, top: { saved: { hide: {} }, hideBodies: ['f3'] }, v3: { hideBodies: [] } },
};
for (const id of ['front', 'top', 'right', 'iso', 'v1', 'v2', 'v3', 'v4', 'detail', 'zzz', '']) {
  C('parentOf', { id }, () => D.parentOf(dr, id));
  C('ownHidden', { id }, () => D.ownHidden(dr, id));
  C('viewHide', { id }, () => [...D.viewHide(dr, id)].sort());
}
C('viewHide', { none: 1 }, () => [...D.viewHide(undefined, 'front')]);
const regen = { faces: [{ name: 'f1.top' }, { name: 'f1.side' }, { name: 'f2.top' }, { name: 'f3.x' }, {}, { name: 'f9.a' }, { name: 'f7.q' }, { name: 'f1.top' }, { name: 'f4.e' }], faceBody: ['f1', 'f1', 'f2', 'f3', 'f3', 'f9', 'f7', 'f2', null] };
const model = { regen, part: { features: [{ id: 'f4', type: 'sketch' }, { id: 'f1', type: 'extrude', sketch: 'f4' }, { id: 'f2', type: 'extrude', sketch: 'f4' }, { id: 'f3' }] } };
const hide = H.bodyHideTest(dr, model);
const anchors = [{ k: 'm', faces: ['f1.top', 'f1.side'], p: [0, 0, 0] }, { k: 'm', faces: ['f1.top', 'f2.top'], p: [0, 0, 0] }, { k: 'm', faces: ['f2.top', 'f3.x'], p: [0, 0, 0] }, { k: 'axis', face: 'f1.side', p: [0, 0, 0] }, { k: 'ring', holes: [{ k: 'c', faces: ['f1.side', 'f1.top'] }, { k: 'c', faces: ['f1.top', 'f1.side'] }, { k: 'c', faces: ['f7.q', 'f9.a'] }] }, { k: 'uv', uv: [0, 0] }, { k: 'm', faces: ['nope', 'f1.top'] }, { k: 'm', faces: ['nope'] }, null, undefined, { k: 'm', faces: ['f9.a', 'f7.q'] }, { k: 'm', faces: ['f4.e', 'f1.top'] }];
for (const view of ['front', 'v1', 'v2', 'top', 'v3', 'zzz']) {
  C('hideView', { view }, () => [...hide.view(view)].sort());
  anchors.forEach((a, i) => C('hideRef', { view, anchor: a === undefined ? '$undefined' : a }, () => hide.ref(view, a)));
  const dims = [{ view, refs: [anchors[0]] }, { view, refs: [anchors[0], anchors[1]] }, { view, refs: [anchors[2]] }, { view, refs: [], dir: { ref: anchors[0] } }, { view, refs: [], dir: { ref: null } }, { view, type: 'model', refs: [], src: { f: 'f1', k: 'k1' } }, { view, type: 'model', refs: [], src: { f: 'f4', field: 'depth' } }, { view, type: 'model', refs: [], src: { f: 'f3' } }, { view, type: 'model', refs: [], src: {} }, { view, type: 'h', refs: [], src: { f: 'f1' } }, { view, refs: [anchors[4]] }, { view }];
  dims.forEach((m) => C('hideDim', { view, dim: m }, () => hide.dim(m)));
  const items = [{ view, kind: 'balloon', body: 'f1' }, { view, kind: 'balloon', inst: 'f9' }, { view, kind: 'balloon', body: 'zz', inst: 'f1' }, { view, kind: 'balloon' }, { view, kind: 'note', ref: anchors[0] }, { view, kind: 'note' }, { view: undefined, kind: 'note', ref: anchors[0] }, { kind: 'balloon', body: 'f1' }, { view, kind: 'datum', ref: anchors[3] }];
  items.forEach((q) => C('hideItem', { view, item: q }, () => hide.item(q)));
}
const hideNo = H.bodyHideTest(dr, { regen: { faces: [{ name: 'a' }] }, part: {} });
C('hideNoTable', {}, () => [hideNo.ref('front', anchors[0]), hideNo.dim({ view: 'front', type: 'model', src: { f: 'f1' } })]);
const hideNone = H.bodyHideTest(dr, undefined);
C('hideNoModel', {}, () => [hideNone.ref('front', anchors[0]), hideNone.dim({ view: 'front', refs: [anchors[0]] }), [...hideNone.view('front')]]);
console.log(JSON.stringify({ fixtures: { views, drawing: dr, model, anchors }, cases }));
