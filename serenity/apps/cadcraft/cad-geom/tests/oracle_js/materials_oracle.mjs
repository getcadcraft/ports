// Oracle for materials.rs (materials.js, CadCraft 0.17.0):
//   node tests/oracle_js/materials_oracle.mjs <0.17.0 app dir> > tests/data/materials_oracle.json
// Pure functions on hostile records and names, then scripts of table edits on one drawing (layers, objects, sheets and block definitions
// that name materials); after each call the table, every object's and layer's `mat` and the blocks' are written out.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const M = await imp('materials.js');
const { Doc } = await imp('doc.js');
const out = { pure: {}, scripts: [] };
const big = 'x'.repeat(300);
const maps = [null, 5, {}, { pic: '' }, { pic: 'a.png' }, { pic: 'a.png', w: 0, h: 1e15, turn: 9999, ox: -5e12, oy: 'x' }, { pic: big + big + big + big + big }, { pic: 'p', w: 'x', h: NaN }];
out.pure.cleanMap = maps.map((m) => M.cleanMap(m));
const mats = [null, 5, 'x', {}, { name: '' }, { name: 'ByLayer' }, { name: ' global ' }, { name: 'ok' }, { name: 5 }, { name: big }, { name: 'a', color: '#ABCDEF' }, { name: 'a', color: 'red' }, { name: 'a', color: '#abcdeg' },
  { name: 'a', shine: 2, tr: -1 }, { name: 'a', shine: 'x', tr: NaN }, { name: 'a', note: big + big + big + big }, { name: 'a', note: 0 }, { name: 'a', map: { pic: 'q.png' } },
  { name: 'a', extra: [[10, 'x'], [1100, 'y'], [0, 'z'], [5, 3.5], [6, true], 'q', [7, 'long' + big], [1.5, 'a'], [3]] }, { name: 'a', extra: [[10, 'x']] }, { name: 'a', extra: 'no' }, { name: 'a', extra: Array.from({ length: 600 }, (_, i) => [i + 1, 'v']) },
  { name: undefined }, { name: null }, { name: 'x'.repeat(255) }, { name: 'é'.repeat(300) }];
