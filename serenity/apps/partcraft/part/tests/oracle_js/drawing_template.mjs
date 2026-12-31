// Node oracle for drawing-border.js and drawing-template.js (0.17.0).
//   node tests/oracle_js/drawing_template.mjs <partcraft-0.17.0>/app > tests/data/drawing_template_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const B = await imp('drawing-border.js');
const T = await imp('drawing-template.js');
const S = await imp('sketch-svg.js');
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const tryit = (f) => { try { return { ok: jn(f()) }; } catch (e) { return { err: String(e.message) }; } };
const out = { border: [], fill: [], place: [], template: [], apply: [], neu: [], work: [], list: [], file: [], svg: [], model: [], svgs: {}, models: {} };

// ---- drawing-border.js
const okB = { name: 'A3 frame', w: 420, h: 297, lines: [[0, 0, 420, 0, 1], [420, 0, 420, 297, 0], [1, 2, 3, 4]], texts: [{ x: 10, y: 10, size: 3.5, text: '{title} by {drawn_by}', anchor: 'end', bold: 1, rot: 90 }, { x: 5, y: 5, size: 2, text: '   ' }, { x: 1, y: 1, size: 2, text: 'a\u0001b\u0085c{prop:Mass x}{param:d1}{nope}', anchor: 'weird', rot: 400 }] };
const borders = [okB, null, 5, [], {}, { ...okB, w: 49 }, { ...okB, h: 6001 }, { ...okB, w: '420' }, { ...okB, lines: 'x' }, { ...okB, texts: null }, { ...okB, lines: [[0, 0, 1, 'x']] },
  { ...okB, lines: [[0, 0, 1, 1, 'yes']], texts: [] }, { ...okB, lines: [], texts: [] }, { ...okB, lines: [[0, 0, 20001, 1]] }, { ...okB, lines: [null] },
  { ...okB, texts: [{ x: 0, y: 0, size: 0.05, text: 'a' }] }, { ...okB, texts: [{ x: 0, y: 0, size: 3, text: 7 }] }, { ...okB, texts: [null] },
  { ...okB, name: 'x\u0000y'.repeat(50) + '\ud83d\ude00' }, { ...okB, name: undefined, lines: [[0, 0, 1, 1, 0]], texts: [] }, { ...okB, name: 42, texts: [{ x: 0, y: 0, size: 3, text: 'é'.repeat(300) }] },
  { ...okB, lines: Array.from({ length: 6001 }, () => [0, 0, 1, 1, 0]), gen: 'lines6001' }, { ...okB, lines: Array.from({ length: 6000 }, (_, i) => [i, 0, 1, 1, i % 2]), texts: [], gen: 'lines6000' }, { ...okB, texts: Array.from({ length: 201 }, () => ({ x: 0, y: 0, size: 3, text: 'a' })), gen: 'texts201' }];
for (const b0 of borders) { const gen = b0?.gen; const b = b0 && typeof b0 === 'object' && !Array.isArray(b0) ? (({ gen: _g, ...r }) => r)(b0) : b0; const r = jn(B.readBorder(b)); out.border.push(gen ? { gen, ok: !!r, n: r ? r.lines.length : 0, sum: r ? r.lines.reduce((a, g) => a + g[0] + g[4], 0) : 0 } : { b: jn(b), r }); }
const vals = { title: 'Bracket', drawn_by: null, date: 5 };
for (const text of ['{title} by {drawn_by}', '{date}{date}', '{x}', '{prop:Mass}', '{param:a b}', '{prop:}', '{prop:a{b}', '{Title}', '{}', '{{title}}', '\\{title}', 'é{title}é', '{toString}', '{param:p}{prop:q}'])
  out.fill.push({ text, plain: B.fillFields(text, vals), looked: B.fillFields(text, vals, (k) => (k === 'param:p' ? 'P!' : k === 'prop:q' ? '' : undefined)) });
const b1 = B.readBorder(okB);
for (const [W, H] of [[420, 297], [210, 148.5], [297, 210], [420, 300], [430, 297], [840.5, 594], [100, 100], [0, 0]]) out.place.push({ W, H, same: B.sameShape(420, 297, W, H), r: jn(B.placeBorder(b1, W, H, vals, (k) => (k === 'prop:Mass x' ? 'M' : undefined))) });
out.place.push({ W: 420, H: 297, same: false, r: jn(B.placeBorder(null, 420, 297, vals)) });

