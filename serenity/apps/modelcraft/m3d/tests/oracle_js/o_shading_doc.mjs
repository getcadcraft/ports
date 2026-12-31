// node o_shading_doc.mjs > ../data/shading_doc_oracle.json   (MC_APP = the ModelCraft 0.17.0 app folder; default ./app)
// shading/doc.js + shading/inside.js: cleanSource, cleanInside, needsBody, INSIDE_PRESETS and the MaterialTable (create, duplicate,
// setInside, findSource, remove, decals, rename, setGraph, prepare, touchImage, forgetImage, bake, entry, toJSON, load with
// hostile data) under a fixed Math.random sequence.
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const D = await import(path.resolve(A + 'shading/doc.js'));
const I = await import(path.resolve(A + 'shading/inside.js'));
const G = await import(path.resolve(A + 'shading/graph.js'));
const plain = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : x)));
let seed = 12345;
Math.random = () => { seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff; return seed / 0x80000000; };
const out = {};
const UUID = '0123abcd-4567-89ab-cdef-0123456789AB';
out.sources = [
  null, 5, {}, { library: 'librarycraft' }, { library: 'librarycraft', uuid: UUID, version: 1 },
  { library: 'librarycraft', uuid: UUID, version: 2, license: 'CC-BY-4.0-and-more-text-here', attribution: 'x'.repeat(600), url: 'https://example.org/a' },
  { library: 'librarycraft', uuid: UUID, version: 1, url: 'http://example.org' }, { library: 'librarycraft', uuid: UUID, version: 0 },
  { library: 'librarycraft', uuid: UUID, version: 1.5 }, { library: 'librarycraft', uuid: 'zz', version: 1 }, { library: 'other', uuid: UUID, version: 1 },
  { library: 'librarycraft', uuid: UUID, version: 3, license: 7, attribution: null, url: 'https://' + 'y'.repeat(600) },
].map((s) => plain(D.cleanSource(s)));
const insides = [
  null, 3, {}, { tint: null }, { tint: '#ABCDEF' }, { tint: 'bad' }, { tint: '#112233', tintDepth: 0 }, { tint: '#112233', tintDepth: 1e9 },
  { fog: 1e-9 }, { fog: 0.5, fogColor: '#00FF00' }, { fog: -3 }, { glow: 2 }, { glow: 0.4, glowDepth: 'x' }, { glow: NaN }, { tint: undefined, fog: 0 },
  { fog: Infinity }, { tint: '', glow: 0.1 },
];
out.insides = insides.map((s) => ({ clean: plain(I.cleanInside(s)), body: I.needsBody(I.cleanInside(s)) }));
out.needsBody = [I.needsBody(null), I.needsBody({ tint: null, fog: 0 }), I.needsBody({ tint: '#fff', fog: 0 }), I.needsBody({ tint: null, fog: 2 })];
out.presets = plain(I.INSIDE_PRESETS);
out.idRe = ['m12345678', 'm1234567', 'm123456789', 'M12345678', 'mabcdefgh', 'm1234567_'].map((s) => D.ID_RE.test(s));
out.limit = D.LIMIT;

const log = [];
const T = new D.MaterialTable({ resolveImage: (k) => (k === 'img:pic' ? { w: 4, h: 4, data: new Uint8Array(64).map((_, i) => (i * 37) & 255) } : null) });
T.onChange((id) => log.push(id));
const snap = (t) => ({ size: t.size, ids: t.list().map((m) => m.id), revs: t.list().map((m) => m.rev),
  names: t.list().map((m) => m.graph.name), source: t.list().map((m) => plain(m.source ?? null)), inside: t.list().map((m) => plain(m.inside ?? null)),
  decals: plain(t.decalList()), json: plain(t.toJSON()), jsonKeys: t.toJSON() ? Object.keys(t.toJSON()) : null,
  matKeys: t.toJSON() ? t.toJSON().materials.map((m) => Object.keys(m)) : null, pics: t.pictureIds() });
