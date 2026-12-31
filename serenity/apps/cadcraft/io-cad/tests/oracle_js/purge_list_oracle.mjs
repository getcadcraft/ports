// Oracle for purge_list.rs (purge-list.js, CadCraft 0.17.0):
//   node tests/oracle_js/purge_list_oracle.mjs <0.17.0 app dir> > tests/data/purge_list_oracle.json
// One drawing with things nothing uses (and things only an unused block uses) of every kind; unused() with and without sizes, then purge()
// of everything, of picks (one used, one unknown), and nested. After each call the names left in each table and the undo steps are written.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const I = await imp('i18n.js');
I.init({ locale: 'en', strings: {} });
const { Doc } = await imp('doc.js');
const P = await imp('purge-list.js');
const M = await imp('materials.js');
const line = (layer, extra = {}) => ({ type: 'line', layer, x1: 0, y1: 0, x2: 5, y2: 5, ...extra });
const mk = () => {
  const doc = new Doc();
  doc.load({
    layers: [{ name: '0', color: 7 }, { name: 'Used', color: 1 }, { name: 'Unused1', color: 2 }, { name: 'Unused10', color: 3 }, { name: 'Unused2', color: 3 }, { name: 'OnlyInBlock', color: 4 }, { name: 'Frz', color: 5 }, { name: 'LovLayer', color: 6 },
      { name: 'Defpoints', color: 7 }, { name: 'Link|Wall', color: 1 }, { name: 'Cur', color: 2 }, { name: 'ByKind', color: 2 }, { name: 'MatL', color: 2, mat: 'Brick' }, { name: 'LtLayer', color: 2, linetype: 'LTONLAYER' }],
    entities: [line('Used'), line('0', { frz: ['Frz'], lov: { LovLayer: { lt: 'LOVLT' } } }), { type: 'text', layer: '0', x: 0, y: 0, h: 2, s: 'hi', style: 'UsedFont' },
      { type: 'insert', layer: '0', name: 'UsedBlock', x: 0, y: 0, sx: 1, sy: 1, rot: 0 }, line('0', { lt: 'DASHED' }), { type: 'insert', layer: '0', name: 'LinkBlk', x: 0, y: 0, sx: 1, sy: 1, rot: 0 }, line('Used', { mat: 'Oak' })],
    blocks: [
      { name: 'UsedBlock', base: { x: 0, y: 0 }, entities: [line('0')] },
      { name: 'Outer', base: { x: 0, y: 0 }, entities: [line('OnlyInBlock', { lt: 'BLKLT' }), { type: 'insert', layer: '0', name: 'Inner', x: 0, y: 0, sx: 1, sy: 1, rot: 0 }, { type: 'text', layer: '0', x: 0, y: 0, h: 2, s: 'hi', style: 'BlockFont' }] },
      { name: 'Inner', base: { x: 0, y: 0 }, entities: [line('0')] },
      { name: 'Lonely', base: { x: 0, y: 0 }, entities: [line('0')] },
      { name: 'Self', base: { x: 0, y: 0 }, entities: [{ type: 'insert', layer: '0', name: 'Self', x: 0, y: 0, sx: 1, sy: 1, rot: 0 }] },
      { name: 'CADCRAFT_X', base: { x: 0, y: 0 }, entities: [line('0')] },
      { name: '*Model_Space2', base: { x: 0, y: 0 }, entities: [] },
      { name: 'LinkBlk', base: { x: 0, y: 0 }, entities: [line('Link|Wall')], xref: { path: 'x.dxf' } },
      { name: 'b10', base: { x: 0, y: 0 }, entities: [] }, { name: 'b2', base: { x: 0, y: 0 }, entities: [] }, { name: 'B1', base: { x: 0, y: 0 }, entities: [] },
    ],
  });
  doc.current.layer = 'Cur'; doc.current.textStyle = 'CurFont'; doc.current.dimstyle = 'CurDim'; doc.current.linetype = 'CURLT'; doc.current.dim = { tstyle: 'DimFont', blk1: 'Inner2' };
  doc.change('S', () => {
    for (const n of ['Standard', 'UsedFont', 'BlockFont', 'CurFont', 'DimFont', 'UnusedFont', 'UnusedFont2', 'Font10', 'Font9']) doc.setStyle('textStyles', n, { font: 'arial', h: 0, wf: 1, obl: 0 });
    for (const n of ['Standard', 'CurDim', 'UnusedDim', 'KeptDim']) doc.setStyle('dimStyles', n, { txsty: n === 'KeptDim' ? 'DimFont' : undefined, lt: undefined });
    for (const n of ['DASHED', 'CURLT', 'LOVLT', 'BLKLT', 'LTONLAYER', 'UNUSEDLT', 'CONTINUOUS', 'UnusedLt2']) doc.setStyle('linetypes', n, { name: n, description: n.toLowerCase(), pattern: [5, -2] });
    doc.setMeta({ mleaderStyles: { cur: 'Mine', std: { content: 'text', tstyle: 'UnusedFont2' }, list: { Standard: {}, Mine: { tstyle: 'Font10' }, Unused: {}, Gone: { block: 'Lonely' } } }, tableStyles: [{ name: 'Standard' }, { name: 'TS1', textStyle: 'Font9' }, { name: 'TS2' }], tableStyle: 'TS1', kindLayers: { dim: 'ByKind', x: { y: 'Deep' } } });
    doc.setMeta({ materials: { list: M.cleanList([{ name: 'Brick' }, { name: 'Oak' }, { name: 'Free' }, { name: 'Free2' }]) } });
  });
  doc.undoStack.length = 0;
  return doc;
};
const names = (doc) => ({
  block: [...doc.blocks.keys()], layer: [...doc.layers.keys()], linetype: [...doc.linetypes.keys()], textStyle: [...doc.textStyles.keys()], dimStyle: [...doc.dimStyles.keys()],
  mleaderStyle: Object.keys(doc.meta.mleaderStyles?.list || {}), tableStyle: (doc.meta.tableStyles || []).map((s) => s.name), material: (doc.meta.materials?.list || []).map((m) => m.name),
  cur: doc.current.layer, steps: doc.undoStack.length,
});
const out = { unused: [], purge: [] };
for (const opt of [{ sizes: false }, { sizes: true }]) { const doc = mk(); out.unused.push({ opt, result: P.unused(doc, opt) }); }
const picks = [{ kind: 'layer', name: 'Unused1' }, { kind: 'layer', name: 'Used' }, { kind: 'block', name: 'Lonely' }, { kind: 'block', name: 'Nope' }, { kind: 'textStyle', name: 'UnusedFont' }, { kind: 'material', name: 'Free' }, { kind: 'dimStyle', name: 'Standard' }];
for (const [name, p, opt] of [['all', null, {}], ['all_nested', null, { nested: true }], ['picks', picks, {}], ['picks_nested', picks, { nested: true }], ['none', [], {}], ['block_only', [{ kind: 'block', name: 'Outer' }], {}], ['block_only_nested', [{ kind: 'block', name: 'Outer' }], { nested: true }]]) {
  const doc = mk();
  const r = P.purge(doc, p, opt);
  out.purge.push({ name, picks: p, opt, result: r, after: names(doc), unusedAfter: P.unused(doc, { sizes: false }).map((u) => [u.kind, u.items.map((i) => i.name)]) });
}
console.log(JSON.stringify(out, (k, v) => (v === undefined ? null : v)));