// ---- drawing-template.js
const tb = B.readBorder({ name: 'f', w: 420, h: 297, lines: [[0, 0, 420, 0, 1]], texts: [{ x: 5, y: 5, size: 3, text: '{title}' }] });
const raws = [null, 3, 'x', [], {}, { name: '  ' }, { name: 'Basic' }, { name: 'Full\u0001 name' + 'x'.repeat(80), sheet: 'a4', portrait: 1, settings: { projection: 'first', standard: 'iso', font: 'Arial', textHeight: 3.5, labelHeight: 5, autoTable: true, junk: 1, units: null, language: 'en' }, title: { company: 'ACME', drawnBy: 'me', tolerance: 5, finish: 'anodise', logo: { x: 1 } }, border: tb, margins: { left: 20, right: 5, top: 5, bottom: 5 } },
  { name: 'sheetbad', sheet: 'zz' }, { name: 'sheetnull', sheet: null }, { name: 'a3', sheet: 'a3' }, { name: 'a0', sheet: 'a0', portrait: true }, { name: 'badborder', border: { w: 1 } }, { name: 'rev', revTable: { x: 1 } },
  { name: 'lines', settings: { lineColors: { a: 1 }, colors: 'x', dimEnd: 'arrow', leaderEnd: 'dot', centers: true, tangent: 'thin' } }, { name: 'settingsArr', settings: ['a'], title: 'x' }, { name: 'blank', margins: 0, border: 0, revTable: '' }];
const tpls = [];
for (const r of raws) { const v = T.readTemplate(JSON.parse(JSON.stringify(r ?? null))); out.template.push({ raw: jn(r), r: jn(v) }); if (v) tpls.push(v); }
const drawings = [{ sheet: 'a4', portrait: true, projection: 'third', textHeight: 4, title: { company: 'X', drawnBy: 'Y' }, views: [{ id: 'v1' }], notes: [], section: null, detail: null },
  { section: null, detail: null, notes: [], title: { finish: 'f' }, border: tb, revTable: { cols: 3 }, autoTable: true, units: { unit: 'mm' } }, { section: null, detail: null, notes: [] }];
for (const d of drawings) { const r = T.fromDrawing(JSON.parse(JSON.stringify(d)), 'From drawing'); out.template.push({ raw: { fromDrawing: jn(d) }, r: jn(r) }); if (r) tpls.push(r); }
out.template.push({ raw: { fromDrawing: 'empty name' }, r: jn(T.fromDrawing({}, '')) });
for (const tpl of tpls) for (const d of drawings) {
  const a = JSON.parse(JSON.stringify(d)); T.applyTemplate(a, tpl);
  const n = JSON.parse(JSON.stringify({ ...d, revisions: [1], status: 'draft', dims: [1], stray: 1 })); T.newFromTemplate(n, tpl);
  out.apply.push({ tpl: jn(tpl), d: jn(d), a: jn(a), keys: Object.keys(a) });
  out.neu.push({ tpl: jn(tpl), d: jn({ ...d, revisions: [1], status: 'draft', dims: [1], stray: 1 }), n: jn(n), keys: Object.keys(n) });
}
for (const d of [null, undefined, {}, { section: { of: 'front' } }, { scale: '1:2' }, { notes: [] }, { notes: [1] }, { views: 'x' }, { views: '' }, { dims: [0] }, { layout: {} }, { layout: { a: 1 } }, { sheets: [1] }, { breaks: [1] }, { items: { length: 3 } }, { detail: 1 }]) out.work.push({ d: jn(d ?? null), undef: d === undefined, r: T.hasWork(d) });
const many = Array.from({ length: 45 }, (_, i) => ({ name: 'T' + (i % 43) }));
for (const raw of [[], [{ name: 'a' }, { name: 'a', sheet: 'a4' }, { name: 'b' }, null, { name: 'c', sheet: 'bad' }], many, 'x', null, { 0: { name: 'a' } }]) out.list.push({ raw: jn(raw), r: jn(T.readList(raw)) });
const file = (o) => JSON.stringify(o);
const good = { app: 'PartCraft', kind: 'drawing-templates', version: 1, templates: [{ name: 'a' }, { name: 'b', sheet: 'a4' }] };
const texts = [file(good), file({ ...good, version: '1' }), file({ ...good, version: 2 }), file({ ...good, version: 0 }), file({ ...good, version: null }), file({ ...good, version: true }), file({ ...good, version: [1] }), file({ ...good, version: undefined }), file({ ...good, app: 'Other' }), file({ ...good, kind: 'x' }), file({ ...good, templates: 'x' }), file({ ...good, templates: [] }), file({ ...good, templates: [null, 3] }), '', 'not json', 'null', '[]', '{}', JSON.stringify(good, null, 3)];
for (const text of texts) out.file.push({ text, r: tryit(() => T.readFileText(text)) });
out.file_text = [T.toFileText([]), T.toFileText(tpls.slice(0, 4))];
out.file_text_in = jn(tpls.slice(0, 4));
const store = (init) => { const m = new Map(init); return { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => { m.set(k, v); }, m }; };
out.user = [];
for (const init of [[], [[T.STORE_KEY, '']], [[T.STORE_KEY, 'junk']], [[T.STORE_KEY, JSON.stringify([{ name: 'x' }, { name: 'x' }, { name: 'y', sheet: 'a4' }])]], [[T.STORE_KEY, '{}']]]) { const st = store(init); out.user.push({ init, r: jn(T.loadUser(st)) }); }
{ const st = store([]); const list = tpls.slice(0, 2); out.save = { ok: T.saveUser(list, st), text: st.m.get(T.STORE_KEY), in: jn(list), noStore: T.saveUser(list, null) }; }
out.consts = { ext: T.FILE_EXT, key: T.STORE_KEY, setting: T.SETTING_KEYS, title: T.TITLE_KEYS, maxTemplates: T.MAX_TEMPLATES, maxName: T.MAX_NAME, maxCad: T.MAX_CAD_ENTITIES };

