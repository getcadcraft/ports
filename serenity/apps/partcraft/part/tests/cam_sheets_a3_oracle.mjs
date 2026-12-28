// The Node oracle for the nest DXF reader (nest/nest.js readOutlines) and the sheet-to-G-code path of cam-sheets.js
// (sheetsFromDxf, sheetPrograms, sheetsGcode), PartCraft 0.17.0, run unchanged on small hand-written DXF files (layers SHEET /
// PARTS / LABELS, units, bulges, circles, arcs, polylines, open outlines, parts off the sheets, missing parts).
//   node tests/cam_sheets_a3_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_sheets_a3_oracle.json
import { start } from './cam_a2_lib.mjs';
const L = await start(import.meta, process.argv);
const NEST = await L.imp('nest/nest.js'), SH = await L.imp('cam-sheets.js');
const { run } = L;
const fnv = (s) => { let h = 0xcbf29ce484222325n; for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16); };

const dxf = (ents, { units, measurement, eol = '\n' } = {}) => {
  const P = [];
  const put = (c, v) => P.push(String(c), String(v));
  put(0, 'SECTION'); put(2, 'HEADER');
  if (units !== undefined) { put(9, '$INSUNITS'); put(70, units); }
  if (measurement !== undefined) { put(9, '$MEASUREMENT'); put(70, measurement); }
  put(0, 'ENDSEC'); put(0, 'SECTION'); put(2, 'ENTITIES');
  for (const e of ents) for (let i = 0; i < e.length; i += 2) put(e[i], e[i + 1]);
  put(0, 'ENDSEC'); put(0, 'EOF');
  return P.join(eol) + eol;
};
const lw = (layer, pts, closed = true) => [0, 'LWPOLYLINE', 8, layer, 90, pts.length, 70, closed ? 1 : 0, ...pts.flatMap(([x, y, b]) => [10, x, 20, y, ...(b ? [42, b] : [])])];
const rect = (layer, x0, y0, x1, y1) => lw(layer, [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
const circle = (layer, x, y, r) => [0, 'CIRCLE', 8, layer, 10, x, 20, y, 40, r];
const line = (layer, a, b) => [0, 'LINE', 8, layer, 10, a[0], 20, a[1], 11, b[0], 21, b[1]];
const arc = (layer, c, r, a0, a1) => [0, 'ARC', 8, layer, 10, c[0], 20, c[1], 40, r, 50, a0, 51, a1];
const text = (x, y, s, layer = 'LABELS') => [0, 'TEXT', 8, layer, 10, x, 20, y, 40, 3, 1, s];
const rr = (layer, x0, y0, x1, y1, r) => lw(layer, [[x0 + r, y0, 0.41421356], [x1 - r, y0], [x1, y0 + r, 0.41421356], [x1, y1 - r], [x1 - r, y1, 0.41421356], [x0 + r, y1], [x0, y1 - r, 0.41421356], [x0, y0 + r]].map((p, i) => (i % 2 === 0 ? [p[0], p[1], p[2]] : [p[0], p[1]])));

const base = [
  rect('SHEET', 0, 0, 100, 60), rect('SHEET', 0, -70, 100, -10),
  rect('PARTS', 10, 10, 40, 30), circle('PARTS', 25, 20, 3), text(25, 20, 'A1'),
  rr('PARTS', 50, 10, 90, 40, 6), circle('PARTS', 70, 25, 5), text(70, 25, 'B2'),
  rect('PARTS', 10, -60, 45, -20), text(30, -40, 'C3'),
];
// an outline made of lines and an arc (chained), on the second sheet
const chained = [line('PARTS', [55, -60], [90, -60]), line('PARTS', [90, -60], [90, -30]), arc('PARTS', [72.5, -30], 17.5, 0, 180), line('PARTS', [55, -30], [55, -60]), text(72, -45, 'D4')];

const cases = {
  basic: dxf([...base], { units: 4 }),
  crlf: dxf([...base], { units: 4, eol: '\r\n' }),
  inches: dxf([rect('SHEET', 0, 0, 4, 3), rect('PARTS', 0.5, 0.5, 2, 1.5), text(1, 1, 'IN')], { units: 1 }),
  measurement_in: dxf([rect('SHEET', 0, 0, 4, 3), rect('PARTS', 0.5, 0.5, 2, 1.5), text(1, 1, 'M0')], { measurement: 0 }),
  measurement_mm: dxf([rect('SHEET', 0, 0, 400, 300), rect('PARTS', 50, 50, 200, 150), text(100, 100, 'M1')], { measurement: 1 }),
  cm: dxf([rect('SHEET', 0, 0, 10, 6), rect('PARTS', 1, 1, 4, 3), text(2, 2, 'CM')], { units: 5 }),
  metres: dxf([rect('SHEET', 0, 0, 1, 0.6), rect('PARTS', 0.1, 0.1, 0.4, 0.3), text(0.2, 0.2, 'M')], { units: 6 }),
  no_units: dxf([rect('SHEET', 0, 0, 100, 60), rect('PARTS', 10, 10, 40, 30), text(20, 20, 'NU')]),
  chained: dxf([...base, ...chained], { units: 4 }),
  open_loop: dxf([...base, line('PARTS', [0, 0], [5, 5]), line('PARTS', [5, 5], [9, 2])], { units: 4 }),
  unplaced: dxf([...base, rect('PARTS', 200, 200, 220, 220), text(210, 210, 'OUT')], { units: 4 }),
  no_sheets: dxf([rect('PARTS', 10, 10, 40, 30), text(20, 20, 'X')], { units: 4 }),
  no_parts: dxf([rect('SHEET', 0, 0, 100, 60)], { units: 4 }),
  no_entities: 'hello\nworld\n',
  empty: '',
  unlabelled: dxf([rect('SHEET', 0, 0, 100, 60), rect('PARTS', 10, 10, 40, 30), rect('PARTS', 50, 10, 90, 50), text(70, 30, 'ONLY')], { units: 4 }),
  label_order: dxf([rect('SHEET', 0, 0, 100, 60), rect('PARTS', 10, 10, 40, 30), rect('PARTS', 50, 10, 90, 50), rect('PARTS', 10, 35, 40, 55), text(70, 30, 'FIRST'), text(25, 45, 'SECOND'), text(25, 20, 'THIRD')], { units: 4 }),
  polyline_old: dxf([rect('SHEET', 0, 0, 100, 60), [0, 'POLYLINE', 8, 'PARTS', 66, 1, 70, 1, 0, 'VERTEX', 8, 'PARTS', 10, 10, 20, 10, 0, 'VERTEX', 8, 'PARTS', 10, 40, 20, 10, 42, 0.5, 0, 'VERTEX', 8, 'PARTS', 10, 40, 20, 30, 0, 'VERTEX', 8, 'PARTS', 10, 10, 20, 30, 0, 'SEQEND', 8, 'PARTS'], text(20, 20, 'PL')], { units: 4 }),
  polyline_mesh: dxf([rect('SHEET', 0, 0, 100, 60), [0, 'POLYLINE', 8, 'PARTS', 66, 1, 70, 64, 0, 'VERTEX', 8, 'PARTS', 10, 1, 20, 1, 70, 192, 0, 'SEQEND', 8, 'PARTS'], rect('PARTS', 10, 10, 40, 30)], { units: 4 }),
  ellipse_spline: dxf([rect('SHEET', 0, 0, 100, 60), [0, 'ELLIPSE', 8, 'PARTS', 10, 50, 20, 30, 11, 20, 21, 0, 40, 0.5, 41, 0, 42, 6.283185307179586], [0, 'SPLINE', 8, 'PARTS', 70, 8], [0, 'ELLIPSE', 8, 'PARTS', 10, 20, 20, 20, 11, 5, 21, 5, 40, 0.5, 41, 0, 42, 3.1]], { units: 4 }),
  arcs_full: dxf([rect('SHEET', 0, 0, 100, 60), [0, 'ARC', 8, 'PARTS', 10, 30, 20, 30, 40, 15, 50, 10, 51, 10], circle('PARTS', 30, 30, 4), text(30, 30, 'FULL'), [0, 'ARC', 8, 'PARTS', 10, 80, 20, 30, 40, 5, 50, 350, 51, 40]], { units: 4 }),
  lower_layers: dxf([rect('sheet', 0, 0, 100, 60), rect('parts', 10, 10, 40, 30), text(20, 20, 'lc', 'labels'), rect('REMNANTS', 60, 5, 90, 55), rect('0', 1, 1, 2, 2)], { units: 4 }),
  nested_holes: dxf([rect('SHEET', 0, 0, 100, 60), rect('PARTS', 10, 10, 90, 50), rect('PARTS', 20, 20, 80, 40), rect('PARTS', 30, 25, 40, 35), circle('PARTS', 60, 30, 3), text(15, 15, 'NEST')], { units: 4 }),
  tiny_sheet: dxf([rect('SHEET', 0, 0, 20, 20), rect('PARTS', 2, 2, 18, 18), circle('PARTS', 10, 10, 8), text(5, 5, 'BIG')], { units: 4 }),
};
for (const [name, t] of Object.entries(cases)) {
  const ro = (skip) => NEST.readOutlines(t, { skipLayers: skip });
  run('readOutlines', { name, skip: [] }, () => ro([]));
  run('readOutlines', { name, skip: ['PARTS', 'LABELS', 'REMNANTS'] }, () => ro(['PARTS', 'LABELS', 'REMNANTS']));
  run('sheetsFromDxf', { name, scale: null }, () => SH.sheetsFromDxf(t));
  if (name === 'basic' || name === 'inches') run('sheetsFromDxf', { name, scale: 2 }, () => SH.sheetsFromDxf(t, { scale: 2 }));
}
const summary = (r) => ({ files: r.files.map((f) => ({ sheet: f.sheet, name: f.name, ext: f.ext, info: f.info, len: f.text.length, hash: fnv(f.text), head: f.text.split('\n').slice(0, 16) })), notes: r.notes });
const optsSet = {
  default: { thickness: 12 },
  fanuc: { thickness: 18, post: 'fanuc', name: 'Job', program: 2000 },
  tabs: { thickness: 12, tabs: 3, tabWidth: 5, tabHeight: 3, stepdown: 4, lead: 1, breakthrough: 0.5, leave: 0.1 },
  tool: { thickness: 10, tool: { d: 3, flutes: 1 }, material: 'aluminum', coolant: 'flood', machine: { maxRpm: 12000 } },
  big_tool: { thickness: 12, tool: { d: 40 } },
  linuxcnc: { thickness: 12, post: 'linuxcnc', origin: 'stock-bottom-min' },
  heid: { thickness: 12, post: 'heidenhain' },
  custom_missing: { thickness: 12, post: 'custom:nope' },
  bad_post: { thickness: 12, post: 'nonsense' },
  no_thickness: {},
  zero_thickness: { thickness: 0 },
  scale: { thickness: 12, scale: 1 },
};
for (const name of ['basic', 'chained', 'inches', 'unplaced', 'no_sheets', 'no_parts', 'unlabelled', 'label_order', 'nested_holes', 'tiny_sheet', 'arcs_full']) {
  for (const [on, o] of Object.entries(optsSet)) {
    if (!['basic', 'chained'].includes(name) && !['default', 'big_tool'].includes(on)) continue;
    run('sheetsGcode', { name, opts: on }, () => summary(SH.sheetsGcode(cases[name], o)));
  }
}
run('sheetsGcode', { name: 'custom_ok', opts: 'custom' }, () => { const t = cases.basic; return summary(SH.sheetsGcode(t, { thickness: 12, post: 'custom:mine', posts: [{ id: 'mine', text: '' }] })); });
L.cases.push({ fn: '$texts', input: cases, out: { ok: optsSet } });
L.finish();
