// Oracle for bomzones_cad.rs bom_hook (bomzones-cad.js, CadCraft 0.17.0):
//   node bomzones_hook_oracle.mjs <0.17.0 app dir> > data/bomzones_hook_oracle.json
// Here the edit hook IS installed (installBomHook): edits to the drawing redraw the tables, move names and renumber copies by themselves.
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

C.installBomHook(Doc);
const viewAll = () => C.bomScan(doc).tables.map((x) => { const v = C.tableView(doc, x.id); return { id: x.id, table: v.table, result: v.result, zone: v.zone ? { id: v.zone.id, name: v.zone.name } : null, lost: v.lost, csv: C.tableCsv(doc, x.id) }; });
const step = (op, args, f) => { let r; try { r = f(); } catch (e) { r = { error: String(e.message) }; } out.steps.push({ op, args: fix(args), r: fix(r ?? null), snap: fix(snap()), view: fix(viewAll()) }); return r; };
const sq = (x0, y0, x1, y1) => [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }];
const find = (id) => { for (const m of [doc.model, ...doc.layouts.map((l) => l.entities)]) if (m.has(id)) return m; return null; };
// edits: add { e }, update { id, patch }, remove { id }, copy { id, dx, dy }
const edit = (ops) => step('edit', ops, () => { doc.change('E', () => {
  for (const o of ops) {
    if (o.add) doc.add(o.add);
    else if (o.update) { const m = find(o.update); doc.update(o.update, { ...m.get(o.update), ...o.patch }, m); }
    else if (o.remove) doc.remove(o.remove, find(o.remove));
    else if (o.copy) { const m = find(o.copy), e = { ...m.get(o.copy) }; delete e.id; if (e.pts) e.pts = e.pts.map((p) => ({ ...p, x: p.x + o.dx, y: p.y + o.dy })); else { e.x += o.dx; e.y += o.dy; } doc.add(e, m); }
  }
}); return 1; });
const zones = () => C.bomScan(doc).zones, tabs = () => C.bomScan(doc).tables, labs = () => C.bomScan(doc).labels;
step('addZone', { name: 'Rooms' }, () => C.addZone(doc, sq(0, 0, 5, 5), 'Rooms'));
step('addTable', {}, () => C.addTable(doc, { zone: 'Z1', at: { x: 50, y: 50 } }));
step('addTable', {}, () => C.addTable(doc, { zone: '', at: { x: 50, y: -50 } }));
edit([{ add: ins('Door', 2.5, 2.5, 'A-DOOR', { W: '900' }) }]);
edit([{ add: ins('Door', 25, 25, 'A-DOOR', { W: '900' }) }]);
const z1 = zones()[0].ent.id, l1 = labs()[0].ent.id, t1 = tabs()[0].ent.id;
edit([{ update: l1, patch: { s: ' Lounge ' } }]);
edit([{ update: l1, patch: { s: '   ' } }]);
edit([{ update: z1, patch: { pts: sq(0, 0, 8, 8) } }]);
edit([{ update: z1, patch: { pts: sq(10, 10, 20, 20) } }]);
edit([{ update: l1, patch: { x: 99, y: 99 } }]);
edit([{ copy: z1, dx: 40, dy: 0 }]);
edit([{ copy: t1, dx: 0, dy: -30 }]);
edit([{ copy: z1, dx: 0, dy: 40 }, { copy: l1, dx: 0, dy: 40 }]);
edit([{ copy: t1, dx: 100, dy: 0 }, { copy: z1, dx: 100, dy: 0 }]);
step('setTable', {}, () => C.setTable(doc, 'T2', { frozen: true, objects: true }));
edit([{ add: ins('Window', 11, 11, 'A-GLAZ', { W: '5' }) }, { add: { type: 'line', x1: 0, y1: 0, x2: 3, y2: 3, layer: 'A-WALL' } }]);
step('updateTables', {}, () => C.updateTables(doc));
edit([{ remove: t1 }]);
edit([{ remove: tabs()[tabs().length - 1].ent.id }]);
edit([{ remove: zones()[0].ent.id }]);
edit([{ remove: zones()[0].ent.id }, { remove: zones()[1].ent.id }]);
edit([{ update: tabs()[0].ent.id, patch: { block: 'Door' } }]);
console.log(JSON.stringify(out));