out.pure.cleanMaterial = mats.map((m) => M.cleanMaterial(m));
out.pure.cleanList = [[null, 'x', [], [{ name: 'A' }, { name: 'a' }, { name: 'B' }, null, { name: 'ByBlock' }]], [Array.from({ length: 1100 }, (_, i) => ({ name: 'm' + i }))].map((l) => l)].flat().map((l) => { const r = M.cleanList(l); return Array.isArray(r) && r.length > 50 ? { count: r.length, first: r[0], last: r.at(-1) } : r; });
const names = ['Steel', ' Steel', 'Steel ', '', 'a'.repeat(255), 'a'.repeat(256), 'a<b', 'a/b', 'a\\b', 'a"b', 'a:b', 'a;b', 'a?b', 'a*b', 'a|b', 'a,b', 'a=b', 'a`b', 'a\u0001b', 'ByLayer', 'BYBLOCK', ' global', 'Global', 'ok name', 5, null, undefined, 'é', '\u00a0x'];
out.pure.validName = names.map((n) => M.validName(n));
out.pure.reserved = ['ByLayer', ' bylayer ', 'global', 'GLOBAL', 'byblock', 'x', ''].map((n) => M.reserved(n));
out.pure.baseName = ['a/b/c.png', 'a\\b\\c.png', 'c.png', '', null, undefined, 'a/b\\c', '/'].map((n) => M.baseName(n));
out.pure.freeName = (() => {
  const doc = new Doc(); doc.load({ layers: [], entities: [] });
  doc.meta.materials = { list: [{ name: 'Steel' }, { name: 'Steel 2' }, { name: 'Material' }].map((r) => M.cleanMaterial(r)) };
  return [['Steel'], ['steel'], ['Wood'], [''], [null], [undefined], ['x'.repeat(300)], [5]].map(([s]) => M.freeName(doc, s)).concat([M.freeName(doc, 'a', (n) => n !== 'a 7')]);
})();
const mk = () => {
  const doc = new Doc();
  doc.load({
    layers: [{ name: '0', color: 7 }, { name: 'Walls', color: 1, mat: 'Brick' }, { name: 'Glass', color: 2, mat: 'GLASS' }, { name: 'Plain', color: 3 }],
    entities: [
      { id: 1, type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'brick' }, { id: 2, type: 'line', layer: 'Walls', x1: 0, y1: 0, x2: 1, y2: 1 },
      { id: 3, type: 'line', layer: 'Walls', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'ByLayer' }, { id: 4, type: 'line', layer: 'Plain', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'ByBlock' },
      { id: 5, type: 'line', layer: 'Plain', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'Global' }, { id: 6, type: 'line', layer: 'Plain', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'Oak' },
      { id: 7, type: 'line', layer: 'Plain', x1: 0, y1: 0, x2: 1, y2: 1, mat: '' }, { id: 8, type: 'line', layer: 'Glass', x1: 0, y1: 0, x2: 1, y2: 1, mat: 5 },
      { id: 9, type: 'line', layer: 'Plain', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'Steel' }],
    blocks: [{ name: 'B1', base: { x: 0, y: 0 }, entities: [{ type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1, mat: 'BRICK' }, { type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1 }] }, { name: 'B2', base: { x: 0, y: 0 }, entities: [{ type: 'line', layer: '0', x1: 0, y1: 0, x2: 2, y2: 2, mat: 'Oak' }] }],
  });
  doc.meta.materials = { list: M.cleanList([{ name: 'Brick', color: '#aa0000' }, { name: 'Glass', tr: 0.5 }, { name: 'Steel', shine: 0.9 }, { name: 'Unused' }, { name: 'Oak' }, { name: 'Used3', map: { pic: 'p.png' } }]) };
  doc.undoStack.length = 0;
  return doc;
};
const snap = (doc) => ({
  list: doc.meta.materials ?? null,
  ents: doc.all().map((e) => [e.id, e.mat ?? null]),
  layers: [...doc.layers.values()].map((l) => [l.name, l.mat ?? null]),
  blocks: [...doc.blocks.values()].map((b) => [b.name, b.entities.map((e) => e.mat ?? null)]),
  steps: doc.undoStack.length,
});
const scripts = [
  [['add', {}], ['add', { name: 'Brick' }], ['add', { name: 'New', color: '#00FF00' }], ['add', { name: 'ByLayer' }], ['add', { name: 'Steel', shine: 0.4 }], ['add', 'x']],
  [['edit', 'brick', { color: '#112233', tr: 0.25 }], ['edit', 'nope', {}], ['edit', 'BRICK', { name: 'Other', shine: 3 }], ['edit', 'Glass', { map: { pic: 'g.png', w: 5 } }]],
  [['copy', 'Brick'], ['copy', 'brick'], ['copy', 'nope'], ['copy', 'Used3']],
  [['rename', 'Brick', 'Masonry'], ['rename', 'Brick', 'Glass'], ['rename', 'Brick', 'BRICK'], ['rename', 'Brick', 'bad:name'], ['rename', 'nope', 'X'], ['rename', 'Steel', 'ByLayer'], ['rename', 'Oak', ' Oak2']],
  [['remove', 'Brick'], ['remove', 'oak'], ['remove', 'nope'], ['remove', 'Unused']],
  [['used', 'Brick'], ['used', 'Glass'], ['used', 'Steel'], ['used', 'Oak'], ['used', 'Unused'], ['used', 'Used3'], ['used', 'nope'], ['unused']],
  [['effective', 1], ['effective', 2], ['effective', 3], ['effective', 4, 'BLOCKMAT'], ['effective', 5], ['effective', 6], ['effective', 7], ['effective', 8], ['effective', 9], ['effective', 99]],
  [['withUsedNames'], ['fileRecord'], ['payload'], ['texturePictures']],
];
for (const calls of scripts) {
  const doc = mk();
  const rows = [];
  for (const c of calls) {
    const [op, ...a] = c;
    let r;
    if (op === 'add') doc.change('A', () => { r = M.addMaterial(doc, a[0]); });
    else if (op === 'edit') doc.change('E', () => { r = M.editMaterial(doc, a[0], a[1]); });
    else if (op === 'copy') doc.change('C', () => { r = M.copyMaterial(doc, a[0]); });
    else if (op === 'rename') doc.change('R', () => { r = M.renameMaterial(doc, a[0], a[1]); });
    else if (op === 'remove') doc.change('D', () => { r = M.removeMaterial(doc, a[0]); });
    else if (op === 'used') { r = M.usedBy(doc, a[0]); r = { ...r, count: M.useCount(r) }; }
    else if (op === 'unused') r = M.unused(doc);
    else if (op === 'effective') r = M.effective(doc, doc.get(a[0]), a[1] ?? null);
    else if (op === 'withUsedNames') r = M.withUsedNames(doc);
    else if (op === 'fileRecord') r = M.fileRecord(doc);
    else if (op === 'payload') {
      r = M.materialsPayload(doc);
      const back = M.materialsFromPayload(r.map((cc) => ({ cc })));
      const shuffled = M.materialsFromPayload([...r].reverse().map((cc) => ({ cc })));
      r = { payload: r, back, shuffled, junk: M.materialsFromPayload([{ cc: ['x'] }, null, {}]), none: M.materialsFromPayload(null), bad: M.materialsFromPayload([{ cc: ['CCMTL:1:{nope'] }]), notObj: M.materialsFromPayload([{ cc: ['CCMTL:1:5'] }]), eight: M.materialsFromPayload([{ cc: ['CCMTL:12345678:{}'] }]) };
    } else if (op === 'texturePictures') r = M.texturePictures(doc);
    rows.push({ call: c, result: r === undefined ? null : r, ...snap(doc) });
  }
  out.scripts.push(rows);
}
// materialsOnLoad
out.onLoad = [];
for (const got of [null, { list: [{ name: 'Brick', color: '#000001' }, { name: 'Z' }], layers: { Plain: 'Z', Walls: 'ByLayer', Nope: 'Q', Glass: 5 } }, { list: 'x' }, { layers: { Plain: 'Oak' } }]) {
  const doc = mk(); M.materialsOnLoad(doc, got); out.onLoad.push({ got, ...snap(doc) });
}
{ const doc = new Doc(); doc.load({ layers: [], entities: [] }); M.materialsOnLoad(doc, null); out.onLoad.push({ got: 'empty', ...snap(doc) }); }
out.solid = {
  name: [M.solidMaterialName({ userText: [{ key: 'a', value: 'b' }, { key: M.SOLID_KEY, value: 'Steel' }] }), M.solidMaterialName({ userText: [] }), M.solidMaterialName({}), M.solidMaterialName(null)],
};
{
  const doc = mk();
  out.solid.eff = [[{ userText: [{ key: M.SOLID_KEY, value: 'Steel' }] }], [{ userText: [{ key: M.SOLID_KEY, value: 'ByLayer' }], tag: 'Walls' }], [{ tag: 'Walls' }], [{ tag: 'Plain' }], [{ tag: 'nope' }], [{}], [{ userText: [{ key: M.SOLID_KEY, value: 'nope' }] }]].map(([i]) => M.effectiveSolid(doc, i));
}
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v === undefined ? null : v)));
