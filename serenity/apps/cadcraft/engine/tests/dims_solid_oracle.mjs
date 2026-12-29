// Oracle for dims_solid.rs (dims-solid.js; CadCraft 0.17.0):
//   node dims_solid_oracle.mjs <0.17.0 app dir> > data/dims_solid_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const M = await import(path.join(APP, 'm3d/model.js'));
const V = await import(path.join(APP, 'm3d/vec.js'));
const D = await import(path.join(APP, 'dims-solid.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const K = 0.001;   // metres per drawing unit
const m = new M.Model();
m.k = K;
const faces = (def) => [...def.faces.keys()];
m.change('build', () => {
  const box = m.newDef('group', 'Box');
  M.addPolygon(box, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], 2, 1));
  M.pushPull(box, faces(box).pop(), 1.5);
  const nest = m.newDef('group', 'Nest');
  M.addPolygon(nest, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], 0.2, 0.2));
  M.pushPull(nest, faces(nest).pop(), 0.2);
  m.place(box, nest.id, V.translation([0.5, 0.3, 0]));
  m.place(m.root, box.id, V.translation([1, 1, 0]));
  m.place(m.root, box.id, V.translation([5, 1, 0.5]));   // a second copy, higher
  const cyl = m.newDef('group', 'Cyl');
  const bot = M.ngonPts([0, 0, 0], [0, 0, 1], [1, 0, 0], 0.4, 16);
  M.addPolygon(cyl, bot);
  M.tagCurve(cyl, bot, 'circle', true);
  M.pushPull(cyl, faces(cyl).pop(), 0.7);
  M.tagCurve(cyl, bot.map((p) => [p[0], p[1], 0.7]), 'circle', true);
  m.place(m.root, cyl.id, V.translation([10, 2, 0]));
  const tri = m.newDef('group', 'Prism');
  const hex = M.ngonPts([0, 0, 0], [0, 0, 1], [1, 0, 0], 0.5, 6);
  M.addPolygon(tri, hex); M.tagCurve(tri, hex, 'polygon', true);
  M.pushPull(tri, faces(tri).pop(), 0.3);
  m.place(m.root, tri.id, V.translation([14, 2, 0]));
  const hid = m.newDef('group', 'Hidden');
  M.addPolygon(hid, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], 1, 1));
  const iid = m.place(m.root, hid.id, V.translation([20, 2, 0]));
  m.root.insts.get(iid).hidden = true;
});
const doc = { _m3d: m, version: 1 };
const out = { snapshot: m.snapshot(), k: K, snaps: [], at: [], rim: [], resolve: [], move: [], tie: [], block: [], links: [], feats: [] };
const kindsAll = new Set(['end', 'mid', 'cen', 'qua']);
for (const [x, y, r, kinds] of [[1000 / 1, 1000, 5, kindsAll], [3000, 1000, 2000, kindsAll], [3000, 1000, 2000, new Set(['mid'])], [10000, 2000, 500, kindsAll], [10400, 2000, 10, kindsAll], [14000, 2000, 700, new Set(['end', 'qua'])], [20000, 2000, 700, kindsAll], [0, 0, 1, kindsAll], [3000, 1000, 5, new Set(['foo'])]])
  out.snaps.push({ x, y, r, kinds: [...kinds], out: fix(D.solidSnaps(doc, { x, y }, r, kinds)) });
const pts = [[1000, 1000], [3000, 2000], [1500, 1300], [5000, 1000], [5000, 2000], [10000, 2000], [10400, 2000], [10000, 2400], [14500, 2000], [14000, 2433], [3000, 1500], [9, 9]];
for (const [x, y] of pts) for (const z of [null, 0, 500, 1500, 2000]) out.at.push({ x, y, z, out: fix(D.featureAt(doc, { x, y }, z)) });
for (const [x, y, tol, z] of [[10400, 2000, 5, null], [10000, 2400, 5, null], [10400, 2000, 5, 700], [10400, 2000, 5, 0], [10450, 2000, 100, null], [10000, 2000, 5, null], [14500, 2000, 5, null], [0, 0, 5, null]])
  out.rim.push({ x, y, tol, z, out: fix(D.rimAt(doc, { x, y }, tol, z)) });
