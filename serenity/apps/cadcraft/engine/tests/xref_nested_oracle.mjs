// Oracle for xref_nested.rs (xref-nested.js; CadCraft 0.17.0):
//   node tests/xref_nested_oracle.mjs <0.17.0 app dir> > tests/data/xref_nested_oracle.json
// Scenarios on a small set of files (Plan links Survey, which links Site; an overlay; a circle back to the host; a chain of 18), each on a
// fresh drawing: expandLinks, loadLink, loadAsking, repairFromFiles, setKind, markMissing, xrefTree, sortRows, nestedLines, bestFile.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2] || '../../apps-src/cadcraft-0.17.0/app';
const imp = (f) => import(pathToFileURL(path.resolve(APP, f)).href);
const I = await imp('i18n.js');
I.init({ locale: 'en', strings: { 'xref.units': '{a}>{b}x{scale}', 'xref.nest.circle': 'circle {chain}', 'xref.nest.deep': 'deep {name} {max}', 'xref.nest.missing': 'missing {name} {path}', 'unit.mm': 'mm', 'unit.in': 'in' } });
const { Doc } = await imp('doc.js');
const N = await imp('xref-nested.js');
const X = await imp('xref.js');
const line = (y, layer = '0') => ({ type: 'line', layer, x1: 0, y1: y, x2: 5, y2: y });
const link = (name, p, extra = {}) => ({ name, base: { x: 0, y: 0 }, entities: [], xref: { path: p, loaded: true, ...extra } });
const files = {
  'Plan.dxf': { meta: { insbase: { x: 1, y: 2 } }, layers: [{ name: '0', color: 7 }, { name: 'Walls', color: 1 }], entities: [line(0, 'Walls'), { type: 'insert', layer: 'Walls', x: 0, y: 0, block: 'Survey' }, { type: 'insert', layer: '0', x: 0, y: 0, block: 'Door' }],
    blocks: [link('Survey', 'sub/Survey.dxf'), link('Over', 'Over.dxf', { overlay: true }), { name: 'Door', base: { x: 0, y: 0 }, entities: [line(1, 'Walls')], attdefs: [{ tag: 'T', layer: 'Walls' }] }] },
  'Survey.dxf': { meta: {}, layers: [{ name: '0', color: 7 }, { name: 'Pts', color: 3 }], entities: [line(2, 'Pts')], blocks: [link('Site', 'Site.dxf')] },
  'Site.dxf': { meta: {}, layers: [{ name: '0', color: 7 }, { name: 'Lot', color: 4 }], entities: [line(3, 'Lot')], blocks: [] },
  'Over.dxf': { meta: {}, layers: [{ name: '0', color: 7 }], entities: [line(4)], blocks: [] },
  'A.dxf': { meta: {}, layers: [{ name: '0', color: 7 }], entities: [line(5)], blocks: [link('B', 'B.dxf')] },
  'B.dxf': { meta: {}, layers: [{ name: '0', color: 7 }], entities: [line(6)], blocks: [link('A', 'A.dxf'), link('Host', 'Host.dxf')] },
};
for (let i = 0; i < 18; i++) files[`d${i}.dxf`] = { meta: {}, layers: [{ name: '0', color: 7 }], entities: [line(i)], blocks: i < 17 ? [link(`n${i + 1}`, `d${i + 1}.dxf`)] : [] };
const pool = (names) => new Map(names.map((n) => [N.fileKey(n), { drawing: files[n], fileName: n, path: '/lib/' + n }]));
const findOf = (p) => { const f = async (linkPath) => p.get(N.fileKey(linkPath)) || null; f.names = [...p.values()].map((e) => e.fileName); return f; };
const clone = (v) => JSON.parse(JSON.stringify(v));
const host = (ents = [], source = 'Host.dxf') => { const d = new Doc(); d.load({ layers: [{ name: '0', color: 7 }], entities: ents, meta: { source } }); return d; };
const dump = (doc) => ({ blocks: [...doc.blocks.values()].map((b) => ({ name: b.name, base: b.base, xref: b.xref ?? null, ents: b.entities.map((e) => [e.type, e.layer, e.block ?? null]) })), layers: [...doc.layers.keys()], undo: doc.undoStack?.length ?? null });
const tree = (doc) => clone(N.xrefTree(doc));
const t = (k, v) => k + ' ' + JSON.stringify(v);
const out = {};
const all = ['Plan.dxf', 'Survey.dxf', 'Site.dxf', 'Over.dxf'];
const ex = async (name, drawing, chain, opts) => { const r = await N.expandLinks(files[drawing], { chain, ...opts }); return { name, drawing, chain, base: opts.base, byName: opts.byName, pool: opts.find ? opts.find.names : null, r: clone(r) }; };
out.expand = [
  await ex('plan', 'Plan.dxf', [{ fileName: 'Plan.dxf', linkName: 'Plan' }], { base: 0, find: findOf(pool(all)), byName: true }),
  await ex('plan, no find', 'Plan.dxf', [{ fileName: 'Plan.dxf', linkName: 'Plan' }], { base: 0, byName: true }),
  await ex('plan, missing site', 'Plan.dxf', [{ fileName: 'Plan.dxf', linkName: 'Plan' }], { base: 0, find: findOf(pool(['Plan.dxf', 'Survey.dxf'])), byName: true }),
  await ex('by path', 'Plan.dxf', [{ fileName: 'Plan.dxf', path: '/lib/Plan.dxf', linkName: 'Plan' }], { base: 0, find: findOf(pool(all)), byName: false }),
  await ex('circle', 'A.dxf', [{ fileName: 'A.dxf', linkName: 'A' }], { base: 0, find: findOf(pool(['A.dxf', 'B.dxf'])), byName: true }),
  await ex('circle by path', 'A.dxf', [{ fileName: 'A.dxf', path: '/lib/A.dxf', linkName: 'A' }], { base: 0, find: findOf(pool(['A.dxf', 'B.dxf'])), byName: false }),
  await ex('chain', 'd0.dxf', [{ fileName: 'd0.dxf', linkName: 'D' }], { base: 0, find: findOf(pool(Object.keys(files).filter((k) => k.startsWith('d')))), byName: true }),
  await ex('no chain', 'Plan.dxf', [], { base: 0, find: findOf(pool(all)), byName: true }),
];
const loads = [];
const load = async (label, ents, name, entry, o, source = 'Host.dxf') => {
  const doc = host(ents, source);
  const r = await N.loadLink(doc, name, entry, o);
  loads.push({ label, ents, name, entry: entry.fileName, entryPath: entry.path ?? null, source, opts: { byName: o.byName, savePath: o.savePath ?? null, hostPath: o.hostPath ?? null, overlay: o.overlay ?? null, pool: o.find ? o.find.names : null }, r: clone(r), dump: dump(doc), tree: tree(doc), lines: N.nestedLines(r, t) });
  return doc;
};
const ent = (n, d = files[n], p) => ({ drawing: d, fileName: n, ...(p ? { path: p } : {}) });
await load('plan', [], null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
await load('plan used', [{ type: 'insert', layer: '0', x: 0, y: 0, block: 'Plan' }], null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
await load('plan nested used', [{ type: 'insert', layer: '0', x: 0, y: 0, block: 'Plan|Survey' }], null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
await load('plan path', [], null, ent('Plan.dxf', files['Plan.dxf'], 'C:\\lib\\Plan.dxf'), { find: findOf(pool(all)), byName: false, savePath: 'rel/Plan.dxf', hostPath: 'C:\\w\\Host.dxf' });
await load('missing site', [], null, ent('Plan.dxf'), { find: findOf(pool(['Plan.dxf', 'Survey.dxf'])), byName: true });
await load('missing all', [], null, ent('Plan.dxf'), { byName: true });
await load('refused', [], null, ent('Plan.dxf'), { byName: true }, 'Plan.dxf');
await load('refused by path', [], null, ent('Plan.dxf', files['Plan.dxf'], '/lib/x/Plan.dxf'), { byName: false, hostPath: '/lib/x/plan.dxf' });
await load('no host file', [], null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true }, '');
await load('circle', [], null, ent('A.dxf'), { find: findOf(pool(['A.dxf', 'B.dxf'])), byName: true });
await load('chain', [], null, ent('d0.dxf'), { find: findOf(pool(Object.keys(files).filter((k) => k.startsWith('d')))), byName: true });
await load('overlay', [], null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true, overlay: true });
{ // a second load under the same name takes (2); a named reload keeps the kind
  const doc = host();
  const r1 = await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
  const r2 = await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(['Plan.dxf', 'Survey.dxf'])), byName: true });
  const r3 = await N.loadLink(doc, 'Plan', ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
  loads.push({ label: 'three loads', ents: [], name: null, entry: 'Plan.dxf', entryPath: null, source: 'Host.dxf', opts: null, r: clone([r1, r2, r3]), dump: dump(doc), tree: tree(doc), lines: N.nestedLines(r2, t) });
}
out.files = files;
out.loads = loads;
// asking
{
  const doc = host(); const rounds = [];
  const entry = ent('Plan.dxf');
  const r = await N.loadAsking(doc, null, entry, { byName: true }, async (missing) => { rounds.push(clone(missing)); return rounds.length === 1 ? [{ drawing: files['Survey.dxf'], fileName: 'Survey.dxf' }, { drawing: files['Over.dxf'], fileName: 'Over.dxf' }] : rounds.length === 2 ? [{ drawing: files['Site.dxf'], fileName: 'site.dxf' }] : []; });
  out.asking = { r: clone(r), rounds, dump: dump(doc), tree: tree(doc), sources: [...N.sourcesOf(doc).keys()] };
  const doc2 = host(); const rounds2 = [];
  const r2 = await N.loadAsking(doc2, null, entry, { byName: true }, async (missing) => { rounds2.push(clone(missing)); return []; });
  out.asking2 = { r: clone(r2), rounds: rounds2, dump: dump(doc2), tree: tree(doc2) };
}
// repair
{
  const rep = [];
  const run = async (label, setup, paths, withSrc = false) => {
    const doc = host(); await setup(doc);
    const before = tree(doc);
    const reads = [];
    const sources = new Map();
    if (withSrc) sources.set('Plan', ent('Plan.dxf'));
    const r = await N.repairFromFiles(doc, { paths, read: async (p) => { reads.push(p); const k = N.fileKey(p); const n = Object.keys(files).find((f) => N.fileKey(f) === k); return n ? { drawing: files[n], fileName: n } : null; }, savePath: (p) => 'saved:' + p, fullPath: (p) => 'full:' + p, sources, byName: true });
    rep.push({ label, setup: label.startsWith('unloaded') ? 'unloaded' : label.startsWith('nothing') ? 'loaded' : 'missingSite', paths, withSrc, before, r: clone(r), reads, after: tree(doc), dump: dump(doc), sources: [...sources.keys()] });
  };
  const loadMissingSite = async (doc) => { await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(['Plan.dxf', 'Survey.dxf'])), byName: true }); };
  await run('site found', loadMissingSite, ['/f/Site.dxf', '/g/other.dxf']);
  await run('site found, session copy', loadMissingSite, ['/f/Survey.dxf', '/f/Site.dxf', '/g/other.dxf'], true);
  await run('two sites, session copy', loadMissingSite, ['/f/Survey.dxf', '/f/a/Site.dxf', '/f/Site.dxf', 'x/y/z/Site.dxf'], true);
  await run('site nowhere, session copy', loadMissingSite, ['/g/other.dxf'], true);
  await run('site nowhere', loadMissingSite, ['/g/other.dxf']);
  await run('two sites', loadMissingSite, ['/f/a/Site.dxf', '/f/Site.dxf', 'x/y/z/Site.dxf']);
  await run('unloaded', async (doc) => { await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true }); doc.change('XREF', () => doc.defineBlock({ ...doc.blocks.get('Plan'), entities: [], xref: { path: 'sub/Plan.dxf', loaded: false } })); }, ['/f/Plan.dxf', '/f/Survey.dxf', '/f/Site.dxf', '/f/Over.dxf']);
  await run('unloaded not found', async (doc) => { await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true }); doc.change('XREF', () => doc.defineBlock({ ...doc.blocks.get('Plan'), entities: [], xref: { path: 'sub/Plan.dxf', loaded: false } })); }, ['/f/other.dxf']);
  await run('nothing broken', async (doc) => { await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true }); }, ['/f/Plan.dxf']);
  out.repair = rep;
}
// kinds
{
  const doc = host(); await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
  const steps = [];
  for (const [name, ov] of [['Plan', true], ['Plan', true], ['Plan', false], ['Plan', false], ['Nope', true], ['Plan|Survey', true]]) { const r = N.setKind(doc, name, ov); steps.push({ name, ov, r, b: clone(doc.blocks.get(name)?.xref ?? null), undo: doc.undoStack.length }); }
  N.markMissing(doc, 'Plan'); N.markMissing(doc, 'Plan'); N.markMissing(doc, 'Nope'); N.markMissing(doc, 'Door');
  out.kinds = { steps, dump: dump(doc), tree: tree(doc) };
}
const names = ['fileKey', 'keptPath', 'bestFile'];
out.pure = {
  fileKey: ['C:\\a\\B.DXF', '/x/y.z', 'plain', '', null, undefined, 'dir/', 'a\\b/c\\D.dwg'].map((p) => [p ?? null, N.fileKey(p)]),
  keptPath: [['sub/a.dxf', 'A.DXF'], ['sub/a.dxf', 'b.dxf'], [null, 'b.dxf'], ['', 'b.dxf'], ['C:\\x\\A.dxf', 'a.dxf']].map(([o, f]) => [o, f, N.keptPath(o, f)]),
  bestFile: [[['/a/x/P.dxf', '/b/P.dxf', '/b/x/P.dxf', '/q/other.dxf'], 'x/P.dxf'], [['/a/x/P.dxf', '/b/P.dxf'], 'P.dxf'], [['/a/P.dxf', '/b/P.dxf'], 'zz\\P.dxf'], [['/a/Q.dxf'], 'P.dxf'], [[], 'P.dxf'], [['/A/b/P.DXF', '/a/b/p.dxf'], '/a/b/P.dxf'], [['P.dxf', 'dir\\P.dxf'], 'dir\\P.dxf']].map(([p, w]) => [p, w, N.bestFile(p, w)]),
  hostEntry: [['Host.dxf', null], ['Host.dxf', 'C:\\w\\H.dxf'], ['', null], ['', '/a/b.dxf']].map(([s, p]) => { const d = host([], s); return [s, p, clone(N.hostEntry(d, p))]; }),
};
// sorting every column on the tree of "plan"
{
  const doc = host([{ type: 'insert', layer: '0', x: 0, y: 0, block: 'Plan|Survey' }]);
  await N.loadLink(doc, null, ent('Plan.dxf'), { find: findOf(pool(all)), byName: true });
  await N.loadLink(doc, null, ent('A.dxf'), { find: findOf(pool(['A.dxf', 'B.dxf'])), byName: true });
  await N.loadLink(doc, null, ent('Over.dxf'), { byName: true });
  const rows = N.flatTree(N.xrefTree(doc));
  const cols = ['name', 'inside', 'kind', 'state', 'watch', 'lock', 'path', 'found', 'refs'];
  out.sort = { rows: clone(rows), flat: rows.map((r) => r.name), sorted: cols.flatMap((c) => [1, -1].map((d) => ({ c, d, r: N.sortRows(rows, c, d, (n, col) => col + ':' + (n.level % 2)).map((n) => n.name) }))) };
}
console.log(JSON.stringify(out));
