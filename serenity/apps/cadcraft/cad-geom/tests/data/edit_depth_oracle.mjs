// CC_APP=<the 0.17.0 app/ folder> node edit_depth_oracle.mjs > edit_depth_oracle.json
// Runs app/edit-depth.js (sideOf, extrimPlan, offsetGap, offsetBoth, quickMeasure, quickGhosts) of CadCraft 0.17.0.
const A = process.env.CC_APP || 'app';
const E = await import(A + '/edit-depth.js');
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const safe = (f) => { try { return norm(f()); } catch (e) { return { threw: String(e.message).slice(0, 60) }; } };
let nid = 0;
const L = (x1, y1, x2, y2, o = {}) => ({ type: 'line', id: ++nid, layer: '0', x1, y1, x2, y2, ...o });
const C = (cx, cy, r) => ({ type: 'circle', id: ++nid, layer: '0', cx, cy, r });
const AR = (cx, cy, r, a0, a1) => ({ type: 'arc', id: ++nid, layer: '0', cx, cy, r, a0, a1 });
const P = (pts, o = {}) => ({ type: 'poly', id: ++nid, layer: '0', closed: false, pts: pts.map(([x, y, b]) => ({ x, y, ...(b ? { b } : {}) })), ...o });
const out = { side: [], extrim: [], gap: [], both: [], quick: [], ghosts: [] };
// sideOf and extrimPlan
const edges = {
  vline: L(5, -10, 5, 10), circle: C(5, 0, 3), rect: P([[2, -3], [8, -3], [8, 3], [2, 3]], { closed: true }), arc: AR(5, 0, 4, 0.5, 2.6),
  open: P([[0, -5], [5, 0], [10, -5]]), xline: { type: 'xline', id: ++nid, layer: '0', x: 5, y: 0, dx: 0, dy: 1 }, ellipse: { type: 'ellipse', id: ++nid, layer: '0', cx: 5, cy: 0, mx: 4, my: 0, ratio: 0.5, t0: 0, t1: 6.283185307179586 },
  text: { type: 'text', id: ++nid, layer: '0', x: 0, y: 0, h: 1, s: 'x' },
};
const pts = [[1, 0], [9, 0], [5, 6], [5, -6], [5, 0], [0, 0], [6, 1], [20, 20]];
for (const [n, e] of Object.entries(edges)) for (const [x, y] of pts) out.side.push({ n, p: { x, y }, r: safe(() => E.sideOf(e, { x, y })) });
const targets = () => [L(-5, 0, 15, 0), L(-5, 3, 15, 3.5), L(0, -8, 4, 8), C(5, 0, 6), C(5, 0, 1), AR(5, 0, 6, 0, 3), P([[-3, -2], [14, -2], [14, 6]]), P([[0, 0], [12, 0], [12, 8], [0, 8]], { closed: true }),
  L(20, 20, 30, 30), { type: 'xline', id: ++nid, layer: '0', x: 0, y: 1, dx: 1, dy: 0 }, { type: 'ray', id: ++nid, layer: '0', x: 5, y: 2, dx: 1, dy: 0.2 }, { type: 'text', id: ++nid, layer: '0', x: 3, y: 1, h: 1, s: 'q' }];
const tg = targets();
out.targets = tg;
for (const [n, e] of Object.entries(edges)) for (const s of [{ x: 1, y: 0 }, { x: 9, y: 0 }, { x: 5, y: 8 }, { x: 5, y: 0 }]) {
  out.extrim.push({ n, s, r: safe(() => E.extrimPlan(tg.map((x) => ({ ...x })), e, s, null)) });
}
// offsetGap
const polys = {
  open3: P([[0, 0], [10, 0], [10, 10]]), open4: P([[0, 0], [10, 0], [10, 10], [0, 10]]), closed: P([[0, 0], [10, 0], [10, 10], [0, 10]], { closed: true }),
  tri: P([[0, 0], [10, 0], [5, 8]], { closed: true }), arcs: P([[0, 0, 0.5], [10, 0], [10, 10]]), zigzag: P([[0, 0], [5, 5], [10, 0], [15, 5]]), line: L(0, 0, 10, 0), circle: C(0, 0, 5),
  arc: AR(0, 0, 5, 0, 3), straight: P([[0, 0], [5, 0], [10, 0]]), degenerate: P([[0, 0], [0, 0], [4, 0]]), conc: P([[0, 0], [10, 0], [10, 10], [5, 10], [5, 5], [0, 5]], { closed: true }),
};
out.polys = polys;
for (const [n, e] of Object.entries(polys)) for (const g of [0, 1, 2, 3]) for (const [sx, sy] of [[3, -3], [3, 3], [20, 20], [-2, 4]]) for (const d of [1, 2.5, 0]) {
  out.gap.push({ n, g, s: { x: sx, y: sy }, d, r: safe(() => E.offsetGap(e, d, { x: sx, y: sy }, g)) });
}
for (const [n, e] of Object.entries({ ...polys, text: edges.text })) for (const g of [0, 1, 2]) for (const cap of ['none', 'flat', 'round']) for (const d of [1, 3, -1]) {
  out.both.push({ n, g, cap, d, r: safe(() => E.offsetBoth(e, d, g, cap)) });
}
// quick
const room = [L(0, 0, 20, 0), L(20, 0, 20, 12), L(20, 12, 0, 12), L(0, 12, 0, 0), C(10, 6, 2), L(5, 5, 8, 9), { type: 'text', id: ++nid, layer: '0', x: 1, y: 1, h: 1, s: 'x' }, P([[14, 2], [17, 2], [17, 4]])];
out.room = room;
for (const [x, y] of [[3, 3], [10, 6], [15, 10], [-5, -5], [1, 11], [10, 1]]) for (const ang of [0, 0.5, Math.PI / 2]) for (const reach of [Infinity, 6, 1]) {
  const cur = { x, y };
  const m = safe(() => E.quickMeasure(room, cur, { ang, reach }));
  out.quick.push({ cur, ang, reach: reach === Infinity ? 'inf' : reach, r: m });
  out.ghosts.push({ cur, ang, reach: reach === Infinity ? 'inf' : reach, r: safe(() => E.quickGhosts(E.quickMeasure(room, cur, { ang, reach }), cur, { h: 2, ang })) });
}
console.log(JSON.stringify(out));
