// Node oracle for sketch-block.js (0.17.0).
//   node tests/sketch_block_oracle.mjs <partcraft-0.17.0>/app > tests/data/sketch_block_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const SK = await import(url('sketch.js'));   // binds the block reader (bindReader(readSketch))
const B = await import(url('sketch-block.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(J(args))) });
const pt = (id, x, y) => ({ id, type: 'point', x, y });
const line = (id, p1, p2) => ({ id, type: 'line', p1, p2 });
const rect = (p, x0, y0, x1, y1) => [pt(p + '1', x0, y0), pt(p + '2', x1, y0), pt(p + '3', x1, y1), pt(p + '4', x0, y1), line(p + 'a', p + '1', p + '2'), line(p + 'b', p + '2', p + '3'), line(p + 'c', p + '3', p + '4'), line(p + 'd', p + '4', p + '1')];
const circ = (id, x, y, r) => [pt(id + 'c', x, y), { id, type: 'circle', c: id + 'c', r }];
const arc = (id, c, s, e) => ({ id, type: 'arc', c, s, e });
const sk = (...parts) => ({ seq: 100, entities: parts.flat(), constraints: [] });
const remove = (s, ids) => { s.entities = s.entities.filter((e) => !ids.includes(e.id)); if (s.texts) s.texts = s.texts.filter((r) => !ids.includes(r.id)); s.constraints = s.constraints.filter((c) => !c.refs.some((r) => ids.includes(r))); };
const def1 = { id: 'B1', name: 'Slot', base: [0, 0], seq: 9, entities: [pt('a', 0, 0), pt('b', 10, 0), pt('c', 5, 3), line('l', 'a', 'b'), circ('k', 0, 0, 2)[1], arc('r', 'a', 'b', 'c')].map((e) => (e.id === 'k' ? { ...e, c: 'a' } : e)), constraints: [{ id: 'r1', type: 'distance', refs: ['a', 'b'], value: 10 }, { id: 'r2', type: 'horizontal', refs: ['l'] }] };
const withInst = (angle, scale, at = [20, 5]) => ({ seq: 50, entities: [pt('p7', at[0], at[1])], constraints: [{ id: 'c1', type: 'distance', refs: ['k1:a', 'p7'], value: 3 }], blocks: [{ id: 'k1', block: 'B1', at: 'p7', angle, scale }], blockDefs: [def1] });
for (const [a, s] of [[0, 1], [90, 1], [30, 2], [-45, 0.5], [180, 1.5], [361, 1]]) {
  K('inst', withInst(a, s), (x) => ({ ents: B.instanceEntities(x, x.blocks[0]), derived: B.derived(x).length, byId: B.derivedById(x, 'k1:l'), none: B.derivedById(x, 'zz'), copy: [B.isCopyId('k1:l'), B.isCopyId('k1'), B.isCopyId(5)], inst: B.instOfId(x, 'k1:a'), noinst: B.instOfId(x, 'k2:a'), has: B.hasBlocks(x), def: B.defOf(x, 'B1'), nodef: B.defOf(x, 'B9') }), 'instance entities ' + a + ' ' + s);
}
K('inst', { ...withInst(0, 1), blocks: [{ id: 'k1', block: 'B9', at: 'p7' }] }, (x) => B.instanceEntities(x, x.blocks[0]), 'missing definition');
K('inst', { ...withInst(0, 1), blocks: [{ id: 'k1', block: 'B1', at: 'p99' }] }, (x) => B.instanceEntities(x, x.blocks[0]), 'missing base point');
// splines and texts in a definition
const defT = { id: 'B2', name: 'Words', base: [1, 1], seq: 4, entities: [pt('a', 1, 1), pt('b', 4, 2), pt('c', 7, 1), { id: 's', type: 'spline', pts: ['a', 'b', 'c'], a0: 0.5, a1: -2 }, { id: 'q', type: 'line', p1: 'a', p2: 'c', construction: true }], constraints: [], texts: [{ id: 't1', x: 2, y: 3, angle: 10, size: 4, loops: [[1, 2, 3, 4]], strokes: [[0, 1, 2, 3]], stencil: { width: 2, height: 5 }, path: { a: 1 }, glyphs: [], placed: [] }, { id: 't2', x: 0, y: 0, size: 1 }] };
const skT = { seq: 20, entities: [pt('p3', 5, 5)], constraints: [], texts: [{ id: 'own', x: 1, y: 1, size: 2, loops: [] }], blocks: [{ id: 'k2', block: 'B2', at: 'p3', angle: 90, scale: 2 }], blockDefs: [defT] };
K('inst', skT, (x) => ({ ents: B.instanceEntities(x, x.blocks[0]), texts: B.instanceTexts(x, x.blocks[0]), wd: B.withDerived(x) }), 'splines and texts');
K('inst', skT, (x) => B.instanceTexts({ ...x, blockDefs: [def1] }, { ...x.blocks[0], block: 'B1' }), 'no texts');
K('inst', sk(rect('r', 0, 0, 5, 5)), (x) => ({ wd: B.withDerived(x), same: B.withDerived(x) === x, derived: B.derived(x) }), 'withDerived without blocks');
K('counts', [withInst(0, 1), withInst(10, 2), null, { entities: [] }, skT], (x) => B.counts(x.filter(Boolean)), 'counts');
K('free', [def1, { id: 'B2' }, { id: 'B3', name: 'Slot 2' }], (x) => [B.freeId(x), B.freeName(x, 'Slot'), B.freeName(x, 'Other'), B.freeId([]), B.freeName([], 'X')], 'freeId freeName');
// makeBlock
const make = (s, blocks, ids, name, base) => { const r = B.makeBlock(s, blocks, ids, name, base, remove); return { r, s, blocks }; };
const base1 = sk(rect('r', 0, 0, 20, 10), circ('h', 10, 5, 2));
K('make', { s: base1, blocks: [], ids: ['ra', 'rb', 'rc', 'rd', 'r1', 'r2', 'r3', 'r4'], name: 'Frame', base: [0, 0] }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'rectangle');
K('make', { s: base1, blocks: [], ids: ['h'], name: '  ', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'circle blank name');
K('make', { s: base1, blocks: [], ids: ['h'], name: 'X', base: [1, 'a'] }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'bad base');
K('make', { s: base1, blocks: [{ id: 'B1', name: 'Block' }], ids: ['h'], name: '', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'default name taken');
K('make', { s: base1, blocks: [], ids: [], name: 'n', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'nothing');
K('make', { s: base1, blocks: [], ids: ['ra'], name: 'n', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'shared point');
K('make', { s: { ...base1, entities: [...base1.entities, { id: 'e1', type: 'ellipse', c: 'r1' }] }, blocks: [], ids: ['e1'], name: 'n', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'ellipse');
K('make', { s: base1, blocks: Array.from({ length: 200 }, (_, i) => ({ id: 'B' + i })), ids: ['h'], name: 'n', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base).r, 'too many');
K('make', { s: sk([pt('p9', 0, 0)], circ('h', 10, 5, 2)), blocks: [], ids: ['h', 'p9'], name: 'n', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base).r, 'origin-like');
K('make', { s: { ...sk(rect('r', 0, 0, 20, 10), circ('h', 10, 5, 2)), constraints: [{ id: 'c1', type: 'radius', refs: ['h'], value: 2 }, { id: 'c2', type: 'distance', refs: ['hc', 'r1'], value: 3 }, { id: 'c3', type: 'horizontal', refs: ['ra'] }] }, blocks: [], ids: ['h'], name: 'Hole', base: [10, 5] }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'relations inner and outer');
K('make', { s: { ...sk(circ('h', 3, 3, 1)), texts: [{ id: 't1', x: 1, y: 2, size: 3 }] }, blocks: [], ids: ['t1'], name: 'Text', base: null }, (x) => make(x.s, x.blocks, x.ids, x.name, x.base), 'text only');
// insertBlock
K('insert', { s: withInst(0, 1), blocks: [def1], at: [3, 4], angle: 15, scale: 2 }, (x) => ({ r: B.insertBlock(x.s, x.blocks, 'B1', x.at, x.angle, x.scale), s: x.s }), 'insert');
K('insert', { s: withInst(0, 1), blocks: [def1] }, (x) => [B.insertBlock(x.s, x.blocks, 'B9', [0, 0]), B.insertBlock(x.s, x.blocks, 'B1', [0, 0], 0, 0), B.insertBlock(x.s, x.blocks, 'B1', [0, 'x'], 0, 1), B.insertBlock(x.s, x.blocks, 'B1', [0, 0], 1e10, 1), B.insertBlock(x.s, x.blocks, 'B1', [0, 0], 0, -1), x.s.seq], 'insert refused');
// syncDefs / explode / removeInstance / dropLost / writeBack
K('sync', { s: withInst(0, 1), blocks: [def1, defT] }, (x) => { B.syncDefs(x.s, x.blocks); const a = JSON.parse(JSON.stringify(x.s)); x.s.blocks = []; B.syncDefs(x.s, x.blocks); return [a, x.s]; }, 'syncDefs');
for (const [a, s] of [[0, 1], [90, 2]]) K('explode', withInst(a, s), (x) => { const r = B.explode(x, 'k1'); return { r, x }; }, 'explode ' + a);
K('explode', skT, (x) => { const r = B.explode(x, 'k2'); return { r, x }; }, 'explode splines and texts');
K('explode', withInst(0, 1), (x) => [B.explode(x, 'zz'), x], 'explode missing');
K('remove', withInst(0, 1), (x) => [B.removeInstance(x, 'k1'), B.removeInstance(x, 'k1'), x], 'removeInstance');
K('lost', withInst(0, 1), (x) => { x.constraints.push({ id: 'c2', type: 'distance', refs: ['k1:zz', 'p7'], value: 1 }); const r = B.dropLost(x); return { r, x, again: B.dropLost(x) }; }, 'dropLost');
K('write', { sketches: [withInst(0, 1), { entities: [], constraints: [] }], blocks: [def1] }, (x) => {
  const edited = { seq: 12, entities: [pt('a', 0, 0), pt('b', 6, 0), line('l', 'a', 'b'), { id: 'x', type: 'ellipse' }], constraints: [], texts: [] };
  x.sketches[0].constraints.push({ id: 'c9', type: 'distance', refs: ['k1:c', 'p7'], value: 2 });
  const r = B.writeBack(x.blocks, 'B1', edited, x.sketches); return { r, x };
}, 'writeBack');
K('write', { sketches: [], blocks: [def1] }, (x) => B.writeBack(x.blocks, 'B9', {}, x.sketches), 'writeBack missing');
K('defsk', def1, (x) => [B.definitionSketch(x), B.definitionSketch(defT), B.definitionSketch({ entities: [] })], 'definitionSketch');
// reading
const goodDef = { id: 'B1', name: ' Hi ', base: [1, 2], seq: 3, entities: [pt('a', 0, 0), pt('b', 1, 1), line('l', 'a', 'b'), { id: 'c', type: 'circle', c: 'a', r: 2, construction: true }, arc('r', 'a', 'b', 'a')], constraints: [{ id: 'r1', type: 'distance', refs: ['a', 'b'], value: 3, sign: -1, over: -1, side: ['near', 'far'], junk: 1 }, { id: 'r2', type: 'x', refs: ['zz'] }, { id: 'r3', type: 'x', refs: ['a'], value: [1, 2] }, { id: 'r4', type: 'x', refs: ['a'], side: ['bogus'] }] };
const hostile = [
  [goodDef], [{ ...goodDef, name: '' }], [{ ...goodDef, name: 5 }], [{ ...goodDef, id: '1x' }], [goodDef, goodDef], [{ ...goodDef, base: [1] }], [{ ...goodDef, base: [1, 1e10] }], [{ ...goodDef, entities: 'no' }],
  [{ ...goodDef, entities: [pt('a', 0, 0), pt('a', 1, 1)] }], [{ ...goodDef, entities: [pt('a', 0, 'x')] }], [{ ...goodDef, entities: [pt('a', 0, 0), line('l', 'a', 'zz')] }], [{ ...goodDef, entities: [pt('a', 0, 0), { id: 'q', type: 'ellipse' }] }],
  [{ ...goodDef, entities: [pt('a', 0, 0), { id: 'c', type: 'circle', c: 'a', r: 0 }] }], [{ ...goodDef, seq: 0 }], [{ ...goodDef, seq: 2.5 }], null, undefined, 'x', [null], Array.from({ length: 201 }, (_, i) => ({ ...goodDef, id: 'B' + i })),
  [defT], [{ ...defT, texts: [{ id: 'a', x: 1, y: 1, size: 1 }] }], [{ ...defT, entities: defT.entities.filter((e) => e.id !== 'b') }],
];
hostile.forEach((h, i) => K('read', h === undefined ? null : h, (x) => B.readBlocks(x === null && h === undefined ? undefined : x), 'readBlocks ' + i));
const goodBlocks = [{ id: 'B1', name: 'n', base: [0, 0], seq: 1, entities: [pt('a', 0, 0)], constraints: [] }];
const insts = [
  [{ id: 'k1', block: 'B1', at: 'p1' }], [{ id: 'k1', block: 'B1', at: 'p1', angle: 30, scale: 2 }], [{ id: 'k1', block: 'B9', at: 'p1' }], [{ id: 'k1', block: 'B1', at: 'p9' }], [{ id: 'p1', block: 'B1', at: 'p1' }],
  [{ id: 'k7', block: 'B1', at: 'p1', scale: 0 }], [{ id: 'k7', block: 'B1', at: 'p1', angle: 'x' }], [{ id: 'k7', block: 'B1', at: 'p1' }, { id: 'k7', block: 'B1', at: 'p1' }], [], null, [{ id: 'k99', block: 'B1', at: 'p1' }, { id: 'a15', block: 'B1', at: 'p1' }],
];
insts.forEach((h, i) => K('insts', h, (x) => { const s = { seq: 3, entities: [pt('p1', 1, 1)], constraints: [] }; let e = null; try { B.readInstances(s, x, goodBlocks); } catch (err) { e = String(err.message); } return { e, s }; }, 'readInstances ' + i));
K('uses', {}, () => [B.usesBlockParts({ sketchBlocks: [defT], features: [] }), B.usesBlockParts({ sketchBlocks: [def1], features: [] }), B.usesBlockParts({ sketchBlocks: [], features: [{ type: 'sketch', sketch: withInst(0, 1) }] }), B.usesBlockParts({ features: [{ type: 'sketch', sketch: { blocks: [{ id: 'k' }], constraints: [{ refs: ['a'] }] } }, { type: 'extrude' }] }), B.usesBlockParts({ features: [] })], 'usesBlockParts');
K('file', {}, () => { const f = B.blockToFile(goodBlocks[0]); const out = [f, B.blockFromFile(f)]; for (const bad of [null, {}, { format: 'x' }, { format: B.FILE_FORMAT, version: 2, block: goodBlocks[0] }, { format: B.FILE_FORMAT, version: 1.5, block: goodBlocks[0] }, { format: B.FILE_FORMAT, version: 1 }, { format: B.FILE_FORMAT, version: 1, block: { id: '!' } }]) { try { out.push(B.blockFromFile(bad)); } catch (e) { out.push({ err: e.message }); } } return out; }, 'file');
K('const', {}, () => [B.FILE_FORMAT, B.FILE_VERSION, B.MAX_BLOCKS, B.MAX_ENTITIES, B.BLOCK_TYPES, B.PART_VERSION], 'constants');
// profile through the sketch reader and the profile finder: the instance's lines take part
const pskch = (x) => SK.profile(x, 48);
const prof = { seq: 60, entities: [pt('p7', 0, 0)], constraints: [], blocks: [{ id: 'k1', block: 'B3', at: 'p7', angle: 0, scale: 1 }], blockDefs: [{ id: 'B3', name: 'sq', base: [0, 0], seq: 1, entities: rect('r', 0, 0, 10, 6), constraints: [] }] };
for (const [a, s, at] of [[0, 1, [0, 0]], [90, 2, [5, 5]], [45, 1, [-3, 2]]]) {
  const p = JSON.parse(JSON.stringify(prof)); p.entities[0].x = at[0]; p.entities[0].y = at[1]; p.blocks[0].angle = a; p.blocks[0].scale = s;
  K('profile', p, (x) => { const r = pskch(x); return { loops: r.loops, error: r.error, bounds: SK.bounds(x) }; }, 'profile with a block ' + a);
}
console.log(JSON.stringify({ cases }));
