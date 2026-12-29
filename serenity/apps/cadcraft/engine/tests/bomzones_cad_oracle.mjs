// Oracle for bomzones_cad.rs (bomzones-cad.js, CadCraft 0.17.0):
//   node bomzones_cad_oracle.mjs <0.17.0 app dir> > data/bomzones_cad_oracle.json
// The edit hook (installBomHook) is not installed: every call here redraws what it names itself.
import path from 'node:path';
const APP = process.argv[2];
const { Doc } = await import(path.join(APP, 'doc.js'));
const C = await import(path.join(APP, 'bomzones-cad.js'));
const { t, init } = await import(path.join(APP, 'i18n.js'));
import fs from 'node:fs';
init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const ins = (block, x, y, layer = '0', attrs) => ({ type: 'insert', block, x, y, sx: 1, sy: 1, rot: 0, layer, ...(attrs ? { attrs } : {}) });
const ents = [
  ins('Door', 1, 1, 'A-DOOR', { W: '900' }), ins('Door', 2, 2, 'A-DOOR', { W: '900' }), ins('Door', 3, 3, 'A-DOOR', { W: '1000' }), ins('Window', 4, 4, 'A-GLAZ', { W: '1200', T: 'x' }), ins('Window', 30, 30, 'A-GLAZ'),
  ins('Door', 6, 1), ins('*U1', 1, 1), ins('Door', 1e3, 1e3),
  { type: 'line', x1: 0, y1: 0, x2: 10, y2: 0, layer: 'A-WALL' }, { type: 'circle', cx: 5, cy: 5, r: 2, layer: 'A-WALL' },
  { type: 'poly', closed: true, pts: [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 3 }, { x: 0, y: 3 }], layer: 'A-AREA' }, { type: 'text', x: 1, y: 1, h: 2, s: 'note', layer: '0' },
  { type: 'arc', cx: 0, cy: 0, r: 3, a0: 0, a1: 1.5, layer: 'A-WALL' },
];
const blocks = [{ name: 'Door', base: { x: 0, y: 0 }, entities: [{ type: 'line', x1: 0, y1: 0, x2: 1, y2: 0 }], attdefs: [{ tag: 'W', prompt: 'w', def: '800', x: 0, y: 0, h: 1 }] }, { name: 'Window', base: { x: 0, y: 0 }, entities: [{ type: 'line', x1: 0, y1: 0, x2: 1, y2: 0 }], attdefs: [{ tag: 'W', def: '1' }, { tag: 'T', def: 'y' }] }, { name: '*U1', base: { x: 0, y: 0 }, entities: [] }];
const doc = new Doc();
doc.load({ entities: ents, blocks, layouts: [{ name: 'S1', paper: { w: 420, h: 297, unit: 'mm' }, entities: [ins('Door', 5, 5, '0', { W: '1' })] }], meta: { units: 'mm', lunits: 2, luprec: 3 } });
const KEYS = ['id', 'type', 'layer', 'x', 'y', 'h', 's', 'ha', 'va', 'rot', 'block', 'sx', 'sy', 'xd', 'closed', 'pts', 'x1', 'y1', 'x2', 'y2', 'attrs'];
const pick = (e) => Object.fromEntries(KEYS.filter((k) => e[k] !== undefined && e[k] !== null).map((k) => [k, e[k]]));
const snap = () => ({ model: [...doc.model.values()].map(pick), layout: [...doc.layouts[0].entities.values()].map(pick), blocks: [...doc.blocks.entries()].filter(([n]) => n.startsWith('CC-BOM-')).map(([n, b]) => ({ n, base: b.base, ents: b.entities.map(pick) })), layers: [...doc.layers.keys()], undo: doc.undoStack?.length ?? null });
const out = { ents, blocks, lang: {}, steps: [] };
for (const k of ['item', 'qty', 'name', 'layer', 'length', 'area', 'remarks']) out.lang['bom.col.' + k] = t('bom.col.' + k);
for (const k of ['bom.total', 'bom.varies', 'bom.objects', 'bom.title.zone', 'bom.title.all', 'bom.zone.stem', 'bom.lost']) out.lang[k] = t(k);
let zid = {};
const step = (op, args, f) => { let r; try { r = f(); } catch (e) { r = { error: String(e.message) }; } out.steps.push({ op, args: fix(args), r: fix(r ?? null), snap: fix(snap()), view: fix(viewAll()) }); return r; };
const viewAll = () => C.bomScan(doc).tables.map((x) => { const v = C.tableView(doc, x.id); return { id: x.id, table: v.table, result: v.result, zone: v.zone ? { id: v.zone.id, name: v.zone.name } : null, lost: v.lost, zones: v.zones, csv: C.tableCsv(doc, x.id) }; });
const sq = (x0, y0, x1, y1) => [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }];
step('addZone', { pts: sq(0, 0, 5, 5), name: '  Rooms\n1 ' }, () => C.addZone(doc, sq(0, 0, 5, 5), '  Rooms\n1 '));
step('addZone', { pts: sq(0, 0, 12, 12), name: '', h: 4 }, () => C.addZone(doc, sq(0, 0, 12, 12), '', { h: 4 }));
step('addZone', { pts: [{ x: 0, y: 0 }], name: 'bad' }, () => C.addZone(doc, [{ x: 0, y: 0 }], 'bad'));
step('addZone', { pts: [{ x: 0, y: 0, b: 0.5 }, { x: 8, y: 0, b: 'x' }], name: 'Lens' }, () => C.addZone(doc, [{ x: 0, y: 0, b: 0.5 }, { x: 8, y: 0 }], 'Lens'));
step('addTable', { zone: 'Z1', at: { x: 50, y: 50 } }, () => C.addTable(doc, { zone: 'Z1', at: { x: 50, y: 50 } }));
step('addTable', { zone: '', at: { x: 50, y: -50 }, h: 3 }, () => C.addTable(doc, { zone: '', at: { x: 50, y: -50 }, h: 3 }));
step('addTable', { zone: 'nope', at: { x: 0, y: -80 } }, () => C.addTable(doc, { zone: 'nope', at: { x: 0, y: -80 } }));
step('renameZone', { id: 'Z1', name: 'Main' }, () => C.renameZone(doc, 'Z1', 'Main'));
step('renameZone', { id: 'Z1', name: 'Main' }, () => C.renameZone(doc, 'Z1', 'Main'));
step('renameZone', { id: 'Z9', name: 'x' }, () => C.renameZone(doc, 'Z9', 'x'));
step('renameZone', { id: 'Z1', name: ' ' }, () => C.renameZone(doc, 'Z1', ' '));
step('setTable', { id: 'T1', patch: { objects: true, totals: true, group: 'name', title: 'Mine' } }, () => C.setTable(doc, 'T1', { objects: true, totals: true, group: 'name', title: 'Mine' }));
step('setTable', { id: 'T2', patch: { objects: true, columns: [{ key: 'item', on: true }, { key: 'name', on: true }, { key: 'length', on: true }, { key: 'area', on: true }, { key: 'attr:W', on: true }], sort: { key: 'name', dir: -1 }, totals: true } }, () => C.setTable(doc, 'T2', { objects: true, columns: [{ key: 'item', on: true }, { key: 'name', on: true }, { key: 'length', on: true }, { key: 'area', on: true }, { key: 'attr:W', on: true }], sort: { key: 'name', dir: -1 }, totals: true }));
step('setTable', { id: 'T9', patch: {} }, () => C.setTable(doc, 'T9', {}));
step('setTable', { id: 'T3', patch: { zone: 'Z2', frozen: true } }, () => C.setTable(doc, 'T3', { zone: 'Z2', frozen: true }));
step('renumberTable', { id: 'T2' }, () => C.renumberTable(doc, 'T2'));
step('renumberTable', { id: 'T9' }, () => C.renumberTable(doc, 'T9'));
step('edit', { add: ins('Door', 2.5, 2.5, 'A-DOOR', { W: '900' }) }, () => { doc.change('E', () => { doc.add(ins('Door', 2.5, 2.5, 'A-DOOR', { W: '900' })); }); return 1; });
step('updateTables', {}, () => C.updateTables(doc));
step('updateTables', { ids: ['T3'] }, () => C.updateTables(doc, ['T3']));
step('updateTables', {}, () => C.updateTables(doc));
step('edit', { remove: 'zone Z2' }, () => { doc.change('E', () => { const z = C.bomScan(doc).zones.find((x) => x.id === 'Z2'); doc.remove(z.ent.id, z.map); }); return 1; });
step('updateTables', {}, () => C.updateTables(doc));
step('setTable', { id: 'T1', patch: { zone: 'Z2' } }, () => C.setTable(doc, 'T1', { zone: 'Z2' }));
step('renumberTable', { id: 'T1' }, () => C.renumberTable(doc, 'T1'));
console.log(JSON.stringify(out));
