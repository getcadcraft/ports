// CC_APP=<the 0.17.0 app/ folder> node groups_oracle.mjs > groups_oracle.json
// Runs app/groups.js over scripted scenarios (make, ungroup, add, remove, setGroupInfo, rename, copies, pick style, expand) and
// over the file functions (fileGroupFromDxf, applyFileGroups, groupTagger, groupObjects).
const A = process.env.CC_APP || 'app';
const G = await import(A + '/groups.js');
const { Doc } = await import(A + '/doc.js');
const ln = (x, o = {}) => ({ type: 'line', layer: '0', x1: x, y1: 0, x2: x + 1, y2: 1, ...o });
const scenarios = {
  basic: { ents: [ln(0), ln(1), ln(2), ln(3), ln(4)], steps: [
    { op: 'make', name: 'Wall', ids: [1, 2, 3], desc: 'the wall', selectable: true },
    { op: 'make', name: 'Door', ids: [3, 4], desc: '', selectable: false },
    { op: 'expand', ids: [1] }, { op: 'expand', ids: [4] }, { op: 'expand', ids: [3] },
    { op: 'style', n: 0 }, { op: 'expand', ids: [1] }, { op: 'style', n: 1 },
    { op: 'add', name: 'Wall', ids: [4, 5, 1] },
    { op: 'remove', name: 'Wall', ids: [1, 5] },
    { op: 'info', name: 'Door', rename: 'Gate', desc: 'a gate', selectable: true },
    { op: 'rename', name: 'Wall', to: 'Wall2' },
    { op: 'ungroup', name: 'Gate' },
    { op: 'ungroup', name: 'Nope' },
    { op: 'make', name: 'X', ids: [99, 2], desc: 'x'.repeat(300), selectable: true },
  ] },
  copies: { ents: [ln(0), ln(1), ln(2), ln(3)], steps: [
    { op: 'make', name: 'A', ids: [1, 2], desc: '', selectable: true },
    { op: 'make', name: '*A1', ids: [3, 4], desc: 'unnamed', selectable: true },
    { op: 'copy', ids: [1, 2], times: 1 },
    { op: 'copy', ids: [1, 2], times: 2 },
    { op: 'copy', ids: [1], times: 1 },
    { op: 'copy', ids: [3, 4], times: 1 },
    { op: 'copy', ids: [1, 2, 3], times: 1 },
    { op: 'erase', ids: [1] },
  ] },
  locked: { ents: [ln(0), ln(1, { layer: 'L' }), ln(2)], layers: [{ name: 'L', locked: true }], steps: [
    { op: 'make', name: 'G', ids: [1, 2, 3], desc: '', selectable: true },
    { op: 'expand', ids: [1] },
  ] },
};
const idsOut = (doc) => [...doc.entities.values()].map((e) => ({ id: e.id, xd: e.xd ?? null }));
const lists = (doc) => [...G.listGroups(doc).values()].map((g) => ({ name: g.name, desc: g.desc, selectable: g.selectable, ids: g.ids }));
const out = { scenarios: {}, names: [], files: {}, raw: [] };
for (const [k, sc] of Object.entries(scenarios)) {
  const doc = new Doc();
  doc.load({ layers: [{ name: '0' }, ...(sc.layers || [])], entities: sc.ents.map((e) => ({ ...e })) });
  const rec = [];
  for (const s of sc.steps) {
    const r = { s };
    const idOf = (i) => i;
    if (s.op === 'make') r.n = doc.change('g', () => G.makeGroup(doc, s.name, s.ids.map(idOf), { desc: s.desc, selectable: s.selectable }));
    else if (s.op === 'ungroup') r.n = doc.change('g', () => G.ungroup(doc, s.name));
    else if (s.op === 'add') r.n = doc.change('g', () => G.addToGroup(doc, s.name, s.ids));
    else if (s.op === 'remove') r.n = doc.change('g', () => G.removeFromGroup(doc, s.name, s.ids));
    else if (s.op === 'info') r.n = doc.change('g', () => G.setGroupInfo(doc, s.name, { rename: s.rename ?? null, desc: s.desc ?? null, selectable: s.selectable ?? null }));
    else if (s.op === 'rename') r.n = doc.change('g', () => G.renameGroup(doc, s.name, s.to));
    else if (s.op === 'style') r.n = G.setPickStyle(s.n);
    else if (s.op === 'expand') r.r = G.expandGroups(doc, s.ids);
    else if (s.op === 'erase') doc.change('g', () => { for (const i of s.ids) doc.remove(i); });
    else if (s.op === 'copy') doc.change('g', () => { for (let t = 0; t < s.times; t++) for (const i of s.ids) { const e = { ...doc.entities.get(i) }; delete e.id; doc.add(e); } });
    r.lists = lists(doc); r.ents = idsOut(doc);
    r.click = [...doc.entities.values()].map((e) => G.clickGroups(e));
    rec.push(r);
  }
  out.scenarios[k] = rec;
  G.setPickStyle(1);
  out.names.push({ k, probs: ['', ' ', 'a b', 'a<b', 'x'.repeat(251), 'x'.repeat(250), 'Wall', ' wall ', 'WALL2', 'ok', '*A1'].map((n) => G.nameProblem(doc, n)), un: [G.unnamedName(doc), G.unnamedName(doc, '*R'), G.unnamedName(doc, '*B')], find: G.findGroup(doc, ' wAll ') });
}
// raw xd readings and writings
const raws = [
  null, {}, { xd: {} }, { xd: { CADCRAFT_GROUP: 5 } }, { xd: { CADCRAFT_GROUP: [] } },
  { xd: { CADCRAFT_GROUP: [[1000, 'A'], [1070, 1], [1000, '=desc']] } },
  { xd: { CADCRAFT_GROUP: [[1000, 'A'], [1070, 0], [1000, 'nodesc'], [1000, 'B']] } },
  { xd: { CADCRAFT_GROUP: [[1000, 'A'], [1000, 'A'], [1000, '']] } },
  { xd: { CADCRAFT_GROUP: [[1000, 'A'], [1070, '3'], [1000, '=x'], [1000, 'B'], [1070, -2]] } },
  { xd: { CADCRAFT_GROUP: [[1070, 0]] } },
  { xd: { CADCRAFT_GROUP: [null, 5, 'x', [1000, 7], [1000, 'ok'], [1070, null]] } },
  { xd: { CADCRAFT_GROUP: [[1000, 'A'], [1070, 1], [1000, '=d'], [1000, 'A'], [1070, 0]], OTHER: [[1000, 'z']] } },
];
for (const e of raws) {
  const g = G.groupsOf(e);
  out.raw.push({ e, g, w: [[], g, [{ name: 'N', desc: 'dd', selectable: false }], [{ name: 'M'.repeat(300), desc: 'd'.repeat(300) }]].map((l) => (e ? G.withGroups(e, l) : null)) });
}
// files
const pairs = (a) => a;
const gpairs = [
  [[5, '1a'], [330, 'x'], [100, 'AcDbGroup'], [300, 'D one'], [71, 1], [340, 'a1'], [340, 'zz'], [340, ' 2B ']],
  [[5, '2'], [300, 'skipped'], [100, 'AcDbGroup'], [71, ' 0 '], [340, '10'], [340, '']],
  [[5, '3'], [300, 'no marker'], [71, 1], [340, '4']],
  [[5, '4']], [],
  [[100, 'AcDbGroup'], [340, 'ffffffffffffffffF']],
];
out.files.dxf = gpairs.map((p) => G.fileGroupFromDxf(p));
out.files.dxfDecoded = gpairs.map((p) => G.fileGroupFromDxf(p, (s) => s.toUpperCase()));
const fgs = out.files.dxf.filter((g) => g.handles.length);
const mkEnts = () => ['A1', 'a1', '2B', '10', '4', 'ZZ', '', 'X'].map((h, i) => ({ type: 'line', x1: i, y1: 0, x2: i + 1, y2: 0, ...(h ? { handle: h } : {}), ...(i === 3 ? { xd: { CADCRAFT_GROUP: [[1070, 0]] } } : {}) }));
const dict = new Map([['d1', { Walls: '1A', Doors: '2', '': '3' }], ['d2', { Walls2: '1a', Other: '4' }]]);
const ents = mkEnts();
const named = [{ h: '1A', desc: 'D one', selectable: true, handles: ['A1', '2B'] }, { h: '2', desc: '', selectable: false, handles: ['10', 'A1'] }, { h: '4', desc: 'x', selectable: true, handles: ['4', 'A1'] }, { h: '9', desc: '', selectable: true, handles: ['X'] }];
out.files.apply = { n: G.applyFileGroups(ents, named, dict), ents };
const e2 = mkEnts();
out.files.applyNone = [G.applyFileGroups(e2, [], dict), G.applyFileGroups(e2, null, null), G.applyFileGroups(e2, named, null)];
const objs = [{ type: 'GROUP', handle: '1a', name: 'tag one', selectable: 1, entities: ['A1', '2b'] }, { type: 'GROUP', handle: '2', selectable: 0, entities: ['10'] }, { type: 'GROUP', handle: '5', name: 'unlisted', entities: ['X'] },
  { type: 'GROUP', handle: '6', entities: [] }, { type: 'DICTIONARY', entries: { Walls: '1A', Doors: '2' } }, { type: 'ACDBDICTIONARYWDFLT', entries: { Zed: '1a' } }, null, 5];
