// node xref_inplace_oracle.mjs > xref_inplace_oracle.json
// Runs app/xref-inplace.js (CadCraft 0.17.0): linkRefusal, toFileNames, matchFile, ownState, sessionEdits, fileDrawing, missingFrom,
// notKept; linkLayer / linkBlock through the follow hook (Doc.editHooks) and asInFile through keepLinkEdit, on a stand-in document.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const X = await import(A + '/xref-inplace.js');
const { Doc } = await import(A + '/doc.js');
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x instanceof Map ? [...x.entries()] : x instanceof Set ? [...x] : x)));
const clone = (o) => JSON.parse(JSON.stringify(o));
const out = {};
const mkdoc = (o = {}) => {
  const d = { refEdit: null, blockEdit: null, liveHook: null, blocks: new Map(), layers: new Map(), linetypes: new Map(), model: new Map(), layouts: [], undoStack: [], redoStack: [], dirty: false, _ls: { list: [], current: '0' },
    get(id) { return this.model.get(id); }, layerState() { return clone(this._ls); }, setLayerState(s) { this._ls = s; }, defineBlock(b) { this.blocks.set(b.name, b); },
    update(id, e, map) { (map || this.model).set(id, e); }, remove(id, map) { (map || this.model).delete(id); }, change(l, f) { f(); }, squash() {}, markSaved() {}, mark() { return 0; }, ...o };
  return d;
};
// --- linkRefusal
const blkOk = { name: 'Plan', xref: { path: 'a.dxf', loaded: true }, entities: [{ type: 'line' }] };
const refusal = [];
const rc = (name, doc, id = 1) => refusal.push({ name, r: X.linkRefusal(doc, id) });
const base = (blk, e, extra = {}) => mkdoc({ blocks: new Map(blk ? [[blk.name, blk]] : []), model: new Map(e ? [[1, e]] : []), ...extra });
const ins = { id: 1, type: 'insert', block: 'Plan', sx: 1, sy: 1 };
rc('ok', base(blkOk, ins));
rc('already', base(blkOk, ins, { refEdit: {} }));
rc('bedit', base(blkOk, ins, { blockEdit: {} }));
rc('both', base(blkOk, ins, { refEdit: {}, blockEdit: {} }));
rc('missing', base(blkOk, null));
rc('line', base(blkOk, { id: 1, type: 'line' }));
rc('noblock', base(null, ins));
rc('plainblock', base({ name: 'Plan', entities: [{}] }, ins));
rc('nested', base({ ...blkOk, xref: { of: 'Other', loaded: true } }, ins));
rc('ifc', base({ ...blkOk, xref: { loaded: true, ifc: true } }, ins));
rc('unloaded', base({ ...blkOk, xref: { loaded: false } }, ins));
rc('empty', base({ ...blkOk, entities: [] }, ins));
rc('nonuniform', base(blkOk, { ...ins, sx: 2, sy: 1 }));
rc('negscale', base(blkOk, { ...ins, sx: -2, sy: 2 }));
rc('nearuniform', base(blkOk, { ...ins, sx: 1, sy: 1 + 1e-12 }));
rc('strscale', base(blkOk, { ...ins, sx: '2', sy: 2 }));
rc('nullscale', base(blkOk, { ...ins, sx: null, sy: 1 }));
rc('live', base(blkOk, ins, { liveHook: () => {} }));
rc('nanscale', base(blkOk, { ...ins, sx: 'x', sy: 1 }));
out.refusal = refusal;
// --- toFileNames
const tfn = [['Plan', { id: 3, key: 'k', layer: 'Plan|Walls', type: 'line', color: 2 }], ['Plan', { layer: 'Planet|x', block: 'Plan|Door' }], ['Plan', { layer: '', block: 'Plan|' }], ['Plan', { type: 'x' }], ['Plan', { layer: 5, block: 7 }], ['Pl', { layer: 'Pl|Pl|a', block: 'pl|b' }]];
out.toFileNames = tfn.map(([root, e]) => ({ root, e, r: norm(X.toFileNames(root, e)) }));
// --- matchFile / sessionEdits / fileDrawing
const raw = {
  entities: [
    { type: 'line', layer: 'Walls', x1: 0, y1: 0, x2: 10, y2: 0, handle: 'A1' },
    { type: 'circle', layer: '0', cx: 5, cy: 5, r: 2, color: 3 },
    { type: 'insert', block: 'Door', layer: 'Doors', x: 1, y: 1, rot: 0 },
    { type: 'insert', block: 'OVL', layer: '0', x: 0, y: 0 },
    { type: 'line', layer: 'Walls', x1: 0, y1: 0, x2: 10, y2: 0, handle: 'A1' },
    { type: 'text', x: 3, y: 4, s: 'hi', h: 2.5, layer: '', color: null },
  ],
  layers: [{ name: 'WALLS', color: 1 }, { name: 'Doors', color: 2 }],
  blocks: [{ name: 'Door', base: { x: 0, y: 0 }, entities: [{ type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 0 }] }, { name: 'OVL', xref: { overlay: true, path: 'o.dxf' }, entities: [] }],
  linetypes: [{ name: 'CONTINUOUS', pattern: [] }],
  meta: { a: 1 },
};
const orig = [
  { type: 'line', layer: 'Plan|Walls', x1: 0, y1: 0, x2: 10, y2: 0, handle: 'A1' },
  { type: 'circle', layer: '0', cx: 5, cy: 5, r: 2, color: 3 },
  { type: 'insert', block: 'Plan|Door', layer: 'Plan|Doors', x: 1, y: 1, rot: 0 },
  { type: 'line', layer: 'Plan|Walls', x1: 0, y1: 0, x2: 10, y2: 0, handle: 'A1' },
  { type: 'text', x: 3, y: 4, s: 'hi', h: 2.5 },
];
const mk = (blockEntities) => mkdoc({ blocks: new Map([['Plan', { name: 'Plan', xref: { path: 'p' }, entities: blockEntities }]]) });
const matches = [];
const tryMatch = (name, r, ents) => matches.push({ name, raw: r, ents, r: X.matchFile(r, mk(ents), 'Plan') });
tryMatch('all', raw, orig);
tryMatch('reordered', raw, [orig[3], orig[4], orig[0], orig[2], orig[1]]);
tryMatch('fewer', raw, orig.slice(0, 4));
tryMatch('different', raw, [...orig.slice(0, 4), { ...orig[4], s: 'bye' }]);
tryMatch('idignored', raw, orig.map((e, i) => ({ ...e, id: 100 + i, key: 'k' + i })));
tryMatch('empty', { entities: [] }, []);
tryMatch('noentities', {}, []);
tryMatch('colorNull', { entities: [{ type: 'point', layer: '0', x: 1, y: 2, color: null }] }, [{ type: 'point', x: 1, y: 2, layer: 'Plan|0' }]);
tryMatch('numformat', { entities: [{ type: 'point', layer: '0', x: 1.0, y: 2.50, z: 1e21 }] }, [{ type: 'point', y: 2.5, x: 1, layer: '0', z: 1e21 }]);
out.matches = norm(matches);
// own state
const ownDoc = mkdoc({ model: new Map([[1, { id: 1, type: 'line', layer: 'A', x1: 0 }], [2, { id: 2, type: 'line', layer: '', color: undefined }]]), layouts: [{ name: 'L1', paper: { w: 1 }, entities: [{ id: 5, type: 'x' }, { id: 6, type: 'y' }] }],
  layers: new Map([['0', { name: '0', color: 7 }], ['Plan|A', { name: 'Plan|A' }], ['Plan', { name: 'Plan' }], ['Other', { name: 'Other', on: true }]]), blocks: new Map([['Plan', { name: 'Plan', base: { x: 0, y: 0 }, entities: [] }], ['Plan|D', { name: 'Plan|D' }], ['B', { name: 'B', base: { x: 1, y: 2 }, entities: [{ id: 9, type: 'line', layer: 'X' }] }]]) });
