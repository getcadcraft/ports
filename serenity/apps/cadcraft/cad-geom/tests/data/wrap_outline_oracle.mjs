// CC_APP=<the 0.17.0 app/ folder> node wrap_outline_oracle.mjs > wrap_outline_oracle.json
// Runs app/wrap-outline.js (outlines in the four modes, sides, convexOutline) of CadCraft 0.17.0 over small drawings, hostile ones too.
const A = process.env.CC_APP || 'app';
const W = await import(A + '/wrap-outline.js');
const { Doc } = await import(A + '/doc.js');
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const L = (x1, y1, x2, y2) => ({ type: 'line', layer: '0', x1, y1, x2, y2 });
const rect = (x, y, w, h) => ({ type: 'poly', layer: '0', closed: true, pts: [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }] });
const C = (cx, cy, r) => ({ type: 'circle', layer: '0', cx, cy, r });
const AR = (cx, cy, r, a0, a1) => ({ type: 'arc', layer: '0', cx, cy, r, a0, a1 });
const open = (pts) => ({ type: 'poly', layer: '0', closed: false, pts: pts.map(([x, y, b]) => ({ x, y, ...(b ? { b } : {}) })) });
const T = { type: 'text', layer: '0', x: 1, y: 1, h: 2, text: 'hi' };
const sets = {
  one_rect: [rect(0, 0, 10, 5)],
  two_rects_apart: [rect(0, 0, 10, 5), rect(20, 0, 5, 5)],
  overlap: [rect(0, 0, 10, 10), rect(5, 5, 10, 10)],
  nested: [rect(0, 0, 20, 20), rect(5, 5, 5, 5)],
  circle: [C(0, 0, 5)],
  circles2: [C(0, 0, 5), C(8, 0, 5)],
  circle_line: [C(0, 0, 5), L(-10, 0, 10, 0)],
  lines_box: [L(0, 0, 10, 0), L(10, 0, 10, 10), L(10, 10, 0, 10), L(0, 10, 0, 0)],
  lines_open: [L(0, 0, 10, 0), L(10, 0, 10, 10)],
  bridge: [rect(0, 0, 5, 5), rect(10, 0, 5, 5), L(5, 2.5, 10, 2.5)],
  gap_two: [L(0, 0, 10, 0), L(10, 0, 5, 8), L(5, 8, 0, 0), L(5, 8, 5, 20), L(5, 20, 12, 12), L(12, 12, 10, 0)],
  arcs: [AR(0, 0, 5, 0, Math.PI), L(-5, 0, 5, 0)],
  bulge: [open([[0, 0, 1], [10, 0], [10, 8]]), L(10, 8, 0, 0)],
  with_text: [rect(0, 0, 4, 4), T, { type: 'point', layer: '0', x: 9, y: 9 }],
  text_only: [T],
  far: [rect(1e6, 1e6, 10, 5), rect(1e6 + 5, 1e6 + 2, 10, 5)],
  neg: [rect(-30, -20, 10, 10), C(-12, -8, 3)],
  single_line: [L(0, 0, 10, 0)],
  point_line: [L(1, 1, 1, 1)],
  diag: [L(0, 0, 10, 10), L(0, 10, 10, 0)],
  three_lines: [L(0, 0, 4, 0), L(1, 3, 6, 3), L(2, 6, 8, 5)],
  hostile: [L(0, 0, 5, 1), rect(0, 0, 1e300, 1)],
  huge: [L(-1e300, 0, 1e300, 1)],
  insert: [{ type: 'insert', layer: '0', block: 'B', x: 5, y: 5 }, rect(0, 0, 3, 3)],
  empty: [],
};
const blocks = [{ name: 'B', base: { x: 0, y: 0 }, entities: [L(0, 0, 4, 0), L(4, 0, 4, 4), L(4, 4, 0, 4), L(0, 4, 0, 0)] }];
const doc = new Doc();
doc.load({ layers: [{ name: '0' }], entities: [], blocks });
const out = { cases: [], hull: [], sides: [] };
const runs = [['tight', 0], ['gaps', 0], ['hull', 0], ['distance', 1], ['distance', 2.5], ['distance', 0], ['distance', -1], ['distance', NaN], ['distance', Infinity], ['distance', 0.001], ['bogus', 0]];
for (const [name, ents] of Object.entries(sets)) {
  const es = ents.filter((e) => e && typeof e === 'object');
  for (const [mode, dist] of runs) {
    let r;
    try { r = W.outlines(es.map((e) => ({ ...e })), { mode, dist, blocks: doc.blocks }); } catch (e) { r = { threw: String(e.message) }; }
    out.cases.push({ set: name, mode, dist: norm(dist), r: norm(r) });
  }
}
// convexOutline on point lists
const clouds = [[[0, 0], [1, 0], [0, 1]], [[0, 0], [1, 0], [2, 0]], [[0, 0], [4, 0], [4, 4], [0, 4], [2, 2], [2, 0], [4, 2]], [[0, 0]], [[0, 0], [0, 0], [0, 0]],
  [[0, 0], [1e-12, 5], [2, 0], [1, 1]], [[3, 3], [1, 1], [2, 2], [3, 1], [1, 3]], [[0, 0], [1, 0], [1, 1], [0, 1], [0.5, 0.5], [1e-10, 0.5]]];
for (const c of clouds) out.hull.push({ pts: c, r: norm(W.convexOutline(c)) });
// sides
const src = [{ k: 'L', x1: 0, y1: 0, x2: 10, y2: 0 }, { k: 'A', cx: 0, cy: 0, r: 5, a0: 0, a1: 1.5 }, { k: 'A', cx: 3, cy: 3, r: 2, a0: 0, a1: 6.283185307179586 }, { k: 'L', x1: 1, y1: 1, x2: 1, y2: 1 }, { k: 'A', cx: 0, cy: 0, r: 0.5, a0: 1, a1: 2 }];
for (const d of [0.1, 1, 2, 7]) out.sides.push({ d, r: norm(W.sides(src, d)) });
out.src = src; out.sets = sets; out.blocks = blocks;
console.log(JSON.stringify(out));
