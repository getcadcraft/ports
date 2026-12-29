// CC_APP=<a folder holding the 0.17.0 app/ modules, with walk.js and drawing-content.js copied and given `export { mm2, pdfOut, tooSmall };` / `export { checkNoLoop };`; the rest symlinked> node walk_reasoned_oracle.mjs > walk_reasoned_oracle.json
const A = process.env.CC_APP || '.';
const W = await import(A + '/walk.js');
const C = await import(A + '/drawing-content.js');
const { Doc } = await import(A + '/doc.js');
const { prims } = await import(A + '/geom.js');
const num = (x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x);
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => num(x)));
const out = { mm2: [], pdf: [], small: [], loop: [] };
// mm2
const ents = [
  { type: 'line', x1: 0, y1: 0, x2: 3, y2: 4 },
  { type: 'circle', cx: 1, cy: 2, r: 3 },
  { type: 'arc', cx: 0, cy: 0, r: 5, a0: 0.3, a1: 2.1 },
  { type: 'poly', closed: false, pts: [{ x: 0, y: 0, b: 1 }, { x: 4, y: 0 }, { x: 4, y: 3 }] },
  { type: 'ellipse', cx: 1, cy: 1, rx: 4, ry: 2, rot: 0.5 },
];
const mats = [null, [2, 0, 0, 2, 1, 1], [0, 1, -1, 0, 5, -2], [1, 0, 0, -1, 0, 0], [-1, 0, 0, 1, 3, 3], [2, 0, 0, 0.5, 0, 0], [1, 0.5, 0, 1, 0, 0], [0, 0, 0, 0, 0, 0]];
const pj = (p) => ({ ...p });
for (const e of ents) for (const m of mats) {
  let r; try { r = W.mm2(prims(e, null), m).map(pj); } catch (x) { r = 'err'; }
  out.mm2.push({ e, m, r: norm(r) });
}
// pdfOut
const sq = [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 3 }, { x: 0, y: 3 }];
const pdfs = [
  { file: 'a.pdf', page: 2, w: 595, h: 842, clipped: 1, fade: 90, contrast: 'x', layers: 5 },
  { file: 'b.pdf', page: 1, w: 10, h: 20, fade: 50, contrast: 70, layers: { A: 1 }, mono: true },
  { file: 'c.pdf', page: 1, w: 10, h: 20, fade: -5, contrast: NaN, layers: [1] },
  { file: 'd.pdf', fade: 'x', layers: null, mono: 0, clipped: '' },
  { file: 'e.pdf', page: 3, fade: 80, contrast: 0, layers: {} },
  { file: 'f.pdf', fade: Infinity, contrast: Infinity },
];
const pms = [null, [1, 0, 0, 1, 10, 0], [0, 2, -2, 0, 1, 1]];
for (const p of pdfs) for (const m of pms) for (const o of [undefined, { alpha: 0.5 }, { alpha: 0 }, {}]) {
  const e = { type: 'poly', closed: true, pts: sq, pdf: p };
  out.pdf.push({ e, m, o: o ?? null, r: norm(W.pdfOut(e, m, o)) });
}
// tooSmall
const L = (x1, y1, x2, y2) => ({ type: 'line', layer: '0', x1, y1, x2, y2 });
const doc = new Doc();
const blocks = [
  { name: 'B', base: { x: 0, y: 0 }, entities: [L(0, 0, 1, 1)] },
  { name: 'E', base: { x: 0, y: 0 }, entities: [] },
  { name: 'W', base: { x: 0, y: 0 }, entities: [L(0, 0, 10, 0.1)] },
  { name: 'N', base: { x: 0, y: 0 }, entities: [{ type: 'insert', layer: '0', block: 'B', x: 5, y: 5 }] },
  { name: 'C', base: { x: 0, y: 0 }, entities: [{ type: 'circle', layer: '0', cx: 0, cy: 0, r: 2 }] },
  { name: 'P', base: { x: 0, y: 0 }, entities: [L(0, 0, 0, 0)] },
];
doc.load({ layers: [], entities: [], blocks });
const cms = [[1, 0, 0, 1, 0, 0], [2, 0, 0, 2, 0, 0], [0, 1, -1, 0, 0, 0], [0.5, 0, 0, 0.5, 9, 9], [0, 0, 0, 0, 0, 0], [1, 1, 0, 1, 0, 0]];
for (const b of blocks) for (const m of cms) for (const cull of [0, 0.5, 1, 2, 3, 4, 100]) {
  out.small.push({ b: b.name, m, cull, r: W.tooSmall(doc, doc.blocks.get(b.name), m, cull) });
}
// checkNoLoop
const ins = (b) => ({ type: 'insert', block: b, x: 0, y: 0 });
const ld = new Doc();
ld.load({ layers: [], entities: [], blocks: [
  { name: 'A', base: { x: 0, y: 0 }, entities: [ins('B')] },
  { name: 'B', base: { x: 0, y: 0 }, entities: [ins('C'), ins('A')] },
  { name: 'C', base: { x: 0, y: 0 }, entities: [] },
  { name: 'D', base: { x: 0, y: 0 }, entities: [ins('C'), ins('Missing')] },
  { name: 'S', base: { x: 0, y: 0 }, entities: [ins('S')] },
  { name: 'T', base: { x: 0, y: 0 }, entities: [ins('U'), ins('U')] },
  { name: 'U', base: { x: 0, y: 0 }, entities: [ins('V'), { type: 'insert' }, { type: 'line', x1: 0, y1: 0, x2: 1, y2: 1 }] },
  { name: 'V', base: { x: 0, y: 0 }, entities: [] },
] });
for (const n of ['A', 'B', 'C', 'D', 'S', 'T', 'U', 'V', 'Nope']) {
  let r = null; try { C.checkNoLoop(ld, n); } catch (e) { r = { msg: e.message, block: e.block }; }
  out.loop.push({ n, r });
}
console.log(JSON.stringify(out));