out.own = { r: [X.ownState(ownDoc, 'Plan'), X.ownState(ownDoc, 'Plan', new Set([1, 6]))] };
// --- sessionEdits and fileDrawing scenarios
const rot = Math.PI / 6, c = Math.cos(rot), s = Math.sin(rot);
const M = [2 * c, 2 * s, -2 * s, 2 * c, 100, 50];
const scen = (name, items, ids, docLayers, docBlocks, docLts, rawIn = raw, origIn = orig) => {
  const placed = new Map(), refItems = [], idSet = new Set();
  items.forEach((it, i) => {
    const o = origIn[i];
    const pl = { id: 10 + i, ...clone(o) };
    const e = { orig: o, id: 10 + i, placed: pl };
    refItems.push(e); idSet.add(e.id);
    if (it === 'same') placed.set(e.id, pl); else if (it !== 'removed') placed.set(e.id, { id: e.id, ...it });
  });
  const extra = ids.map((e, i) => ({ id: 50 + i, e }));
  for (const x of extra) { idSet.add(x.id); if (x.e) placed.set(x.id, { id: x.id, ...x.e }); }
  const doc = mkdoc({ refEdit: { name: 'Plan', m: M, map: placed, ids: idSet, link: { items: refItems } },
    layers: new Map(Object.entries(docLayers)), blocks: new Map(Object.entries(docBlocks)), linetypes: new Map(Object.entries(docLts)) });
  const edits = X.sessionEdits(doc);
  const doc2 = mk(origIn);
  const match = X.matchFile(rawIn, doc2, 'Plan');
  const fd = match ? X.fileDrawing(rawIn, doc, match) : null;
  return { name, m: M, items: items.map((it, i) => ({ id: 10 + i, orig: origIn[i], now: it })), others: extra.map((x) => ({ id: x.id, now: x.e })), raw: rawIn, match, edits: norm(edits), fd: norm(fd),
    docLayers, docBlocks, docLts };
};
const dl = { 'Plan|Walls': { name: 'Plan|Walls', color: 5, linetype: 'DASHED' }, 'Plan|Doors': { name: 'Plan|Doors', color: 2 }, 'Plan|Hid': { name: 'Plan|Hid', color: 9, linetype: 'CENTER' } };
const dbk = { 'Plan|Door2': { name: 'Plan|Door2', base: { x: 1, y: 1 }, xref: { of: 'Plan' }, attdefs: [{ tag: 'T', layer: 'Plan|Hid' }], entities: [{ type: 'line', layer: 'Plan|Hid', linetype: 'CENTER' }, { type: 'insert', block: 'Plan|Door3', layer: 'Plan|Walls' }] },
  'Plan|Door3': { name: 'Plan|Door3', xref: { of: 'Plan' }, entities: [] }, 'Plan|Foreign': { name: 'Plan|Foreign', xref: { of: 'Else' }, entities: [] } };