const tg = G.groupTagger(objs);
const e3 = [{ type: 'line' }, { type: 'line' }, { type: 'line', xd: { CADCRAFT_GROUP: [[1070, 0]] } }, { type: 'line' }];
tg(e3[0], 'a1'); tg(e3[1], '2B'); tg(e3[2], 'A1'); tg(e3[3], 'nope');
out.files.tagger = { has: !!tg, ents: e3, none: [G.groupTagger([]), G.groupTagger(null), G.groupTagger([{ type: 'GROUP', handle: '1', entities: ['A'] }])].map((x) => !!x) };
// groupObjects
const gdoc = new Doc();
gdoc.load({ layers: [{ name: '0' }], entities: [ln(0, { handle: 'A1' }), ln(1, { handle: 'B2' }), ln(2, { handle: 'zz' }), ln(3), ln(4, { handle: 'C3' })], layouts: [{ name: 'L1', paper: { w: 100, h: 100 }, entities: [] }] });
gdoc.change('g', () => { G.makeGroup(gdoc, 'Same', [1, 2], { desc: 'd' }); G.makeGroup(gdoc, '*A1', [2, 3], {}); G.makeGroup(gdoc, 'NoHandles', [3, 4], {}); G.makeGroup(gdoc, 'same', [5], { selectable: false }); });
let hc = 100;
out.files.objects = G.groupObjects(gdoc, () => (hc++).toString(16).toUpperCase());
console.log(JSON.stringify(out));