const steps = {};
const a = T.create('Wall paint');
const b = T.create('', null, { library: 'librarycraft', uuid: UUID, version: 4, license: 'MIT', attribution: 'A', url: 'https://u' });
const gr = G.newGraph('Imported'); const nid = G.nextId(gr);
gr.nodes.push({ id: nid, type: 'image', x: 40, y: 40, values: {}, params: { image: 'img:pic', space: 'color' } });
gr.links.push({ from: [nid, 'color'], to: [1, 'base_color'] });
const c = T.create('x'.repeat(100), gr);
steps.created = { ids: [a, b, c], snap: snap(T), log: log.slice() };
T.setInside(a, { tint: '#58A98C', tintDepth: 0.05 });
const d = T.duplicate(a), e = T.duplicate(b), f = T.duplicate('nope');
steps.inside = { d, e, f, findSource: [T.findSource(UUID.toLowerCase(), 4), T.findSource(UUID.toLowerCase(), 9), T.findSource('x', 1)], snap: snap(T) };
T.rename(b, 'Renamed ' + 'z'.repeat(90)); T.rename('nope', 'q');
const g2 = G.newGraph('Second'); g2.nodes[0].values.base_color = '#336699';
T.setGraph(b, g2); T.setGraph('nope', g2); T.setInside(b, { fog: 0.2 }); T.setInside(b, null); T.setInside('nope', { glow: 1 });
steps.edits = snap(T);
// decals
const dec = (o) => ({ id: 'dabcdef01', name: 'Logo', material: a, path: ['p1', 2], o: [0.1, 0.2, 0.3], n: [0, 0, 1], u: [1, 0, 0], size: [1, 2], ...o });
const dd = [T.addDecal(dec({})), T.addDecal(dec({})), T.addDecal(dec({ id: undefined, material: b })), T.addDecal(dec({ material: 'mzzzzzzzz' })), T.addDecal({ junk: 1 }), T.addDecal(dec({ id: 'bad' }))];
steps.decalAdd = { dd, snap: snap(T) };
const ups = [T.updateDecal(dd[0], { size: [3, 3], name: 'Changed' }), T.updateDecal(dd[0], { material: 'mnonexist' }), T.updateDecal('dzzzzzzzz', {}), T.updateDecal(dd[0], { n: [0, 0, 0] })];
steps.decalUpdate = { ups, one: plain(T.decal(dd[0])), none: plain(T.decal('x')), snap: snap(T) };
T.removeDecal(dd[2]); T.removeDecal('nope');
steps.decalRemove = snap(T);
// pictures, bakes
const r0 = T.get(c).rev;
steps.prepare = { fresh: await T.prepare(), revAfter: [r0, T.get(c).rev], again: await T.prepare(), one: await T.prepare(a), touch: [T.touchImage('img:pic'), T.touchImage('img:none')], revTouch: T.get(c).rev,
  forget: (T.forgetImage('img:pic'), T.get(c).rev), forgetNone: (T.forgetImage('img:zzz'), T.get(c).rev) };
await T.prepare();
const bk = (id, n) => { const k = T.bake(id, n); return k ? { color: k.color, rough: k.rough, metal: k.metal, glass: k.glass, mapping: k.mapping, size: k.size, opacity: k.opacity, flags: plain(k.flags), pbr: plain(k.pbr) } : null; };
steps.bake = { a: bk(a, 64), b: bk(b, 32), c: bk(c, 64), none: bk('nope', 64), same: T.bake(a, 64) === T.bake(a, 64) };
const entries = {};
for (const id of [a, b, c]) { const en = T.entry(id); entries[id] = { id: en.id, cat: en.cat, node: en.node, bump: en.bump, rev: en.rev, name: en.name, color: en.color, inside: plain(en.inside), rough: en.rough, metal: en.metal, glass: en.glass, mapping: en.mapping, size: en.size, pbrBase: en.pbr.base_color ?? null, pbrKeys: Object.keys(en.pbr), lay: (() => { const l = en.layers(32); return l && { size: l.size, rough: l.rough, normal: l.normal, metal: l.metal, opacity: l.opacity, mapping: l.mapping, base: !!l.base, data: !!l.data, emit: !!l.emit, baseSum: l.base && Array.from(l.base).reduce((s, x) => s + x, 0), dataSum: l.data && Array.from(l.data).reduce((s, x) => s + x, 0) }; })() }; }
steps.entries = { entries, none: T.entry('nope') };
const keep = T.toJSON();
T.remove(a); T.remove('nope');
steps.removed = snap(T);
// load
const L = new D.MaterialTable({});
const lj = plain(keep);
const hostile = [
  lj, null, undefined, 5, 'x', [], {}, { format: 'cc-materials' }, { format: 'cc-materials', materials: 'no' }, { format: 'other', materials: [] },
  { format: 'cc-materials', materials: [null, 5, {}, { id: 3 }, { id: 'bad' }, { id: 'm00000001', graph: null }, { id: 'm00000001', graph: {} }, lj.materials[1], lj.materials[1]], decals: [null, 3] },
  { format: 'cc-materials', materials: [{ ...lj.materials[0], inside: { fog: 3 }, source: { library: 'librarycraft', uuid: UUID, version: 2 } }], decals: lj.decals ? [...lj.decals, lj.decals[0], { ...lj.decals[0], id: 'd11111111', material: 'mnotthere' }] : [] },
  { format: 'cc-materials', materials: Array.from({ length: 515 }, (_, i) => ({ id: 'm' + String(i).padStart(8, '0'), graph: G.newGraph('g' + i) })) },
];
steps.load = hostile.map((j) => { const r = L.load(j); return { r, snap: { size: L.size, ids: L.list().map((m) => m.id).slice(0, 4), decals: plain(L.decalList()).length, jsonKeys: L.toJSON() ? Object.keys(L.toJSON()) : null,
  json: j && Array.isArray(j.materials) && j.materials.length < 20 ? plain(L.toJSON()) : null } }; });
steps.empty = plain(new D.MaterialTable({}).toJSON());
steps.log = log.slice(0, 12);
steps.logN = log.length;
out.steps = steps;
console.log(JSON.stringify(out));