const dlt = { DASHED: { name: 'DASHED', pattern: [1, -1] }, CENTER: { name: 'CENTER', pattern: [3, -1, 1, -1] } };
const L = (x1, y1) => ({ type: 'line', layer: 'Plan|Walls', x1, y1, x2: x1 + 5, y2: y1, color: 4 });
const scens = [];
scens.push(scen('untouched', ['same', 'same', 'same', 'same', 'same'], [], dl, dbk, dlt));
scens.push(scen('removed', ['same', 'removed', 'same', 'removed', 'same'], [], dl, dbk, dlt));
scens.push(scen('changed', [L(1, 1), { ...orig[1], cx: 120, cy: 60 }, 'same', 'same', { type: 'text', x: 103, y: 54, s: 'changed', h: 5, layer: '0' }], [], dl, dbk, dlt));
scens.push(scen('added', ['same', 'same', 'same', 'same', 'same'],
  [{ type: 'line', layer: '', x1: 100, y1: 50, x2: 110, y2: 50 }, { type: 'circle', layer: 'Plan|Hid', cx: 100, cy: 50, r: 4, linetype: 'DASHED' }, { type: 'insert', block: 'Plan|Door2', layer: 'Plan|Doors', x: 100, y: 50, rot: 0, sx: 2, sy: 2 }, null, { type: 'point', x: 101, y: 52, layer: 'NEWL' }, { type: 'line', layer: 'plan|walls', x1: 0, y1: 0, x2: 3, y2: 3 }], dl, dbk, dlt));