// ---- a border from SVG
const svgs = {
  frame: '<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 420 297"><rect x="10" y="10" width="400" height="277" fill="none" stroke="#000" stroke-width="0.7"/><line x1="10" y1="260" x2="410" y2="260" stroke="#000" stroke-width="0.25"/><path d="M20 20 C 40 0, 60 40, 80 20" stroke="#000" stroke-width="0.5" fill="none"/><circle cx="100" cy="100" r="10" stroke="#000" fill="none"/><text x="20" y="270" font-size="5" font-family="Arial">Title {title}</text><text x="410" y="285" font-size="3" text-anchor="end" font-weight="bold">{date}</text><text x="200" y="285" font-size="3" text-anchor="middle" transform="rotate(-30 200 285)">tilt</text><image width="10" height="10" href="data:image/png;base64,AAAA"/></svg>',
  half: '<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="148.5mm"><polyline points="5,5 205,5 205,143 5,143 5,5" stroke="black" stroke-width="1" fill="none"/></svg>',
  nopage: '<svg xmlns="http://www.w3.org/2000/svg"><line x1="0" y1="0" x2="10" y2="10" stroke="black"/></svg>',
  odd: '<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm"><line x1="0" y1="0" x2="10" y2="10" stroke="black"/></svg>',
  empty: '<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm"></svg>',
};
for (const [name, text] of Object.entries(svgs)) for (const [W, H] of [[420, 297], [210, 148.5], [297, 210]]) {
  let svg = null, readErr = null;
  try { svg = S.readSvg(text); } catch (e) { readErr = String(e.message); }
  const row = { name, W, H, readErr };
  if (svg) { out.svgs[name] = jn(svg); row.r = tryit(() => T.borderFromSvg(text, W, H, 'svg ' + name)); row.len = text.length; }
  out.svg.push(row);
}

