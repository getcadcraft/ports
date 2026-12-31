// Node oracle for asm-parts-list.js (0.17.0). The app's English catalog is loaded without the two Kind words (pipelist.kind,
// mw520.kind.part), which no Rust catalog has yet: a message for them is the key.
//   node tests/oracle_js/asm_parts_list_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_parts_list_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const I18N = await import(pathToFileURL(path.join(appDir, 'i18n.js')).href);
const strings = JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8'));
delete strings['pipelist.kind']; delete strings['mw520.kind.part'];
I18N.init({ locale: 'en', strings });
const L = await import(pathToFileURL(path.join(appDir, 'asm-parts-list.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];

// bom rows as the JSON holds them (props an object of lower-case names); the JS gets a Map
const boms = {
  basic: [
    { pid: 'a1', qty: 2, number: 'P-1', name: 'Bracket', description: 'An L bracket', supplier: 'Acme', orderNo: 'A-100', material: 'Steel', massEach: 12.3456, props: { weight: 'x', colour: 'red' } },
    { pid: 'a2', qty: 1, name: 'Plate', massEach: 1500.5678, props: {} },
    { pid: 'a3', qty: 8, number: '', name: 'Screw M4', material: 'Zinc', massEach: 0.005, fastener: true },
    { pid: 'a4', qty: 8, name: 'Nut M4', massEach: null, fastener: true },
    { pid: 'a5', qty: 3, name: 'Washer', massEach: 999.996, fastener: true, props: { colour: 'blue' } },
  ],
  pipes: [
    { pid: 'a1', qty: 1, name: 'Frame', massEach: 5 },
    { pid: 'p1', qty: 2, name: 'Pipe A', massEach: 1000, kind: 'pipe', lengthText: '120 mm', size: 'DN20' },
    { pid: 'a3', qty: 4, name: 'Clip', massEach: 0, fastener: true, kind: 'part' },
  ],
  odd: [{ pid: 'z9', qty: 0, name: undefined, massEach: 1e6 }, { pid: 'z8', qty: 1.5, name: '', description: 0, massEach: 0.001 }],
  one: [{ pid: 'a2', qty: 7, number: '7', name: 'Seven', description: 'D', supplier: 'S', orderNo: 'O', material: 'M', massEach: 3.14159 }],
  empty: [],
};
const toJs = (bom) => bom.map((r) => ({ ...r, ...(r.props ? { props: new Map(Object.entries(r.props)) } : {}) }));
const mk = (o = {}) => ({ ...L.newPartsList(), ...o });
const pls = {
  fresh: mk(),
  synced: mk({ order: ['a1', 'a2', 'a3', 'a4', 'a5'], numbers: { a1: 1, a2: 2, a3: 3, a4: 4, a5: 5 } }),
  partial: mk({ order: ['a3', 'a1'], numbers: { a3: 9, a1: 2 } }),
  stale: mk({ order: ['gone', 'a1', 'a2'], numbers: { gone: 4, a1: 1, a2: 2 }, extra: [{ key: 'x1' }], edits: { x1: { name: 'Hand' }, a1: { name: 'Renamed', qty: '5' }, a2: { mass: 'heavy' } } }),
  group: mk({ order: ['a1', 'a3', 'a2', 'a4', 'a5'], numbers: { a1: 1, a3: 2, a2: 3, a4: 4, a5: 5 }, fasteners: 'group' }),
  omit: mk({ order: ['a1', 'a3', 'a2', 'a4', 'a5'], numbers: { a1: 1, a3: 2, a2: 3, a4: 4, a5: 5 }, fasteners: 'omit' }),
  props: mk({ props: ['Colour', 'weight', 'Missing'], cols: ['item', 'name'] }),
  pipes: mk({ order: ['a1', 'p1', 'a3'], numbers: { a1: 1, p1: 2, a3: 3 } }),
  hand: mk({ extra: [{ key: 'x1' }, { key: 'x2' }], numbers: { x1: 1, x2: 2 }, order: ['x2', 'x1'], edits: { x2: { description: 'typed', name: 'Two' } } }),
  nocols: mk({ cols: ['item'] }),
};
const more = [{ key: 'h1', kind: 'Harness', qty: 2, length: '300', name: 'Cable', description: 'd' }, { key: 'h2', kind: 'Hose', qty: 1, length: '', name: 'Tube' }];
const rec = (op, args, pn, bn, fn, withAfter = true) => {
  const pl = clone(pls[pn] ?? pn), bom = boms[bn];
  const p = clone(pl);
  const out = run(() => fn(p, toJs(bom)));
  cases.push({ op, args: J(args), pl: pn, bom: bn, out, ...(withAfter && JSON.stringify(p) !== JSON.stringify(pl) ? { after: J(p) } : {}) });   // no `after`: the list is as it was
};
const rowsOf = (pl, bom, m = []) => L.partsRows(pl, bom, m);
for (const pn of Object.keys(pls)) for (const bn of Object.keys(boms)) {
  if (bn === 'odd' && !['fresh', 'stale', 'hand'].includes(pn)) continue;
  if (bn === 'empty' && !['fresh', 'stale', 'group'].includes(pn)) continue;
  rec('partsRows', [], pn, bn, (p, b) => rowsOf(p, b), true);
  if (['basic', 'pipes'].includes(bn)) rec('partsRows', ['more'], pn, bn, (p, b) => rowsOf(p, b, more), true);
  rec('listCols', [], pn, bn, (p, b) => L.listCols(p, rowsOf(p, b)), false);
  if (bn === 'pipes') rec('listCols', ['more'], pn, bn, (p, b) => L.listCols(p, rowsOf(p, b, more)), false);
  rec('sync', [], pn, bn, (p, b) => L.syncPartsList(p, b));
  rec('renumber', [], pn, bn, (p, b) => L.renumberParts(p, b));
  rec('sortByNumber', [], pn, bn, (p, b) => L.sortByNumber(p, b));
  rec('addHandRow', [], pn, bn, (p, b) => L.addHandRow(p, b));
  rec('withFastenerHeading', ['Fasteners'], pn, bn, (p, b) => L.withFastenerHeading(rowsOf(p, b), p, 'Fasteners'), false);
}
listColsExtra: {
  const rows = [{ pipe: true }], rows2 = [{ harness: true }];
  for (const cols of [['item', 'qty', 'name'], ['item', 'name'], ['name'], [], ['qty', 'item']]) for (const r of [rows, rows2, []]) cases.push({ op: 'listColsRaw', args: J([cols, r]), out: run(() => L.listCols({ cols, props: ['A'] }, r)) });
}
for (const pn of ['stale', 'group', 'omit', 'synced', 'fresh']) for (const bn of ['basic', 'pipes']) {
  for (const key of ['a1', 'a3', 'a5', 'p1', 'x1', 'zz']) for (const d of [-1, 1, 2]) rec('movePart', [key, d], pn, bn, (p, b) => L.movePart(p, key, d, b));
  for (const key of ['a1', 'a3']) for (const n of [2, 5, 9999, 10000, 0, 1.5, NaN]) rec('setItemNumber', [key, n], pn, bn, (p, b) => L.setItemNumber(p, key, n, b));
  rec('setItemNumber', ['nokey', 2], pn, bn, (p, b) => L.setItemNumber(p, 'nokey', 2, b));
  if (['stale', 'group'].includes(pn) && bn === 'basic' || (pn === 'fresh' && bn === 'one')) for (const key of ['a1', 'x1', 'a3']) {
    for (const [field, value] of [['name', 'New name'], ['name', 'Bracket'], ['name', null], ['name', undefined], ['qty', '2'], ['mass', '12.35 g'], ['mass', 'x'.repeat(200)], ['number', 'P-1'], ['description', 'a\u0001b\u007f\u0085c'], ['bogus', 'x'], ['material', 'Steel'], ['name', 12], ['name', '\u{1F600}'.repeat(70)]])
      rec('setPartText', [key, field, value === undefined ? { undef: true } : value], pn, bn, (p, b) => L.setPartText(p, key, field, value, b));
  }
  for (const key of ['x1', 'a1', 'gone']) rec('removeHandRow', [key], pn, bn, (p) => L.removeHandRow(p, key));
}
for (const pn of ['fresh', 'nocols', 'props']) for (const col of ['qty', 'item', 'orderNo', 'bogus', 'mass']) for (const on of [true, false]) rec('setColumn', [col, on], pn, 'one', (p) => L.setColumn(p, col, on));
for (const pn of ['props', 'fresh']) for (const [name, on] of [['Colour', false], ['colour', true], ['New', true], ['weight', false], ['A', true], ['Missing', false]]) rec('setPropColumn', [name, on], pn, 'one', (p) => L.setPropColumn(p, name, on));
{ const p = mk({ props: Array.from({ length: 100 }, (_, i) => 'c' + i) }); pls.many = p; rec('setPropColumn', ['extra', true], 'many', 'one', (q) => L.setPropColumn(q, 'extra', true)); }
{ const p = mk({ extra: Array.from({ length: 100 }, (_, i) => ({ key: 'x' + (i + 1) })) }); pls.full = p; rec('addHandRow', [], 'full', 'one', (q, b) => L.addHandRow(q, b)); }
{ const p = mk({ extra: [{ key: 'x2' }], numbers: { x1: 3 } }); pls.gaps = p; rec('addHandRow', [], 'gaps', 'one', (q, b) => L.addHandRow(q, b)); }
// readPartsList
const KEY41 = 'k'.repeat(41), KEY40 = 'k'.repeat(40);
const good = { cols: ['item', 'qty', 'name'], order: ['a1', 'a2'], numbers: { a1: 1, a2: 2 }, edits: { a1: { name: 'N' } }, extra: [{ key: 'x1' }], sheet: 's2', at: [10, 20], hidden: true, fasteners: 'group', props: ['Colour'] };
const raws = [good, null, undefined, 5, 'x', [], {}, { order: 'x' }, { order: [] }, { $order: 2001 },
  { ...good, cols: ['qty'] }, { ...good, cols: ['item'] }, { ...good, cols: ['mass', 'bogus', 'item', 'name'] }, { ...good, cols: 'x' }, { ...good, cols: [] },
  { ...good, order: ['a1', 'a1', 'b b', 5, null, 'ok-1_', '', KEY40, KEY41, 'é', 'a\n'] },
  { ...good, numbers: { a1: 1, a2: 1, a3: 2.5, a4: 0, a5: 10000, a6: 9999, __proto__: 7, 'b b': 3, [KEY41]: 4, a7: '3', a8: null, a9: 4 } }, { ...good, numbers: [1, 2, 3] }, { ...good, numbers: 'x' }, { ...good, numbers: null },
  { ...good, edits: { a1: { name: 'x\u0001y', description: 5, supplier: 's'.repeat(200), mass: '' }, a2: null, a3: 5, a4: 'str', a5: [], a6: { bogus: 'x' }, 'b b': { name: 'q' }, a7: { qty: '2', number: 'n', material: 'm', orderNo: 'o' } } }, { ...good, edits: [{ name: 'idx0' }] }, { ...good, edits: 'x' },
  { ...good, extra: [{ key: 'x1' }, { key: 'x1' }, { key: 'x0' }, { key: 'x10000' }, { key: 'x9999' }, { key: 'y1' }, null, 5, { key: 5 }, { key: 'x12' }] }, { ...good, extra: Array.from({ length: 150 }, (_, i) => ({ key: 'x' + (i + 1) })) }, { ...good, extra: 'x' },
  { ...good, sheet: 's0' }, { ...good, sheet: 's100000' }, { ...good, sheet: 's99999' }, { ...good, sheet: 5 }, { ...good, sheet: 'S1' },
  { ...good, at: [5000, -5000] }, { ...good, at: [5001, 0] }, { ...good, at: [1] }, { ...good, at: [1, 2, 3] }, { ...good, at: ['1', 2] }, { ...good, at: [NaN, 2] }, { ...good, at: 'x' },
  { ...good, hidden: 1 }, { ...good, hidden: 0 }, { ...good, hidden: 'no' }, { ...good, hidden: undefined },
  { ...good, fasteners: 'omit' }, { ...good, fasteners: 'other' }, { ...good, fasteners: undefined },
  { ...good, props: ['A', 'a', ' B ', '', 5, null, 'c\u0001d', 'x'.repeat(60), 'Colour'] }, { ...good, props: Array.from({ length: 120 }, (_, i) => 'p' + i) }, { ...good, props: 'x' }, { order: [], props: ['Z'], numbers: { a: 1 }, extra: [], edits: {} }];
for (const raw0 of raws) { const raw = raw0 && raw0.$order ? { order: Array.from({ length: raw0.$order }, (_, i) => 'k' + i) } : raw0; cases.push({ op: 'readPartsList', args: J([raw0]), out: run(() => L.readPartsList(raw)) }); }
cases.push({ op: 'consts', args: [], out: run(() => ({ PL_COLUMNS: L.PL_COLUMNS, PL_DEFAULT_COLUMNS: L.PL_DEFAULT_COLUMNS, PL_FIELDS: L.PL_FIELDS, MAX_ROWS: L.MAX_ROWS, MAX_EXTRA: L.MAX_EXTRA, MAX_PROP_COLS: L.MAX_PROP_COLS, fresh: L.newPartsList() })) });
process.stdout.write(JSON.stringify({ boms, more, pls, cases }));
