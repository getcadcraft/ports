// Oracle for geom_snap.rs and block_box.rs (geom.js, CadCraft 0.17.0):
//   node geom_more_oracle.mjs <0.17.0 app dir> > data/geom_more_oracle.json
// geom.js is loaded through a copy with an `export {...}` line added, so its inner functions can be called; the inputs are recorded
// in the output, the Rust test reads them from there.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const APP = process.argv[2];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'gm-'));
let src = fs.readFileSync(path.join(APP, 'geom.js'), 'utf8').replace(/from '\.\//g, `from '${APP}/`);
src += '\nexport { footOnLine, diameterEnds, nearestTo, perpPair, tanPerp, deferPerp, centreOfRing, loopArea2, loopInside, similarityScale, minStretch, blockBox, boxGrid, boxDist, distInsert, dimExtTest };\n';
fs.writeFileSync(path.join(tmp, 'g.mjs'), src);
const G = await import(path.join(tmp, 'g.mjs'));
const fx = (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v);
const J = (o) => JSON.parse(JSON.stringify(o, fx));
const P = (x, y) => ({ x, y });
const out = {};

// ---- deferred snaps ----
const L1 = { k: 'L', x1: 0, y1: 0, x2: 10, y2: 0 }, L2 = { k: 'L', x1: 0, y1: 5, x2: 10, y2: 5 }, L3 = { k: 'L', x1: 0, y1: 0, x2: 10, y2: 10 }, L0 = { k: 'L', x1: 1, y1: 1, x2: 1, y2: 1 };
const A1 = { k: 'A', cx: 20, cy: 0, r: 5 }, A2 = { k: 'A', cx: 0, cy: 20, r: 3 }, A3 = { k: 'A', cx: 20, cy: 0, r: 2 };
const pieces = { L1, L2, L3, L0, A1, A2, A3 };
const pers = { L1: { c: L1, near: P(3, 1) }, L2: { c: L2, near: P(7, 4) }, L3: { c: L3, near: P(4, 6) }, L0: { c: L0, near: P(1, 1) }, A1: { c: A1, near: P(24, 1) }, A2: { c: A2, near: P(1, 22) }, A3: { c: A3, near: P(19, 0.5) } };
const circ = (c) => ({ cx: c.cx, cy: c.cy, r: c.r });
const tans = { A1: { c: circ(A1), near: P(24, 1) }, A2: { c: circ(A2), near: P(1, 22) }, A3: { c: circ(A3), near: P(19, 0.5) } };
const pts = [P(0, 0), P(3, 4), P(-5, 2), P(12, -3), P(20, 0), P(18, 3), P(1, 1), P(0.5, 20.5), P(30, 30)];
out.footOnLine = [];
for (const [n, c] of Object.entries(pieces)) if (c.k === 'L') for (const q of pts) out.footOnLine.push({ piece: n, q, r: G.footOnLine(q, c) });
out.diameterEnds = [];
for (const n of ['A1', 'A2']) for (const [ux, uy] of [[1, 0], [0, 2], [3, 4], [0, 0], [1e-12, 0], [-1, -1]]) out.diameterEnds.push({ c: n, ux, uy, r: G.diameterEnds(pieces[n], ux, uy) });
out.nearestTo = [[[], P(0, 0)], [[P(1, 1)], P(0, 0)], [[P(1, 1), P(-1, -1), P(2, 2)], P(0, 0)], [[P(3, 0), P(0, 3)], P(1, 1)], [[P(5, 5), P(1, 1), P(5, 5)], P(1, 1)]].map(([list, q]) => ({ list, q, r: G.nearestTo(list, q) }));
out.perpFoot = [];
for (const [n, per] of Object.entries(pers)) for (const q of pts) out.perpFoot.push({ per: n, q, r: G.perpFoot(per, q) });
out.perpPair = [];
for (const a of Object.keys(pers)) for (const b of Object.keys(pers)) out.perpPair.push({ a, b, r: G.perpPair(pers[a], pers[b]) });
out.tanPerp = [];
for (const t of Object.keys(tans)) for (const b of Object.keys(pers)) out.tanPerp.push({ t, per: b, r: G.tanPerp(tans[t], pers[b]) });
const ends = {};
for (const [n, per] of Object.entries(pers)) ends['per' + n] = { per };
for (const [n, tan] of Object.entries(tans)) ends['tan' + n] = { tan };
out.resolveDeferred = [];
const withPt = (e, q) => ({ ...e, ...q });
for (const f of Object.keys(ends)) {
  for (const o of Object.keys(ends)) out.resolveDeferred.push({ first: f, other: o, otherPt: P(2, 3), r: G.resolveDeferred(ends[f], withPt(ends[o], P(2, 3))) });
  for (const q of [P(2, 3), P(20, 10), P(0, 0), P(21, 1)]) out.resolveDeferred.push({ first: f, other: null, otherPt: q, r: G.resolveDeferred(ends[f], q) });
}
out.deferPerp = [];
const prm = [L1, L3, A1, { k: 'A', cx: 20, cy: 0, r: 5, a0: 0, a1: 1.5 }].map((p) => (p.k === 'A' ? { a0: 0, a1: 6.283185307179586, ...p } : p));
for (const p of prm) for (const [q, r] of [[P(3, 1), 2], [P(3, 1), 0.5], [P(24, 1), 2], [P(100, 100), 5]]) { const o = []; G.deferPerp(o, p, q, r); out.deferPerp.push({ p, q, r, out: o }); }
const infl = { x: 1, y: 2, dx: 0.6, dy: 0.8 };
{ const o = []; G.deferPerp(o, { k: 'L', x1: 1 - 1e9 * 0.6, y1: 2 - 1e9 * 0.8, x2: 1 + 1e9 * 0.6, y2: 2 + 1e9 * 0.8, inf: true }, P(3, 3.6), 2, infl); out.deferPerp.push({ p: null, line: infl, q: P(3, 3.6), r: 2, out: o }); }
out.pieces = pieces; out.pers = pers; out.tans = tans; out.pts = pts;

// ---- centres ----
const polys = {
  square: { type: 'poly', closed: true, pts: [P(0, 0), P(10, 0), P(10, 10), P(0, 10)] },
  squareCW: { type: 'poly', closed: true, pts: [P(0, 0), P(0, 10), P(10, 10), P(10, 0)] },
  bulgeBig: { type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: 0.7 }, P(10, 0), P(10, 10), P(0, 10)] },
  bulgeNeg: { type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: -0.4 }, P(10, 0), { x: 10, y: 10, b: 1 }, P(0, 10)] },
  bulgeSmall: { type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: 0.0005 }, P(10, 0), { x: 10, y: 10, b: -0.0003 }, P(0, 10)] },
  twoArcs: { type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: 1 }, { x: 10, y: 0, b: 1 }] },
  far: { type: 'poly', closed: true, pts: [P(1e7, 1e7), P(1e7 + 4, 1e7), P(1e7 + 4, 1e7 + 3)] },
  L: { type: 'poly', closed: true, pts: [P(0, 0), P(2, 0), P(2, 1), P(1, 1), P(1, 2), P(0, 2)] },
  open: { type: 'poly', closed: false, pts: [P(0, 0), P(10, 0), P(10, 10)] },
  line2: { type: 'poly', closed: true, pts: [P(0, 0), P(10, 0)] },
  one: { type: 'poly', closed: true, pts: [P(0, 0)] },
  collinear: { type: 'poly', closed: true, pts: [P(0, 0), P(5, 0), P(10, 0)] },
  notPoly: { type: 'circle', cx: 0, cy: 0, r: 1 },
};
out.geometricCentre = Object.fromEntries(Object.entries(polys).map(([n, e]) => [n, null]));
out.polys = polys;
out.geometricCentre = {};
for (const [n, e] of Object.entries(polys)) out.geometricCentre[n] = G.geometricCentre(e);
const ents = {
  ...polys,
  circle: { type: 'circle', cx: 5, cy: 5, r: 3 },
  arc: { type: 'arc', cx: 0, cy: 0, r: 4, a0: 0, a1: 1.5 },
  ellipse: { type: 'ellipse', cx: 3, cy: 4, mx: 5, my: 0, ratio: 0.5, t0: 0, t1: 0 },
  text: { type: 'text', x: 0, y: 0, h: 2, s: 'ab' }, point: { type: 'point', x: 1, y: 1 }, xline: { type: 'xline', x: 0, y: 0, dx: 1, dy: 0 },
  line: { type: 'line', x1: 0, y1: 0, x2: 10, y2: 0 },
};
const kindSets = [['gcen'], ['cen'], ['gcen', 'cen'], ['end'], []];
const cueQ = { square: P(5, 0.2), squareCW: P(10, 5), bulgeBig: P(5, -2.5), L: P(1.5, 1.2), open: P(5, 0.1), circle: P(8, 5.5), arc: P(2.8, 2.9), ellipse: P(8, 4), text: P(0, 0), point: P(1, 1), xline: P(3, 0), line: P(3, 0.1), far: P(1e7 + 2, 1e7 + 1.5) };
out.centreCue = [];
for (const [n, q] of Object.entries(cueQ)) for (const ks of kindSets) out.centreCue.push({ ent: n, q, r: 1, kinds: ks, res: G.centreCue(ents[n], q, 1, new Set(ks), null) });
out.ents = ents; out.cueQ = cueQ;

// ---- loops, outlines, small ones ----
const sq = (x, y, s) => [x, y, x + s, y, x + s, y + s, x, y + s];
const rev = (l) => { const r = []; for (let i = l.length - 2; i >= 0; i -= 2) r.push(l[i], l[i + 1]); return r; };
out.loopSets = [
  [sq(0, 0, 10)], [rev(sq(0, 0, 10))], [sq(0, 0, 10), sq(2, 2, 3)], [rev(sq(0, 0, 10)), rev(sq(2, 2, 3))], [sq(0, 0, 10), sq(2, 2, 6), sq(3, 3, 2)],
  [sq(0, 0, 4), sq(10, 10, 4)], [sq(0, 0, 10), [1, 1, 2, 2]], [], [[0, 0, 1, 1]], [sq(0, 0, 10), sq(5, 5, 10)], [sq(0, 0, 10), sq(0, 0, 10)],
];
out.nonzeroLoops = out.loopSets.map((ls) => G.nonzeroLoops(ls));
out.loopArea2 = out.loopSets.flat().map((l) => G.loopArea2(l));
out.loopInside = [[sq(0, 0, 10), 5, 5], [sq(0, 0, 10), 11, 5], [sq(0, 0, 10), 0, 0], [sq(0, 0, 10), 10, 10], [sq(0, 0, 10), 5, 10], [[0, 0, 1, 1], 0.5, 0.5], [[], 0, 0]].map(([l, x, y]) => ({ l, x, y, r: G.loopInside(l, x, y) }));
const so = [
  [[0, 0], [10, 0], [10, 10], [0, 10]], [[0, 0], [10, 0], [0, 10], [10, 10]], [[0, 0], [10, 0], [10, 10]], [[0, 0], [10, 0], [10, 10], [10, 10]], [[0, 0], [10, 0]],
  [[0, 0], [10, 0], undefined, [5, 5]], [[0, 0], [10, 10], [10, 0], [0, 10]], [[0, 0], [10, 10], [0, 10], [10, 0]],
];
out.solidOutline = so.map((p) => ({ p: p.map((q) => q || null), r: G.solidOutline(p) }));
out.vp = [];
for (const [dc, t, tw] of [[P(1, 2), P(10, 20), 0], [P(1, 2), P(10, 20), 0.5], [null, null, 0.3], [P(3, 4), undefined, -1.2], [{ x: 'a', y: 2 }, P(1, 1), 0.1]]) out.vp.push({ dc, t, tw, model: G.vpModelCentre(dc, t, tw), dcs: G.vpDcsCentre(5, 7, tw) });
const blk = (d) => ({ dyn: d });
out.attdef = [[blk({ ad: [0, 1, 2], shown: [true, false, true] }), 0], [blk({ ad: [0, 1, 2], shown: [true, false, true] }), 1], [blk({ ad: [2, 1], shown: [true, false, false] }), 0], [blk({ ad: [1.5], shown: [false, false] }), 0], [blk({ ad: [0], shown: 'no' }), 0], [blk({}), 0], [{}, 0], [null, 0], [blk({ ad: [0, 5], shown: [false] }), 1]]
  .map(([b, j]) => ({ blk: b, j, r: G.attdefHidden(b, j) }));
const mats = [[1, 0, 0, 1, 0, 0], [2, 0, 0, 2, 5, 5], [0, 1, -1, 0, 0, 0], [1, 0, 0, -1, 0, 0], [1, 0, 0, 3, 0, 0], [0, 0, 0, 0, 0, 0], [1, 1, 0, 1, 0, 0], [2, 0, 0, 0, 0, 0], [0.5, 0.5, -0.5, 0.5, 1, 1], [1, 2, 3, 4, 0, 0]];
out.mats = mats.map((m) => ({ m, sim: G.similarityScale(m), min: G.minStretch(m) }));

// ---- blocks ----
const T = (x, y, s) => ({ type: 'text', x, y, h: 2, s, rot: 0, ha: 'left', va: 'baseline', wf: 1 });
const ln = (a, b, c, d) => ({ type: 'line', x1: a, y1: b, x2: c, y2: d, layer: '0' });
const ins = (block, x, y, o = {}) => ({ type: 'insert', block, x, y, sx: 1, sy: 1, rot: 0, ...o });
const blocks = {
  A: { name: 'A', base: P(0, 0), entities: [ln(0, 0, 10, 0), { type: 'circle', cx: 5, cy: 5, r: 3 }, { type: 'arc', cx: 0, cy: 0, r: 8, a0: 0.2, a1: 1.7 }, { type: 'poly', closed: false, pts: [{ x: 0, y: 8, b: 0.5 }, P(6, 9), P(9, 14)] }, T(2, 1, 'AB')] },
  ATT: { name: 'ATT', base: P(1, 1), entities: [ln(0, 0, 4, 0), ln(4, 0, 4, 3)], attdefs: [{ tag: 'T', x: 1, y: 1, h: 1.5, def: 'hello', constant: true }] },
  B: { name: 'B', base: P(2, 2), entities: [ins('A', 20, 0, { rot: 0.5, sx: 2, sy: 2 }), ln(0, 0, 0, 30), ins('A', 0, 20, { sx: -1 })] },
  C: { name: 'C', base: P(0, 0), entities: [ins('B', 100, 100, { rot: 1, sy: 3 }), ins('A', 200, 0, { sx: 0 }), ins('MISSING', 5, 5), { type: 'ellipse', cx: 0, cy: 0, mx: 5, my: 2, ratio: 0.5, t0: 0, t1: 0 }] },
  E: { name: 'E', base: P(0, 0), entities: [] },
};
const big = [];
let seed = 7; const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
for (let i = 0; i < 700; i++) { const x = rnd() * 300, y = rnd() * 300; big.push(ln(x, y, x + rnd() * 4, y + rnd() * 4)); }
big.push({ type: 'circle', cx: 150, cy: 150, r: 40 }, { type: 'arc', cx: 50, cy: 250, r: 30, a0: 0, a1: 3 }, ins('A', 280, 280, { rot: 0.4 }), ln(-100, -100, 400, 400));
blocks.BIG = { name: 'BIG', base: P(10, 10), entities: big };
const bmap = new Map(Object.entries(blocks));
const inserts = {
  ins1: ins('A', 3, 4, { rot: 0.3 }), ins2: ins('B', 50, 10, { rot: 0.7, sx: 1.5, sy: 1.5 }), ins3: ins('C', -20, 5), ins4: ins('BIG', 0, 0, { rot: 0.2, sx: 2, sy: 2 }),
  ins5: ins('BIG', 5, 5, { sx: 1, sy: 2 }), ins6: ins('ATT', 10, 10, { attrs: { T: 'x' } }), ins7: ins('MISSING', 0, 0), ins8: ins('E', 7, 7), ins9: ins('A', 0, 0, { sx: 1, sy: 0 }),
  ins10: ins('B', 0, 0, { rot: Math.PI / 2 }), ins11: ins('BIG', 0, 0, { rot: Math.PI / 2, sx: 0.5, sy: 0.5 }),
};
const qs = [P(0, 0), P(5, 5), P(30, 40), P(-50, 20), P(120, 300), P(200, 100), P(1000, 1000), P(15, 15), P(150, 150), P(60, 12), P(280, 290), P(-300, -300)];
const sumPrims = (ps) => {
  const o = { n: ps.length, L: 0, A: 0, box: 0, dext: 0, full: 0, sum: 0 };
  for (const p of ps) { if (p.k === 'L') { o.L++; o.sum += p.x1 + p.y1 + p.x2 + p.y2; } else { o.A++; o.sum += p.cx + p.cy + p.r + p.a0 + p.a1; } if (p.box) o.box++; if (p.dext) o.dext++; if (p.full) o.full++; }
  return o;
};
out.blocks = blocks; out.inserts = inserts; out.qs = qs;
out.distInsert = {};
out.primsNear = {};
out.bounds = {};
for (const [n, e] of Object.entries(inserts)) {
  out.distInsert[n] = qs.map((q) => G.distInsert(e, q, bmap, Infinity, 0));
  out.primsNear[n] = [[P(5, 5), 3], [P(30, 40), 10], [P(150, 150), 50], [P(1000, 1000), 5], [P(0, 0), 100]].map(([q, r]) => sumPrims(SG_primsNear(e, bmap, q, r)));
  const gen = G.entityBoundsSteps(e, bmap); let st; do { st = gen.next(); } while (!st.done);
  out.bounds[n] = { steps: st.value, plain: G.entityBounds(e, bmap) };
}
function SG_primsNear(e, b, q, r) { return G.primsNear(e, b, q, r); }
out.blockBox = {};
for (const [n, b] of Object.entries(blocks)) {
  const bb = G.blockBox(b, bmap, 0);
  const grid = bb ? G.boxGrid(bb) : null;
  const bx = (x) => x && ({ minX: x.minX, minY: x.minY, maxX: x.maxX, maxY: x.maxY });
  out.blockBox[n] = bb && { boxes: bb.boxes.map(bx), all: bx(bb.all), extBoxes: bb.extBoxes.map(bx), ext: bx(bb.ext), children: G.blockChildBoxes(b, bmap)?.length ?? null, extents: bx(G.blockExtents(b, bmap)),
    grid: grid && { nx: grid.nx, ny: grid.ny, cw: grid.cw, ch: grid.ch, x0: grid.x0, y0: grid.y0, loose: grid.loose, cells: Array.from(grid.cells, (c) => (c ? c.length : 0)) } };
}
out.boxDist = [[{ minX: 0, minY: 0, maxX: 10, maxY: 10 }, P(5, 5)], [{ minX: 0, minY: 0, maxX: 10, maxY: 10 }, P(15, 5)], [{ minX: 0, minY: 0, maxX: 10, maxY: 10 }, P(-3, -4)], [{ minX: 5, minY: 5, maxX: 1, maxY: 1 }, P(0, 0)], [null, P(0, 0)]]
  .map(([b, q]) => ({ b, q, r: G.boxDist(b, q) }));

// ---- a dimension's extension lines (dimExtTest) through prims ----
const imp = { name: 'DIMB', base: P(0, 0), entities: [ln(0, 0, 0, 12), ln(10, 0, 10, 12), ln(0, 11, 10, 11), ln(-1, -1, -1, 5), { ...ln(3, 3, 3, 8), role: 'ext1' }, { ...ln(4, 3, 4, 8), role: 'dim' }, { type: 'text', x: 5, y: 12, h: 2, s: '10', rot: 0, ha: 'center', va: 'bottom', wf: 1 }] };
bmap.set('DIMB', imp); blocks.DIMB = imp;
const dims = {
  imported: { type: 'dim', kind: 'linear', p1: P(0, 0), p2: P(10, 0), loc: P(5, 11), rot: 0, block: 'DIMB' },
  importedAligned: { type: 'dim', kind: 'aligned', p1: P(0, 0), p2: P(10, 0), loc: P(5, 11), block: 'DIMB' },
  importedAngular: { type: 'dim', kind: 'angular', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(5, 5), block: 'DIMB' },
  importedRadius: { type: 'dim', kind: 'radius', c: P(0, 0), p1: P(10, 0), block: 'DIMB' },
};
out.dims = dims; out.dimPrims = {};
for (const [n, e] of Object.entries(dims)) out.dimPrims[n] = G.prims(e, bmap).map((p) => ({ k: p.k, box: !!p.box, dext: !!p.dext, s: p.k === 'L' ? p.x1 + p.y1 + p.x2 + p.y2 : p.cx + p.cy + p.r }));
console.log(JSON.stringify(J(out)));