// ---- a border from a DWG / DXF model
const E = (type, o) => ({ type, layer: '0', ...o });
const rect = (x0, y0, x1, y1, o = {}) => [E('LINE', { start: { x: x0, y: y0, z: 0 }, end: { x: x1, y: y0, z: 0 }, ...o }), E('LINE', { start: { x: x1, y: y0 }, end: { x: x1, y: y1 }, ...o }), E('LINE', { start: { x: x1, y: y1 }, end: { x: x0, y: y1 }, ...o }), E('LINE', { start: { x: x0, y: y1 }, end: { x: x0, y: y0 }, ...o })];
const tblock = { name: 'TITLEBLK', record: 'R7', base: { x: 0, y: 0 }, flags: 0, entities: [...rect(0, 0, 100, 30), E('ATTDEF', { tag: 'Drawn By', value: 'nobody', height: 3, insert: { x: 2, y: 20 }, flags: 0 }), E('ATTDEF', { tag: 'CONST', value: 'const %%c5 %%d', height: 2.5, insert: { x: 2, y: 10 }, flags: 2, rotation: 0.3 }), E('TEXT', { value: 'Fixed %%p0.1', height: 2.5, insert: { x: 50, y: 5 }, hAlign: 1, vAlign: 0, align: { x: 55, y: 5 }, style: 'ST1' }), E('LINE', { start: { x: 0, y: 15 }, end: { x: 100, y: 15 }, lineweight: 50 })] };
const sheet = (extra = []) => ({ name: '*Paper_Space', record: 'R5', entities: [...rect(5, 5, 415, 292, { lineweight: 70 }), E('INSERT', { block: 'titleblk', insert: { x: 315, y: 5 }, scale: { x: 1, y: 1 }, rotation: 0, attribs: [E('ATTRIB', { tag: 'drawn_by', value: 'JOHN', height: 3, insert: { x: 317, y: 25 }, flags: 0 }), E('ATTRIB', { tag: 'x', value: 'hidden', height: 3, insert: { x: 0, y: 0 }, flags: 1 }), E('ATTRIB', { tag: 'Checked-By', mtext: { value: 'Q' }, height: 3, insert: { x: 317, y: 20 } })] }), E('MTEXT', { value: '{\\fArial|b1;Hello} {title} \\\\{date}\\P{prop:Mass} \\{x\\}', height: 4, insert: { x: 20, y: 280 }, width: 60, attach: 1, xAxis: { x: 1, y: 0 }, style: 'ST1', lineSpacing: 1 }), E('MTEXT', { value: 'a long line of text that must wrap across several rows of the width', height: 3, insert: { x: 20, y: 200 }, width: 30, attach: 5 }), E('MTEXT', { value: 'bottom right', height: 3, insert: { x: 400, y: 100 }, attach: 9, xAxis: { x: 0, y: 1 } }), E('VIEWPORT', { id: 2 }), E('VIEWPORT', { id: 1 }), ...extra] });
const baseModel = (extra = [], mo = {}) => ({ header: { INSUNITS: 4 }, blocks: [{ name: '*Model_Space', record: 'R1', entities: [E('LINE', { start: { x: 0, y: 0 }, end: { x: 1, y: 1 } })] }, sheet(extra), tblock], layouts: [{ name: 'Layout1', block: 'R5', paper: { w: 420, h: 297, units: 1 } }], tables: { layers: [{ name: 'HID', off: true }, { name: 'FRZ', frozen: true }, { name: 'NP', plot: false }, { name: 'HEAVY', lineweight: 60 }], styles: [{ name: 'ST1', font: 'simplex.shx' }, { name: 'ST2', font: 'Arial' }] }, ...mo });
const more = [E('CIRCLE', { center: { x: 100, y: 100 }, radius: 20, layer: 'HEAVY' }), E('ARC', { center: { x: 200, y: 100 }, radius: 15, startAngle: 5.5, endAngle: 1 }), E('ARC', { center: { x: 200, y: 100 }, radius: 15, startAngle: 1, endAngle: 1 }), E('CIRCLE', { center: { x: 0, y: 0 }, radius: 0 }),
  E('LWPOLYLINE', { closed: true, vertices: [{ x: 30, y: 30, bulge: 0.5 }, { x: 60, y: 30 }, { x: 60, y: 60, bulge: -1, startWidth: 1 }, { x: 30, y: 60 }] }), E('LWPOLYLINE', { vertices: [{ x: 70, y: 70 }, { x: 90, y: 70, bulge: 1e-12 }, { x: 90, y: 90 }], constantWidth: 0.6 }), E('POLYLINE_3D', { vertices: [{ x: 1, y: 1, bulge: 2 }, { x: 5, y: 5 }] }),
  E('LINE', { start: { x: 0, y: 0 }, end: { x: 100, y: 0 }, layer: 'HID' }), E('LINE', { start: { x: 0, y: 1 }, end: { x: 100, y: 1 }, layer: 'FRZ' }), E('LINE', { start: { x: 0, y: 2 }, end: { x: 100, y: 2 }, layer: 'NP' }), E('LINE', { start: { x: 0, y: 3 }, end: { x: 10, y: 3 }, invisible: true }), E('LINE', { start: { x: 0, y: 4 }, end: { x: 0, y: 4 } }),
  E('CIRCLE', { center: { x: 1, y: 1 }, radius: 3, extrusion: { x: 0.5, y: 0.5, z: 0.5 } }), E('CIRCLE', { center: { x: 150, y: 150 }, radius: 10, extrusion: { x: 0, y: 0, z: -1 } }), E('LINE', { start: { x: 1, y: 1 }, end: { x: 9, y: 9 }, extrusion: { x: 0, y: 0, z: -1 } }), E('TEXT', { value: 'down %%65', height: 3, insert: { x: 150, y: 140 }, extrusion: { x: 0, y: 0, z: -1 } }),
  E('HATCH', {}), E('IMAGE', {}), E('SOLID', {}), E('DIMENSION_LINEAR', {}), E('ARC_DIMENSION', {}), E('SPLINE', {}), E('UNKNOWN', { dxfName: 'ACAD_TABLE' }), E('UNKNOWN', {}), E('POINT', {}), E('TEXT', { value: '', height: 3, insert: { x: 0, y: 0 } }), E('TEXT', { value: 'no height', insert: { x: 0, y: 0 } }), E('TEXT', { value: 'rot', height: 2, rotation: 0.5, vAlign: 3, hAlign: 2, insert: { x: 300, y: 200 }, align: { x: 301, y: 201 } }), E('TEXT', { value: 'aligned', height: 2, hAlign: 4, vAlign: 2, insert: { x: 300, y: 220 }, align: { x: 310, y: 225 } }),
  E('INSERT', { block: 'missing', insert: { x: 0, y: 0 } }), E('INSERT', { block: 'LOOP', insert: { x: 0, y: 0 } }), E('MINSERT', { block: 'TITLEBLK', insert: { x: 10, y: 150 }, cols: 2, rows: 2, colSpacing: 110, rowSpacing: 40, scale: { x: 0.5, y: 0.5 }, rotation: 0.2 }), E('INSERT', { block: 'XREF', insert: { x: 0, y: 0 } })];
