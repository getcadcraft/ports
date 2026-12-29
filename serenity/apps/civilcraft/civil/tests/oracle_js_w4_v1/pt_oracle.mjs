// node --import ./loader.mjs pt_oracle.mjs   (APP = the 0.17.0 app folder; default ./app is a symlink in this folder)
const APP = process.env.APP || './app';
import { readFileSync } from 'node:fs';
const I = await import(APP + '/i18n.js');
I.init({ strings: JSON.parse(readFileSync(APP + '/lang/en.json', 'utf8')) });   // the English words: t() answers with them, as the app does
const P = await import(APP + '/plan-tables.js');
const { PointTable } = await import(APP + '/point-table.js');
const out = { consts: [P.MAX_ROWS, P.MAX_TABLES, P.DEF_ROWS, P.DEF_MM, P.KINDS, P.COLUMNS, P.LAYER_OF, P.SHAPES], clean: [], tables: [], layouts: [], widths: [], labels: [] };
// cleanPlanTable on good and hostile records
const base = { id: 'tb1', kind: 'parcels', x: 10, y: 20, mm: 2.5, cols: ['name', 'area'], source: { ids: ['r1', 'r2', 'r1', 'x9', 5, ['r3']] } };
const recs = [base, { ...base, kind: 'courses', source: { parcel: 'r4' } }, { ...base, kind: 'courses', source: {} }, { ...base, kind: 'courses' }, { ...base, kind: 'points', rows: 7.6, source: { mode: 'group', group: 'pg3' } },
  { ...base, kind: 'points', source: { mode: 'group', group: 'xx' } }, { ...base, kind: 'points', rows: 99999, mm: 99, source: { mode: 'sel', names: ['a', 'b\u0001c', 'a', null, '', 'x'.repeat(60), 7], skipped: 3 } },
  { ...base, kind: 'points', mm: -1, source: { mode: 'sel', names: 'nope', skipped: 2.5 } }, { ...base, kind: 'points', rows: 'x', source: { mode: 'shape', shape: { kind: 'pad', id: 'pd12' } } },
  { ...base, kind: 'points', source: { mode: 'shape', shape: { kind: 'zzz', id: 'pd12' } } }, { ...base, kind: 'points', source: { mode: 'shape', shape: { kind: 'constructor', id: 'pd12' } } }, { ...base, kind: 'points', source: { mode: 'shape', shape: { kind: 'feature', id: 'F1' } } },
  { ...base, kind: 'points', source: { mode: 'shape' } }, { ...base, kind: 'points', source: { mode: 'weird' } }, { ...base, kind: 'points', source: 5 }, { ...base, kind: 'points', source: [1] },
  { ...base, cols: [] }, { ...base, cols: ['zz'] }, { ...base, cols: 'name' }, { ...base, cols: undefined }, { ...base, id: 'x1' }, { ...base, id: 7 }, { ...base, x: 1e9 }, { ...base, y: NaN }, { ...base, x: '5' }, { ...base, kind: 'nope' }, null, 5, 'tb', [], { ...base, mm: 0.1 }, { ...base, source: { ids: null } }, { ...base, source: { ids: 'r1' } }];
