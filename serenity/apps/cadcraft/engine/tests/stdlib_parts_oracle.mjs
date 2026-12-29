// Oracle for stdlib_parts.rs (partsList, partsCsv, partsTable of stdlib.js, CadCraft 0.17.0):
//   node stdlib_parts_oracle.mjs <0.17.0 app dir> > data/stdlib_parts_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const S = await import(pathToFileURL(path.join(APP, 'stdlib.js')).href);
const I = await import(pathToFileURL(path.join(APP, 'i18n.js')).href);
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const ref = (attrs, extra = {}) => ({ type: 'insert', block: 'B', x: 0, y: 0, attrs, ...extra });
const P = (type, std, size, length, material, more = {}) => ({ 'CC-PART-TYPE': type, 'CC-PART-STD': std, 'CC-PART-SIZE': size, 'CC-PART-LENGTH': length, 'CC-PART-MATERIAL': material, ...more });
const docs = {
  empty: [],
  plain: [ref({ 'CC-PART-TYPE': 'Bolt', 'CC-PART-SIZE': 'M8' }), { type: 'line', x1: 0, y1: 0, x2: 1, y2: 1 }, ref({ OTHER: 'x' }), ref(undefined)],
  grouped: [
    ref(P('Hex bolt', 'ISO 4017', 'M8', '40', 'Steel 8.8', { 'CC-ITEM': '2', 'CC-QTY': '4', 'CC-WEIGHT-KG': '0.0345' })),
    ref(P('Hex bolt', 'ISO 4017', 'M8', '40', 'Steel 8.8', { 'CC-ITEM': ' 2 ', 'CC-QTY': '2' })),
    ref(P('Hex bolt', 'ISO 4017', 'M8', '40', 'Steel 8.8', { 'CC-ITEM': '10' })),
    ref(P('Hex bolt', 'ISO 4017', 'M8', '40', 'Steel 8.8', { 'CC-ITEM': '1', 'CC-QTY': 'x' })),
    ref(P('Nut', 'ISO 4032', 'M8', '', 'Steel', { 'CC-ITEM': '3', 'CC-QTY': '-1' })),
    ref(P('Nut', 'ISO 4032', 'M10', '', 'Steel', { 'CC-WEIGHT-KG': '0' })),
    ref(P('Beam', 'EN 10365', 'IPE 200', '3000', 'S355', { 'CC-ITEM': 'B1', 'CC-QTY': '1.5', 'CC-WEIGHT-KG': '22.4' })),
    ref(P('Beam', 'EN 10365', 'IPE 100', '3000', 'S355', { 'CC-ITEM': 'B2' })),
    ref(P('Beam', 'EN 10365', 'IPE 20', '3000', 'S355')),
    ref(P('Washer', 'ISO 7089', 'M8', '', 'Steel', { 'CC-ITEM': 'A11' })),
    ref(P('Washer', 'ISO 7089', 'M8', '', 'Steel', { 'CC-ITEM': 'A2' })),
    ref({ 'CC-PART-SIZE': '=cmd', 'CC-PART-TYPE': 'a,b "q"', 'CC-ITEM': 7, 'CC-QTY': 3, 'CC-WEIGHT-KG': 1.234 }),
  ],
};
const out = { cols: ['item', 'qty', 'part', 'standard', 'size', 'length', 'material', 'mass'].map((k) => I.t('std.parts.col.' + k)), cases: [] };
for (const [name, ents] of Object.entries(docs)) {
  const rows = S.partsList({ everyEntity: () => ents });
  const tables = [[{ x: 0, y: 0 }, 2.5], [{ x: 10.5, y: -3 }, 1]].map(([at, h]) => ({ at, h, ents: fix(S.partsTable(rows, at, h)) }));
  out.cases.push({ name, ents, rows: fix(rows), csv: S.partsCsv(rows), tables });
}
console.log(JSON.stringify(out));