scens.push(scen('mixed', [L(2, 2), 'removed', 'same', 'same', 'same'], [{ type: 'line', layer: 'Plan|Walls', x1: 100, y1: 50, x2: 110, y2: 50, linetype: 'DASHED' }], dl, dbk, dlt));
scens.push(scen('unknownBlock', ['same', 'same', 'same', 'same', 'same'], [{ type: 'insert', block: 'Plan|Mystery', layer: 'Plan|Doors', x: 100, y: 50 }], dl, dbk, dlt));
scens.push(scen('foreignBlock', ['same', 'same', 'same', 'same', 'same'], [{ type: 'insert', block: 'Plan|Foreign', layer: 'Plan|Doors', x: 100, y: 50 }], dl, dbk, dlt));
scens.push(scen('knownBlock', ['same', 'same', 'same', 'same', 'same'], [{ type: 'insert', block: 'Plan|Door', layer: 'Plan|Doors', x: 100, y: 50 }, { type: 'insert', block: 'Plan|Door', layer: 'Plan|Doors', x: 100, y: 50 }], dl, dbk, dlt));
scens.push(scen('mismatch', ['same', 'same', 'same', 'same', 'same'], [], dl, dbk, dlt, { ...raw, entities: raw.entities.slice(0, 3) }));
out.scenes = scens;
// --- missingFrom / notKept
const meant = { entities: [1, 2, 3], layouts: [{ name: 'L1', entities: [1, 2] }, { name: 'l2', entities: [] }, { name: 'L3', entities: [1] }], blocks: [{ name: '*Model_Space', entities: [1] }, { name: 'B', entities: [1, 2] }, { name: 'X', xref: {}, entities: [] }, { name: 'Y', xref: {}, entities: [1] }, { name: 'Z', entities: [] }, { name: 'q', entities: [1] }], layers: [{ name: 'A' }, { name: 'b' }, { name: '' }, {}, { name: 'C' }] };
const backs = [{}, { entities: [1, 2, 3], layouts: [{ name: 'l1', entities: [1, 2] }, { name: 'L2' }, { name: 'L3', entities: [] }], blocks: [{ name: 'b', entities: [1] }, { name: 'Q', entities: [1, 2] }, { name: 'Z' }], layers: [{ name: 'a' }, { name: 'B' }] }, { entities: [1, 2], layouts: [], blocks: [], layers: [] }, meant];
out.missing = backs.map((b) => ({ back: b, r: X.missingFrom(meant, b) }));
out.missing2 = [X.missingFrom({}, {}), X.missingFrom({ entities: [1] }, { entities: [] }), X.missingFrom({ layers: [{ name: 5 }] }, { layers: [{ name: '5' }] })];
const nk = [{}, { report: {} }, { report: { skipped: { SPLINE: 3, HATCH: 0, LINE: 1, X: -2, Y: '4', Z: 'x' } } }, { report: { olesSkipped: 2, xrecSkipped: 5, skipped: { A: 1 } } }, { report: { olesSkipped: 0, xrecSkipped: '' } }, { report: { olesSkipped: 1.5 } }];
out.notKept = nk.map((r) => ({ raw: r, r: X.notKept(r) }));
// --- follow: linkLayer / linkBlock
const follow = [...Doc.editHooks].pop();
const fcases = [];
const hostLayers = () => [{ name: '0', color: 7 }, { name: 'Walls', color: 3, linetype: 'HIDDEN', lineweight: 50, plot: false }, { name: 'Plan|Doors', color: 5 }, { name: 'PLAN|old', color: 6 }, { name: 'Doors', color: 1 }, { name: 'Ghost', on: false, frozen: true, locked: true }];
const hostBlocks = () => [
  { name: 'Plan', base: { x: 0, y: 0 }, xref: { path: 'p' }, entities: [] },
  { name: 'Door', base: { x: 1, y: 2 }, entities: [{ type: 'line', layer: 'Walls' }, { type: 'line', layer: '0' }, { type: 'insert', block: 'Knob', layer: 'Doors' }, { type: 'text' }], attdefs: [{ tag: 'T', layer: 'Ghost' }, { tag: 'U' }] },
  { name: 'Knob', base: { x: 0, y: 0 }, entities: [{ type: 'circle', layer: 'Brass' }] },
  { name: 'Linked', base: { x: 0, y: 0 }, xref: { path: 'q' }, entities: [{ type: 'line' }] },
  { name: 'Self', base: { x: 0, y: 0 }, entities: [{ type: 'insert', block: 'Self', layer: 'Walls' }] },
  { name: 'Plan|Done', base: { x: 0, y: 0 }, xref: { of: 'Plan' }, entities: [] },
  { name: 'Done', base: { x: 0, y: 0 }, entities: [{ type: 'line', layer: 'Ghost' }] },
];
const L0 = { x1: 1, y1: 2, x2: 4, y2: 6 }, P0 = { x: 3, y: 4 };
const ents = [
  { type: 'line', layer: 'Walls', ...L0 }, { type: 'insert', layer: 'Doors', block: 'Door', ...P0 }, { type: 'insert', layer: '', block: 'Linked', ...P0 }, { type: 'line', layer: 'Plan|Doors', ...L0 }, { type: 'insert', block: 'Self', ...P0 },
  { type: 'insert', layer: 'Ghost', block: 'Done', ...P0 }, { type: 'insert', layer: 'doors', block: 'Missing', ...P0 }, { type: 'line', layer: '0', ...L0 }, { type: 'line', layer: 'Plan|NoSuch', ...L0 }, { type: 'insert', layer: 'Walls', block: 'Plan', ...P0 }, { type: 'insert', layer: 'Brass', block: 'Knob', ...P0 },
];
for (const [name, list] of [['each', ents.map((e) => [e])], ['together', [ents]]]) {
  const model = new Map(); const ids = new Set(); let id = 200;
  const mp = new Map();
  const doc = mkdoc({ _ls: { list: hostLayers(), current: '0' }, blocks: new Map(hostBlocks().map((b) => [b.name, b])), refEdit: { name: 'Plan', m: [1, 0, 0, 1, 0, 0], map: mp, ids, link: { items: [] } } });
  const ops = [];
  for (const group of list) for (const e of group) { const x = { id: ++id, ...e }; mp.set(x.id, x); ids.add(x.id); ops.push({ map: mp, id: x.id }); }
  const before = [...mp.values()].map(clone);
  follow(doc, ops);
  fcases.push({ name, host: { layers: hostLayers(), blocks: hostBlocks() }, ents: before, layers: norm(doc._ls.list), blocks: norm([...doc.blocks.values()]), after: norm([...mp.values()]) });
}
out.follow = fcases;
// --- asInFile through keepLinkEdit
const written = [
  { entities: [{ type: 'line', layer: 'Walls', id: 5 }, { type: 'insert', block: 'Door', layer: '0' }, { type: 'insert', block: 'Linked', layer: 'X' }, { type: 'insert', block: 'OVL' }], blocks: [{ name: 'Door', base: { x: 1, y: 1 }, entities: [{ type: 'line', layer: 'Walls', id: 9 }, { type: 'insert', block: 'Door2' }], attdefs: [{ tag: 'T', layer: 'Walls' }] }, { name: 'Door2', entities: [{ type: 'line' }] }, { name: 'Linked', xref: { path: 'z' }, entities: [] }, { name: 'OVL', xref: { overlay: true }, entities: [] }, { name: 'OVL|X', entities: [] }, { name: 'Plain' }], layers: [{ name: 'Walls' }, { name: 'OVL|Lay' }] },
  { entities: [] },
  { entities: [{ type: 'insert', block: 'Plan2', layer: 'a' }], blocks: [{ name: 'Plan2', base: null, entities: [{ type: 'insert', block: 'Plan2' }], attdefs: [] }] },
];
const asin = [];
for (const w of written) {
  const doc = mkdoc({ blocks: new Map([['Plan', { name: 'Plan', base: { x: 7, y: 8 }, xref: { path: 'p' }, entities: [{ type: 'old' }] }], ['Door', { name: 'Door', entities: [] }], ['Plan|Door', { name: 'Plan|Door', xref: { of: 'Plan' }, entities: [{ type: 'stale' }] }]]),
    _ls: { list: [], current: '0' }, refEdit: { name: 'Plan', m: [1, 0, 0, 1, 0, 0], map: new Map(), ids: new Set(), mark: 0, link: { items: [], wasDirty: true, own: '', current: '0' } } });
  X.keepLinkEdit(doc, { wall: 'w', written: w });
  asin.push({ written: w, before: [{ name: 'Plan', base: { x: 7, y: 8 }, xref: { path: 'p' }, entities: [{ type: 'old' }] }, { name: 'Door', entities: [] }, { name: 'Plan|Door', xref: { of: 'Plan' }, entities: [{ type: 'stale' }] }], after: norm([...doc.blocks.values()]) });
}
out.asInFile = asin;
process.stdout.write(JSON.stringify(out));