const blocksExtra = (m) => { m.blocks.push({ name: 'LOOP', record: 'R9', entities: [E('INSERT', { block: 'LOOP', insert: { x: 1, y: 1 } }), E('LINE', { start: { x: 0, y: 0 }, end: { x: 5, y: 5 } })] }, { name: 'XREF', record: 'R10', flags: 4, entities: [] }); return m; };
const models = {
  paper: blocksExtra(baseModel(more)),
  paperPlain: baseModel(),
  noUnits: { ...baseModel(), header: {}, layouts: [{ name: 'Layout1', block: 'R5', paper: { w: 420, h: 297, units: 0 } }] },
  noUnitsMm: { ...baseModel(), header: { INSUNITS: 0 } },
  inches: { ...baseModel(), header: { INSUNITS: 1 } },
  meters: { ...baseModel(), header: { INSUNITS: 6 }, layouts: [] },
  modelOnly: { header: { INSUNITS: 4 }, blocks: [{ name: '*MODEL_SPACE', entities: [...rect(0, 0, 1000, 700), E('TEXT', { value: 'Model {title}', height: 20, insert: { x: 10, y: 10 } })] }] },
  modelSmall: { header: {}, blocks: [{ name: '*Model_Space', entities: rect(0, 0, 3, 2) }] },
  fewPaper: { header: {}, blocks: [{ name: '*Paper_Space1', record: 'P1', entities: [E('LINE', { start: { x: 0, y: 0 }, end: { x: 5, y: 5 } })] }, { name: '*Paper_Space', record: 'P2', entities: rect(0, 0, 10, 10) }, { name: '*Model_Space', entities: [] }], layouts: [{ name: 'L', block: 'P2' }] },
  huge: { blocks: [{ name: '*Model_Space', entities: [...rect(0, 0, 50, 40), E('TEXT', { value: 'huge', height: 9000, insert: { x: 1, y: 1 } }), E('TEXT', { value: 'tiny', height: 0.01, insert: { x: 1, y: 1 } })] }] },
  empty: { blocks: [] },
  noBlocks: {},
  nullModel: null,
  blank: { blocks: [{ name: '*Model_Space', entities: [E('POINT', {})] }] },
  nanLine: { blocks: [{ name: '*Model_Space', entities: [E('LINE', { start: { x: NaN, y: 0 }, end: { x: 1, y: 1 } }), ...rect(0, 0, 10, 10)] }] },
  heavyW: { header: { INSUNITS: 4 }, blocks: [{ name: '*Model_Space', entities: [...rect(0, 0, 200, 100, { lineweight: -2 }), E('CIRCLE', { center: { x: 50, y: 50 }, radius: 30, lineweight: 40 }), E('LINE', { start: { x: 0, y: 0 }, end: { x: 5, y: 5 }, lineweight: -1, layer: 'HEAVY' }), E('LINE', { start: { x: 0, y: 0 }, end: { x: 5, y: 6 }, lineweight: -3 })] }], tables: { layers: [{ name: 'HEAVY', lineweight: 100 }] } },
  nested: { header: { INSUNITS: 4 }, blocks: [{ name: '*Model_Space', entities: [E('INSERT', { block: 'A', insert: { x: 10, y: 10 }, layer: 'HEAVY', rotation: Math.PI / 2, scale: { x: 2, y: 3 } })] }, { name: 'A', base: { x: 1, y: 1 }, entities: [E('INSERT', { block: 'B', insert: { x: 0, y: 0 }, layer: '0' }), E('LINE', { start: { x: 0, y: 0 }, end: { x: 10, y: 0 }, lineweight: -2 })] }, { name: 'B', entities: [...rect(0, 0, 20, 20, { lineweight: -2 }), E('ATTDEF', { tag: 'title', value: 'x', height: 3, insert: { x: 1, y: 1 }, flags: 2 }), E('ATTDEF', { tag: 'zzz', value: 'v', height: 3, insert: { x: 1, y: 1 }, flags: 0 })] }], tables: { layers: [{ name: 'HEAVY', lineweight: 70 }] } },
};
models.paper.tables.layers.push({ name: 'GONE', off: true });
for (const [name, m] of Object.entries(models)) for (const [W, H] of [[420, 297], [297, 210], [100, 80]]) { out.models[name] = jn(m); out.model.push({ name, W, H, r: tryit(() => T.borderFromModel(m, W, H, 'm ' + name)) }); }
// limits: more than 6000 line pieces, more than 200 words, more than 100000 entities (a generated model, the same on the Rust side)
out.gen = [];
for (const [kind, n] of [['lines', 6001], ['lines', 6000], ['words', 201], ['words', 200], ['entities', 100001], ['entities', 100000], ['minsert', 100002], ['arcs', 6001]]) {
  const es = [];
  if (kind === 'lines') for (let i = 0; i < n; i++) es.push(E('LINE', { start: { x: i % 400, y: 0 }, end: { x: i % 400, y: 10 + (i % 7) } }));
  if (kind === 'words') for (let i = 0; i < n; i++) es.push(E('TEXT', { value: 't' + i, height: 2, insert: { x: i % 300, y: 5 } }));
  if (kind === 'entities') for (let i = 0; i < n; i++) es.push(E('POINT', {}));
  if (kind === 'minsert') es.push(E('MINSERT', { block: 'A', insert: { x: 0, y: 0 }, cols: n, rows: 1, colSpacing: 1, rowSpacing: 1 }));
  if (kind === 'arcs') for (let i = 0; i < n; i++) es.push(E('CIRCLE', { center: { x: i % 300, y: 5 }, radius: 1 }));
  if (kind === 'entities') es.push(E('LINE', { start: { x: 0, y: 0 }, end: { x: 10, y: 10 } }));
  const m = { header: { INSUNITS: 4 }, blocks: [{ name: '*Model_Space', entities: es }, { name: 'A', entities: [E('LINE', { start: { x: 0, y: 0 }, end: { x: 1, y: 1 } })] }] };
  const r = tryit(() => T.borderFromModel(m, 420, 297, 'gen'));
  out.gen.push({ kind, n, r: r.err ? r : { ok: { lines: r.ok.border.lines.length, texts: r.ok.border.texts.length, scale: r.ok.scale, left: r.ok.left, sum: r.ok.border.lines.reduce((a, g) => a + g[0] + g[1] + g[2] + g[3] + g[4], 0) } } });
}
console.log(JSON.stringify(out));
