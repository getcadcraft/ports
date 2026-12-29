// The Node oracle for anno-heads.js and anno-symbols.js (BimCraft 0.17.0): head types and the head book, the families that are symbols, tag heads and
// head families, their geometry in paper mm (turned, scaled, bounded, with a tag's words written in), the head items, the symbols kept with views.
// One IFC model is made here (a new building, a few families, the head types and view symbols on the project); its text is written to
// tests/data/fp19f3_heads_model.ifc and the Rust test opens that very text.
//   node tests/fp19f3_heads_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const N = await imp('new-model.js'), WebIFC = await imp('ifc/api.js'), { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js'), { ModelWriter } = await imp('model-write.js');
const H = await imp('anno-heads.js'), S = await imp('anno-symbols.js'), READY = await imp('anno-symbols-ready.js');
const base = N.newBuilding({ name: 'Heads', levels: N.stackLevels(1, 3000, () => 'Level 1'), fileName: 'h.ifc', now: new Date('2026-12-17T12:00:00Z') });
const project = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]);
let n = 200; const L = []; const E = (s) => { L.push(`#${++n}=${s};`); return n; };
let guidN = 0; const guid = () => { const a = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$'; let s = ''; let k = ++guidN * 7919 + 13; for (let i = 0; i < 22; i++) { s += a[k % 64]; k = Math.floor(k / 3) + i * 17 + guidN; } return s; };
const q = (s) => "'" + String(s).replace(/'/g, "''") + "'";
const pset = (id, name, props) => { const ps = props.map(([k, ty, v]) => E(`IFCPROPERTYSINGLEVALUE(${q(k)},$,${ty}(${v}),$)`)); const s = E(`IFCPROPERTYSET('${guid()}',#5,${q(name)},$,(${ps.map((i) => '#' + i).join(',')}))`); E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#5,$,$,(#${id}),#${s})`); };
const family = (key, name, recipe, version = 1) => { const g = E(`IFCGROUP('${guid()}',#5,${q(name)},$,$)`); pset(g, 'CadCraft_Family', [['Key', 'IFCLABEL', q(key)], ['Recipe', 'IFCTEXT', q(JSON.stringify(recipe))], ['Version', 'IFCINTEGER', String(version)]]); return g; };
const line = (id, x0, y0, x1, y1) => ({ id, kind: 'line', x0: String(x0), y0: String(y0), x1: String(x1), y1: String(y1) });
const poly = (id, pts, closed, fill = 'none') => ({ id, kind: 'poly', pts: pts.map((p) => p.map(String)), closed, fill });
const circle = (id, cx, cy, r, fill = 'none') => ({ id, kind: 'circle', cx: String(cx), cy: String(cy), r: String(r), fill });
const words = (id, x, y, h, text, rot) => ({ id, kind: 'text', x: String(x), y: String(y), h: String(h), text, ...(rot !== undefined ? { rot: String(rot) } : {}) });
const rec = (key, name, category, parts, params = []) => ({ format: 'cadcraft-family', version: 1, key, name, kind: 'generic', host: 'none', base: '', category, params, solids: [], booleans: [], symbol: { mode: 'symbol', parts } });
const t = (k) => k;
for (const s of READY.READY_SETS[0].symbols) family(s.key, s.nameKey, READY.readyRecipe(s, t));
family('head-a', 'Head A', rec('head-a', 'Head A', 'annotation_head', [circle('ring', 0, 0, 4), words('w', 0, 0, 3, '{Label}'), line('stem', 4, 0, 9, 0), poly('tri', [[9, 1], [12, 0], [9, -1]], true, 'solid')]));
family('head-b', 'Head B', rec('head-b', 'Head B', 'annotation_head', [poly('box', [[0, -3], [6, -3], [6, 3], [0, 3]], true), words('w', 3, 0, 2.5, '{Elevation} {Sheet}/{View} {Nope}', 90)]));
family('tag-a', 'Tag A', rec('tag-a', 'Tag A', 'annotation_tag', [poly('hex', [[-5, 0], [-2.5, 4], [2.5, 4], [5, 0], [2.5, -4], [-2.5, -4]], true), words('m', 0, 1, 3, '{Mark}'), words('s', 0, -2, 2, '{Size} {Info} {Label} {Type} {Width}x{Height} {Other}')]));
family('generic-g', 'Generic', rec('generic-g', 'Generic', 'generic', [circle('c', 0, 0, 3)]));
family('empty-h', 'Empty head', rec('empty-h', 'Empty head', 'annotation_head', []));
const guidL = 'ABCDEFGHIJKLMNOPQRSTUV';
pset(project, 'CadCraft_HeadTypes', [['Data', 'IFCTEXT', q(JSON.stringify({ v: 1, types: [
  { id: 'h1', kind: 'grid', name: 'Round', start: 'head-a', end: 'none', pattern: 'dashed', color: '#AA00BB', gap: 250 },
  { id: 'h2', kind: 'grid', name: 'Gone', start: 'missing', end: 'generic-g', pattern: 'bogus', color: 'red', gap: -4 },
  { id: 'h3', kind: 'level', name: 'Level head', start: 'builtin', end: 'head-b', pattern: 'solid', gap: 'x' },
  { id: 'h4', kind: 'section', name: 'Sec', start: 'empty-h', end: 'tag-a', gap: 20000 },
  { id: 'h5', kind: 'grid', name: '', start: 'none', end: 'none' }, { id: 'h1', kind: 'grid', name: 'Dup' }, { id: 'x9', kind: 'grid', name: 'Bad id' }, { id: 'h6', kind: 'bogus', name: 'Kind' }, { id: 'h7', kind: 'grid', name: 'Odd\u0001name  ', start: 'a b', end: 'ok.key:1' }],
  use: { grid: { A: 'h1', B: 'h2', C: 'h3', D: 'h5', E: 'h7', __proto__: 'h1' }, level: { [guidL]: 'h3', other: 'h1' }, section: { [guidL]: 'h4' } } }))]]);
const vs = (id, v) => ['symbol-' + id, 'IFCTEXT', q(typeof v === 'string' ? v : JSON.stringify(v))];
pset(project, 'CadCraft_ViewSymbols', [vs(10, { view: 'elevation:north', x: 10.123, y: -20.5, rot: -30, family: 'ready-str-one-way' }), vs(2, { view: 'section:' + guidL, x: 1e12, y: 0, rot: 0, family: 'head-a' }),
  vs(3, { view: 'section:' + guidL, x: 5, y: 6, rot: 725, family: 'tag-a' }), vs(4, 'not json'), vs(5, { view: 'plan', x: 1, y: 1, family: 'a' }), vs(1, { view: 'elevation:east', x: '7', y: 8.456, family: 'ready-str-two-way' }),
  ['other', 'IFCTEXT', q('{}')], vs(12345678, { view: 'elevation:west', x: 1, y: 1, family: 'a' }), vs(6, { view: 'elevation:south', x: 1, y: 1, family: 'bad key!' }), vs(7, { view: 'elevation:south', x: 2, y: 3, rot: 'x', family: 'k' })]);
const text = base.replace('ENDSEC;\nEND-ISO-10303-21;', () => L.join('\n') + '\nENDSEC;\nEND-ISO-10303-21;');
fs.mkdirSync(process.argv[2], { recursive: true });
fs.writeFileSync(path.join(process.argv[2], 'fp19f3_heads_model.ifc'), text);
const log = console.log; console.log = () => {}; console.warn = () => {};
const eng = await IfcModel.create(WebIFC, null); await eng.load(new TextEncoder().encode(text)); console.log = log;
const ed = new IfcEditor(WebIFC, eng); const w = new ModelWriter(WebIFC, ed.api, ed.mid);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const out = { families: clean({ symbols: S.symbolFamilies(w), tags: S.tagHeadFamilies(w), heads: H.headFamilies(w) }) };
const keys = [...READY.READY_SETS[0].symbols.map((s) => s.key), 'head-a', 'head-b', 'tag-a', 'generic-g', 'empty-h', 'missing'];
const look = S.symbolLookup(w);
out.lookup = [];
for (const k of keys) for (const wd of [undefined, 'Hello', '', 'a\nb']) out.lookup.push({ key: k, words: wd ?? null, geometry: clean(look(k, wd)) });
out.textOf = keys.map((k) => [k, clean(S.symbolTextOf(w, k))]);
out.data = clean(H.readHeadData(w));
const book = H.headBook(w);
out.book = { types: clean(book.types), use: clean(book.use), grid: ['A', 'B', 'C', 'D', 'E', 'Z', '__proto__'].map((k) => [k, clean(book.grid(k))]), level: [guidL, 'other', 'x'].map((k) => [k, clean(book.level(k))]), section: [guidL, 'x'].map((k) => [k, clean(book.section(k))]) };
out.viewSymbols = { all: clean(S.readViewSymbols(w)), east: clean(S.readViewSymbols(w, 'elevation:east')), none: clean(S.readViewSymbols(w, 'section:nope')) };
// the pure functions, over the geometry of a few families
const G = (k, wd) => look(k, wd);
const pure = { turn: [], scale: [], bounds: [], fill: [], items: [] };
const fields = [{ Mark: 'D12', Type: 'Single  flush', Size: '900 x 2100', Info: 'FD30\n', Label: 'L', Width: 900, Height: undefined, Elevation: '+3.200', Sheet: 'A-101', View: 'Plan' }, {}, null];
for (const k of ['ready-str-deck-tag', 'head-a', 'head-b', 'tag-a', 'ready-str-two-way', 'empty-h']) {
  const g = G(k);
  if (!g) continue;
  for (const d of [0, 30, 90, -45, 180, 270.0005, 725, NaN, '45', null]) pure.turn.push({ key: k, deg: d, out: clean(S.turnGeometry(g, d)) });
  for (const f of [0.5, 2, 0]) pure.scale.push({ key: k, k: f, out: clean(S.scaleGeometry(g, f)) });
  pure.bounds.push({ key: k, out: clean(S.geometryBounds(g)) });
  for (let i = 0; i < fields.length; i++) pure.fill.push({ key: k, f: i, out: clean(S.fillTagFields(g, fields[i])) });
  for (const [centered, color] of [[false, ''], [true, ''], [false, '#ff0000'], [true, '#00aa00']]) for (const dir of [[1, 0], [0, 1], [-0.6, 0.8]]) for (let i = 0; i < fields.length; i++) pure.items.push({ key: k, centered, color, dir, f: i, out: clean(H.headItems(g, [100, -50], dir, fields[i] ?? undefined, { centered, color })) });
}
pure.bounds.push({ key: null, out: clean(S.geometryBounds(null)) }, { key: 'undef', out: clean(S.geometryBounds(undefined)) });
out.pure = clean(pure);
out.tagWords = [[{ mark: 'D1', typeName: 'Door', width: 900, height: 2100 }, 'FD30', 'mm'], [{ mark: 'W1', width: 1200.5 }, '', 'ftin'], [{ width: 36, height: 80 }, undefined, 'in'], [null, 'x', 'm'], [{ mark: 0, typeName: 0, width: '900', height: '2000' }, 'i', 'cm']].map(([o, info, unit]) => ({ o, info: info ?? null, unit, out: clean(S.tagWords(o, info, unit)) }));
out.gap = [[[0, 0], [100, 0], 20], [[0, 0], [100, 0], 0], [[0, 0], [0, 0], 5], [[0, 0], [30, 40], 500], [[0, 0], [30, 40], -1], [[0, 0], [30, 40], NaN]].map(([a, b, g]) => ({ a, b, gap: g, out: clean(H.gapSegments(a, b, g)) }));
out.labels = [['{Label}{Sheet}-{View} {Elevation} {Nope} {label}', { Label: 'A', Sheet: 3, View: null }], ['x{Label', { Label: 'A' }], ['{Label}}', undefined], ['', {}], ['{{Label}}', { Label: 'q' }]].map(([s, f]) => ({ s, f: f ?? null, out: H.fillLabels(s, f) }));
out.gridEnds = [{ bubbles: 'none' }, { bubbles: 'start' }, { bubbles: 'end' }, {}, { bubbles: 'both' }].map((x) => ({ x, out: clean(H.gridEnds(x)) }));
out.ready = clean({ present: [...READY.readyPresent(w)].sort(), recipes: READY.READY_SETS.flatMap((x) => x.symbols).map((sym) => READY.readyRecipe(sym, (k) => 'T:' + k)), sets: READY.READY_SETS.map((x) => [x.key, x.titleKey, x.symbols.map((y) => [y.key, y.nameKey, y.textKey])]) });
out.defaults = HK(H);
function HK(h) { return ['grid', 'level', 'section'].map((k) => clean(h.defaultType(k))); }
fs.writeFileSync(path.join(process.argv[2], 'fp19f3_heads_oracle.json'), JSON.stringify({ generator: 'fp19f3_heads_oracle.mjs', ...out }));
console.log(out.lookup.filter((l) => l.geometry).length, 'geometries', out.pure.items.length, 'item cases', JSON.stringify(out.viewSymbols.all.length));
