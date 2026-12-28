// Node oracle for the rest of drawing-color.js (0.17.0): setLineColor, colorableIds, colorOf, setColor, setDefaultColor, idsNow,
// startColors, rgbUnit, blackSheet and the palette.
//   node tests/drawing_color_rest_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_color_rest_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const K = await import(pathToFileURL(path.join(appDir, 'drawing-color.js')).href);
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args: jsonable(args), out: run(fn) });
const drawing = () => ({
  items: [{ id: 'a1', kind: 'note' }, { id: 'a2', kind: 'leader', color: '#112233' }, { id: 'a3', kind: 'table' }, { id: 'a4', kind: 'balloon' }, { id: 'a5', kind: 'revtag', color: '#c0161c' }, { id: 'a6', kind: 'sketch' }, { id: 'a7', kind: 'datum' }, { id: 'a8', kind: 'fcf' },
    { id: 'a9', kind: 'finish' }, { id: 'b1', kind: 'weld' }, { id: 'b2', kind: 'edge' }, { id: 'b3', kind: 'picture' }, { id: 'b4', kind: 'constructor' }, { id: 'b5', kind: 'toString', color: '#abcdef' }, { id: 'b6' }, { id: 'b7', kind: 5 }, { id: 'a1', kind: 'note', color: '#0000ff' }, { kind: 'note' }, { id: null, kind: 'note' }, { id: 1, kind: 'note' }, { id: 'b8', kind: '__proto__' }],
  notes: [{ id: 'n1', kind: 'datum' }, { id: 'n2', kind: 'weld', color: '#445566' }, { id: 'n3', kind: 'zzz' }, { id: 'n4' }, { id: 'a1', kind: 'edge' }],
  dims: [{ id: 'd1' }, { id: 'd2', color: '#c0161c' }, { id: 'a1' }],
  ordinates: [{ id: 'o1' }, { id: 'o2', color: '#ffffff' }],
  colors: { notes: '#010203', dims: '#0a0b0c', balloons: '#111111', symbols: '#222222' },
  lineColors: { visible: '#ff0000', hidden: '#00ff00' },
});
const colorsIn = [undefined, null, '#C0161C', '#c0161c', '#000000', '#00000G', 'red', '', 5, '#12345', '#1234567', { x: 1 }, '#ABCDEF'];
const idLists = [[], ['a1'], ['a1', 'a2', 'd1', 'o1'], ['n1', 'n2', 'n3', 'zz'], ['b4', 'b5', 'b6', 'b7', 'b8'], [null], [1], ['a1', 'a1'], ['d2', 'o2', 'a5']];
const withDrawing = (mod) => { const d = drawing(); mod?.(d); return d; };
for (const [k, c] of [['visible', '#aabbcc'], ['visible', '#000000'], ['hidden', null], ['center', '#FFEE00'], ['section', 'bad'], ['tangent', '#123456'], ['nope', '#123456'], ['visible', undefined], ['hidden', '#00ff00']]) C('setLineColor', { k, c }, () => { const d = drawing(); K.setLineColor(d, k, c); return d; });
{ const d = { lineColors: { visible: '#ff0000' } }; K.setLineColor(d, 'visible', null); C('setLineColor', { k: 'visible', c: null, only: true }, () => { const e = { lineColors: { visible: '#ff0000' } }; K.setLineColor(e, 'visible', null); return e; }); }
C('setLineColor', { k: 'center', c: '#112233', empty: true }, () => { const e = {}; K.setLineColor(e, 'center', '#112233'); return e; });
for (const ids of idLists) {
  C('colorableIds', { ids }, () => K.colorableIds(drawing(), ids));
  for (const c of colorsIn) C('setColor', { ids, c }, () => { const d = drawing(); K.setColor(d, ids, c); return d; });
}
for (const id of ['a1', 'a2', 'a3', 'a5', 'a6', 'b4', 'b5', 'b6', 'n1', 'n2', 'd1', 'd2', 'o1', 'o2', 'zz', null, 1, 'b8']) C('colorOf', { id }, () => K.colorOf(drawing(), id));
C('colorOf', { id: 'a1', d: null }, () => K.colorOf(null, 'a1'));
C('colorableIds', { ids: ['a1'], d: null }, () => K.colorableIds(undefined, ['a1']));
for (const kind of ['notes', 'dims', 'balloons', 'symbols', 'other']) for (const c of colorsIn) C('setDefaultColor', { kind, c }, () => { const d = drawing(); K.setDefaultColor(d, kind, c); return d; });
C('setDefaultColor', { kind: 'notes', c: '#102030', bare: true }, () => { const d = {}; K.setDefaultColor(d, 'notes', '#102030'); return d; });
C('setDefaultColor', { kind: 'notes', c: null, bare: true }, () => { const d = { colors: { notes: '#102030' } }; K.setDefaultColor(d, 'notes', null); return d; });
const probes = ['a1', 'n1', 'd1', 'o1', 'b4', 'b6', 'zz', 1, null, 'new1'];
const ids = (set) => ({ size: set.size, has: probes.map((p) => set.has(p)) });
C('idsNow', { probes }, () => ids(K.idsNow(drawing())));
C('idsNow', { d: null, probes }, () => ids(K.idsNow(null)));
// startColors: what was there before decides what is new
const had = [[], ['a1'], ['a1', 'a2', 'a3', 'a4', 'a5', 'a6', 'a7', 'a8', 'a9', 'b1', 'b2', 'b3', 'b4', 'b5', 'b6', 'b7', 'b8', 'n1', 'n2', 'n3', 'n4', 'd1', 'd2', 'o1', 'o2'], ['d1', 'o1', 'n1']];
for (const h of had) {
  C('startColors', { had: h }, () => { const d = drawing(); K.startColors(d, new Set(h)); return d; });
  C('startColors', { had: h, noColors: true }, () => { const d = drawing(); delete d.colors; K.startColors(d, new Set(h)); return d; });
  C('startColors', { had: h, partial: true }, () => { const d = drawing(); d.colors = { notes: '#aaaaaa' }; K.startColors(d, new Set(h)); return d; });
}
C('startColors', { had: [], idsNow: true }, () => { const d = drawing(); const was = K.idsNow(d); d.items.push({ id: 'new1', kind: 'note' }, { id: 'new2', kind: 'fcf' }); d.dims.push({ id: 'new3' }); K.startColors(d, was); return d; });
for (const hex of ['#000000', '#ffffff', '#c0161c', '#1447B8', '#12', '', '#zzzzzz', '#12345g', '#a', '#0x1234', 'abcdefg', '#+5+5+5', '#-1-1-1', '# 1 2 3', '#00ff0', '#80', '#7f7f7f', '#8040c0', '#AbCdEf']) C('rgbUnit', { hex }, () => K.rgbUnit(hex));
C('palette', {}, () => ({ PALETTE: K.PALETTE, COLOR_KINDS: K.COLOR_KINDS, LINE_KINDS: K.LINE_KINDS }));
const sheet = (o = {}) => ({ w: 297, h: 210, lineColors: { visible: '#ff0000' }, strokes: [{ p: [[0, 0], [1, 1]], color: '#ff0000', kind: 'visible' }, { p: [[0, 0]] }, { p: [], color: '' }], fills: [{ pts: [], color: '#00ff00' }], texts: [{ s: 'a', color: '#0000ff' }, { s: 'b' }], pictures: [{ id: 1, color: '#123456' }], ...o });
C('blackSheet', {}, () => K.blackSheet(sheet()));
C('blackSheet', { stamp: true }, () => K.blackSheet(sheet({ statusStamp: { text: 'DRAFT', color: { rgb: [1, 0, 0], aci: 1, hex: '#ff0000' }, x: 1 } })));
C('blackSheet', { stamp: 'nocolor' }, () => K.blackSheet(sheet({ statusStamp: { text: 'OK' } })));
C('blackSheet', { stamp: 'null' }, () => K.blackSheet(sheet({ statusStamp: null })));
C('blackSheet', { nolc: true }, () => { const s = sheet(); delete s.lineColors; return K.blackSheet(s); });
C('blackSheet', { empty: true }, () => K.blackSheet(sheet({ strokes: [], fills: [], texts: [] })));
C('blackSheet', { nostrokes: true }, () => { const s = sheet(); delete s.strokes; return K.blackSheet(s); });
C('blackSheet', { order: true }, () => K.blackSheet({ texts: [{ s: 1, color: '#fff' }], extra: 1, fills: [], lineColors: {}, strokes: [{ color: 'x' }] }));
console.log(JSON.stringify({ drawing: drawing(), sheet: sheet(), cases }));