for (const r of recs) out.clean.push({ in: r === undefined ? null : r, out: P.cleanPlanTable(r) });
const list = [base, { ...base, id: 'tb2' }, { ...base, id: 'tb1' }, { ...base, id: 'bad' }, null, { ...base, id: 'tb3', kind: 'points', source: { mode: 'all' } }];
out.cleanList = { in: list, out: P.cleanPlanTables(list), notList: P.cleanPlanTables(null), notArr: P.cleanPlanTables({}), many: P.cleanPlanTables(Array.from({ length: 130 }, (_, i) => ({ ...base, id: 'tb' + i }))).length };
for (const id of ['name', 'area', 'perim', 'no', 'bearing', 'dist', 'radius', 'length', 'delta', 'n', 'y', 'x', 'z', 'd', 'zz']) for (const u of ['ft', 'm', 'x']) out.labels.push({ id, u, l: P.columnLabel(id, u) });
for (const s of ['', 'Name', 'Parcel table: ABC', 'Mm@%.,:;', 'a°f()-"', 'iIlwm W', 'Ünïcode', '123456']) out.widths.push({ s, w: P.textWidth(s) });
// state
const sq = (x, y, s, o = {}) => [{ x, y, ...o }, { x: x + s, y }, { x: x + s, y: y + s }, { x, y: y + s }];
const state = {
  parcels: [
    { id: 'r1', name: 'Lot 1', pts: sq(0, 0, 100) },
    { id: 'r2', name: 'Lot 2', pts: [{ x: 200, y: 0, b: 0.4 }, { x: 300, y: 0 }, { x: 300, y: 100, b: -0.25 }, { x: 200, y: 120 }], members: [1, 2] },
    { id: 'r3', name: 'Big', pts: sq(1000, 1000, 5000) },
    { id: 'r4', name: 'Tri', pts: [{ x: 0, y: 0 }, { x: 40.5, y: 3.25 }, { x: 10, y: 55.125 }] },
  ],
  features: [{ id: 'f1', name: 'Edge', z: 99.5, pts: [{ x: 1, y: 2 }, { x: 3, y: 4, z: 100.25 }, { x: 5, y: 6 }] }],
  pads: [{ id: 'pd12', name: 'Pad A', pts: sq(5, 5, 20) }, { id: 'pd13', pts: sq(5, 5, 20) }],
  pointGroups: [{ id: 'pg3', name: 'Trees', rules: { code: 'TREE* BH' } }, { id: 'pg4', name: '', rules: { numbers: '1-3, 8' } }, { id: 'pg5', name: 'None' }],
};
const pts = [];
for (let i = 1; i <= 30; i++) pts.push({ n: String(i), x: 1000 + i * 1.5, y: 2000 - i * 0.25, z: i % 4 === 0 ? null : 100 + i / 8, d: i % 3 === 0 ? 'TREE ' + i : i % 5 === 0 ? 'BH' : 'ROAD' });
pts.push({ n: 'A', x: 5, y: 6, z: 1.0005, d: '' }, { n: 'A', x: 7, y: 8, z: 2, d: 'TREE' }, { n: 'B', x: 1234567.891, y: -0.0004, z: null, d: 'x' });
const T = PointTable.from(pts), Tbig = PointTable.from(Array.from({ length: 2300 }, (_, i) => ({ n: String(i + 1), x: i, y: -i, z: i / 10, d: 'TREE' })));
const mk = (kind, cols, source, extra = {}) => P.cleanPlanTable({ id: 'tb9', kind, x: 100, y: 500, mm: 2, cols, source, ...extra });
const recsT = {
  parcelsAll: mk('parcels', ['name', 'area', 'perim'], { ids: null }), parcelsSome: mk('parcels', ['name', 'perim'], { ids: ['r2', 'r4', 'r9'] }), parcelsNone: mk('parcels', ['name'], { ids: [] }),
  courses2: mk('courses', ['no', 'bearing', 'dist', 'radius', 'length', 'delta'], { parcel: 'r2' }), courses4: mk('courses', ['no', 'bearing', 'dist'], { parcel: 'r4' }), coursesGone: mk('courses', ['no'], { parcel: 'r77' }),
  pointsAll: mk('points', ['n', 'y', 'x', 'z', 'd'], { mode: 'all' }, { rows: 12 }), pointsGroup: mk('points', ['n', 'd'], { mode: 'group', group: 'pg3' }), pointsGroup2: mk('points', ['n', 'x'], { mode: 'group', group: 'pg4' }), pointsGroupNone: mk('points', ['n'], { mode: 'group', group: 'pg5' }), pointsGroupGone: mk('points', ['n'], { mode: 'group', group: 'pg99' }),
  pointsSel: mk('points', ['n', 'x', 'z'], { mode: 'sel', names: ['3', 'A', 'B', 'nope', '17'], skipped: 4 }), pointsSelNo: mk('points', ['n'], { mode: 'sel', names: [] }),
  shapeFeature: mk('points', ['n', 'y', 'x', 'z'], { mode: 'shape', shape: { kind: 'feature', id: 'f1' } }), shapePad: mk('points', ['n', 'y', 'x', 'z', 'd'], { mode: 'shape', shape: { kind: 'pad', id: 'pd12' } }), shapePadNoName: mk('points', ['n', 'x'], { mode: 'shape', shape: { kind: 'pad', id: 'pd13' } }), shapeGone: mk('points', ['n'], { mode: 'shape', shape: { kind: 'pad', id: 'pd99' } }),
};
for (const [name, rec] of Object.entries(recsT)) for (const units of ['ft', 'm']) {
  const data = P.tableData(rec, { state, pointTable: T, units });
  const lay = P.layoutPlanTable(rec, data, units === 'm' ? 0.5 : 1);
  out.tables.push({ name, units, rec, data, lay: name.startsWith('pointsAll') || name.startsWith('courses2') || name.startsWith('parcelsAll') || name === 'shapePad' ? lay : { w: lay.w, h: lay.h, box: lay.box, n: lay.items.length, first: lay.items[0], last: lay.items[lay.items.length - 1] } });
}
{ const rec = recsT.pointsAll; const data = P.tableData(rec, { state, pointTable: Tbig, units: 'ft' }); out.big = { rows: data.rows.length, more: data.more, note: data.note, last: data.rows[data.rows.length - 1], lay: (({ w, h, box, items }) => ({ w, h, box, n: items.length }))(P.layoutPlanTable({ ...rec, rows: 500 }, data, 1)) };
  const g = P.tableData(mk('points', ['n'], { mode: 'group', group: 'pg3' }), { state, pointTable: Tbig, units: 'ft' }); out.bigGroup = { rows: g.rows.length, more: g.more, note: g.note }; }
// layout with a very wide title and a short table
{ const rec = P.cleanPlanTable({ id: 'tb5', kind: 'parcels', x: 0, y: 0, mm: 1, cols: ['perim'], source: { ids: ['r1'] } }); const data = P.tableData(rec, { state, pointTable: T, units: 'ft' }); data.title = 'A very long title that is wider than the whole table is'; out.wide = { data, lay: P.layoutPlanTable(rec, data, 2) }; }
out.points = pts; out.state = state;
console.log(JSON.stringify(out));