// links: every feature at each interesting point
const links = [];
for (const [x, y] of pts) { const l = D.featureAt(doc, { x, y }); if (l) links.push(l); }
for (const [x, y] of [[10400, 2000], [10000, 2400]]) { const r = D.rimAt(doc, { x, y }, 5); if (r) links.push(r.link); }
out.links = fix(links);
for (const l of links) out.resolve.push({ link: fix(l), out: fix(D.resolve(doc, l)) });
// links whose ids are gone, moved solids, wrong definitions, hostile
const first = links[0];
const variants = [
  { ...first, d: 'nope' }, { ...first, t: 'i999' }, { ...first, g: 'sv99999' }, { ...first, g: 'se99999:m' }, { ...first, g: 'se1:z' }, { ...first, g: 'sx1' }, { ...first, g: 'so' }, { ...first, p: [9, 9, 9], w: [9, 9, 9] },
  { ...first, p: undefined }, { ...first, w: undefined }, { ...first, w: [1.001, 1.001, 0] }, { ...first, w: [1.0000001, 1.0000001, 1.5] }, { ...first, g: 'sc' + 'circle:1' }, { ...first, t: 'ix' },
];
for (const l of variants) out.resolve.push({ link: fix(l), out: fix(D.resolve(doc, l)) });
// the cylinder's rim with a changed radius
for (const l of links.filter((q) => q.g.startsWith('so'))) for (const r of [l.r, l.r * 1.5, undefined]) out.resolve.push({ link: fix({ ...l, r }), out: fix(D.resolve(doc, { ...l, r })) });
// movement
for (const a of links.slice(0, 4)) {
  for (const mv of [V.translation([0.5, 0.25, 0]), V.rotation([0, 0, 1], 0.5, [1, 1, 0]), [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1]]) {
    const now = { ...a, m: V.mmul(mv, a.m), w: V.apply(mv, a.w) };
    const f = D.movement(doc, a, now);
    out.move.push({ was: fix(a), now: fix(now), pts: [[0, 0], [1000, 1000], [-5.5, 7.25]], out: f ? { key: f.key, pts: [[0, 0], [1000, 1000], [-5.5, 7.25]].map(([x, y]) => fix(f({ x, y }))) } : null });
  }
  out.move.push({ was: fix(a), now: fix({ ...a, d: 'x' }), out: null, none: true });
  out.move.push({ was: fix(a), now: fix({ ...a, p: [a.p[0] + 1, a.p[1], a.p[2]] }), out: null, none: true });
  out.move.push({ was: fix(a), now: fix({ ...a, t: 'i77' }), out: null, none: true });
}
for (const [p1, p2, zs] of [[{ x: 1000, y: 1000 }, { x: 3000, y: 2000 }, []], [{ x: 1000, y: 1000 }, { x: 3000, y: 2000 }, [0, 1500]], [{ x: 5000, y: 1000 }, { x: 5000, y: 2000 }, [500, 2000]], [{ x: 9, y: 9 }, { x: 1000, y: 1000 }, []]])
  out.tie.push({ p1, p2, zs, out: fix(D.tieNew(doc, { p1, p2 }, zs)) });
out.tie.push({ nop: 1, out: fix(D.tieNew(doc, { p1: { x: 1000, y: 1000 } })) });
for (const g of ['sv1', 'se2:m', 'sc1', 'so3', 'sp', 'sx', 'xs', '', 'sv', null, undefined, 5]) out.links.push({ solidLink: g === undefined ? null : g, out: D.solidLink(g) });
// blocks
const blocks = new Map();
blocks.set('A', { base: { x: 1, y: 2 }, entities: [], solids: [{ type: 'POLYLINE_PFACE', mesh: { vertices: [0, 0, 0, 10, 0, 0, 10, 10, 0, 0, 10, 5], faces: [[1, 2, 3, 4], [1, 2, 3]] } }] });
blocks.set('B', { entities: [{ type: 'insert', block: 'A', x: 100, y: 0, rot: 0.5, sx: 2, sy: 3 }, { type: 'insert', block: 'C', x: 0, y: 0 }, { type: 'line' }, { type: 'insert', block: 'MISSING' }] });
blocks.set('C', { entities: [{ type: 'insert', block: 'B', x: 1, y: 1 }] });
blocks.set('E', { entities: [], solids: [] });
blocks.set('F', { entities: [{ type: 'insert', block: 'E' }] });
blocks.set('G', { solids: [{ type: 'X' }, { type: 'POLYLINE_MESH', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0], m: 2, n: 2, flags: 0 } }, { acis: 'x' }] });
blocks.set('S', { entities: [], solids: [{ type: 'POLYLINE_PFACE', mesh: { vertices: [0, 0, 0, 1e-20, 0, 0, 0, 1, 0], faces: [[1, 2, 3]] } }] });
const get = (n) => blocks.get(n);
const ents = [{ type: 'insert', block: 'A', x: 10, y: 20, rot: 0.3, sx: 1.5, sy: -1 }, { type: 'insert', block: 'B', x: 5, y: 5 }, { type: 'insert', block: 'A', x: 0, y: 0, sx: 0 }, { type: 'insert', block: 'C' }, { type: 'insert', block: 'E' }, { type: 'insert', block: 'F' }, { type: 'insert', block: 'G' }, { type: 'insert', block: 'MISSING' }, { type: 'line' }, null, { type: 'insert', block: 'S', x: 3, y: 4 }];
ents.forEach((e) => {
  let r;
  try { r = D.blockSolidPoints(e, { get }); } catch (err) { r = 'throws'; }
  out.block.push({ e: fix(e), pts: fix(r) });
});
// blockPoint (the reader is not loaded in node: the point is kept)
const bp = [[ents[0], [1, 2]], [ents[0], [0, 0]], [ents[1], [3, 4]], [ents[2], [1, 1]], [ents[7], [1, 1]], [ents[0], null], [ents[4], [1, 1]]];
out.blockPoint = bp.map(([e, p]) => { let r; try { r = D.blockPoint(e, p, { get }); } catch { r = 'throws'; } return { e: fix(e), p, out: fix(r) }; });
out.blocks = Object.fromEntries(blocks);
console.log(JSON.stringify(out));
