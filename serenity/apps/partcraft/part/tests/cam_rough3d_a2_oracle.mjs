// Oracle for the grid machinery of cam-rough3d.js (PartCraft 0.17.0), run unchanged under node: heightMax, distance2, isoLines2,
// simplify2, opened, levelsOf and the RoughGrid class.
//   node tests/cam_rough3d_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_rough3d_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, copy, rnd, finish } = await start(import.meta, process.argv);
const R = await copy('cam-rough3d.js', 'distance2, simplify2, opened, levelsOf, KEPT');
const T = await imp('cam-tools.js');
const arr = (a) => Array.from(a);
const sm = (a) => { const f = Array.from(a); const fin = f.filter(Number.isFinite); return { n: f.length, sum: fin.reduce((x, y) => x + y, 0), ninf: f.filter((v) => v === -Infinity).length, big: f.filter((v) => v >= 1e8).length, sample: f.filter((_, k) => k % 13 === 0) }; };
const r4 = (v) => Math.round(v * 1e4) / 1e4;
// meshes: a box, a sloped plate, a pyramid, a wall on edge, random triangles
const box = (x0, y0, z0, x1, y1, z1) => {
  const P = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const I = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
  return { positions: P, indices: I };
};
const join = (...ms) => { const P = [], I = []; for (const m of ms) { const o = P.length / 3; P.push(...m.positions); I.push(...m.indices.map((i) => i + o)); } return { positions: P, indices: I }; };
const pyramid = { positions: [2, 2, 0, 12, 2, 0, 12, 12, 0, 2, 12, 0, 7, 7, 9], indices: [0, 2, 1, 0, 3, 2, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4] };
const tri = { positions: [0, 0, 0, 10, 0, 3, 0, 10, 6], indices: [0, 1, 2] };
const wall = { positions: [3, 3, 0, 9, 3, 0, 9, 3, 5, 3, 3, 5], indices: [0, 1, 2, 0, 2, 3] };
const rt = (n) => { const P = [], I = []; for (let i = 0; i < n * 3; i++) { P.push(rnd() * 20 - 2, rnd() * 20 - 2, rnd() * 8); I.push(i); } return { positions: P, indices: I }; };
const meshes = { box: box(3, 4, 0, 9, 11, 5), pyramid, tri, wall, two: join(box(0, 0, 0, 4, 4, 2), box(8, 8, 1, 14, 14, 6)), r1: rt(12), r2: rt(30), empty: { positions: [], indices: [] }, far: box(100, 100, 0, 110, 110, 5) };
for (const [name, m] of Object.entries(meshes)) for (const [x0, y0, g, nx, ny] of [[-2, -2, 1, 20, 20], [0.3, -0.7, 0.5, 30, 34], [-1, -1, 2.5, 8, 9], [0, 0, 0.25, 12, 12]]) {
  run('heightMax', { name, mesh: m, x0, y0, g, nx, ny }, () => sm(R.heightMax({ positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) }, x0, y0, g, nx, ny)));
}
// distance2 and opened on random masks
for (let c = 0; c < 30; c++) {
  const nx = 3 + Math.floor(rnd() * 14), ny = 3 + Math.floor(rnd() * 14), dens = rnd();
  const Hm = Array.from({ length: nx * ny }, () => (rnd() < dens * 0.4 ? 1 : -Infinity));
  run('distance2', { nx, ny, Hm }, () => arr(R.distance2(Float64Array.from(Hm), nx, ny)));
  const mask = Array.from({ length: nx * ny }, () => (rnd() < 0.2 + dens * 0.7 ? 1 : 0));
  for (const r of [0.5, 1.5]) run('opened', { nx, ny, mask, r }, () => arr(R.opened(Uint8Array.from(mask), nx, ny, r)));
}
run('distance2', { nx: 1, ny: 1, Hm: ['$-Inf'] }, () => arr(R.distance2(Float64Array.from([-Infinity]), 1, 1)));
// isoLines2 on random fields and blobs
for (let c = 0; c < 24; c++) {
  const nx = 2 + Math.floor(rnd() * 9), ny = 2 + Math.floor(rnd() * 9), kind = c % 3;
  const G = Array.from({ length: nx * ny }, (_, k) => (kind === 0 ? rnd() * 10 : kind === 1 ? Math.hypot((k % nx) - nx / 2, Math.floor(k / nx) - ny / 2) : (rnd() < 0.5 ? 0 : 10)));
  for (const level of [2, 5.0000001, 0.1]) run('isoLines2', { nx, ny, G, level }, () => R.isoLines2(Float64Array.from(G), nx, ny, 0.5, -1, 2, level));
}
// simplify2
for (let c = 0; c < 28; c++) {
  const n = c % 7 === 0 ? c % 3 : 3 + Math.floor(rnd() * 24);
  const pts = Array.from({ length: n }, (_, k) => [k * 0.5 + rnd() * 0.3, Math.sin(k * 0.4) * 2 + rnd() * 0.2]);
  for (const eps of [0.05, 0.4, 3]) run('simplify2', { pts, eps }, () => R.simplify2(pts, eps));
}
run('simplify2', { pts: [[0, 0], [0, 0], [0, 0], [1, 0], [0, 0]], eps: 0.1 }, () => R.simplify2([[0, 0], [0, 0], [0, 0], [1, 0], [0, 0]], 0.1));
// levelsOf
for (const [top, bottom, step, extra] of [[10, 0, 3, []], [10, 0, 3, [5, 5.0000001, 0, 10, 4.5]], [0, 0, 1, [0.5]], [5, 6, 1, [5.5]], [10, 0, 100, []], [10, 0, 0.7, [3.3]], [1, 0, 0.1, []], [10, -5, 2.5, [-5, 2.5, 7]]]) run('levelsOf', { top, bottom, step, extra }, () => R.levelsOf(top, bottom, step, extra));
// RoughGrid
const stockBox = (m, pad = 2) => { const P = m.positions; if (!P.length) return { kind: 'box', min: [0, 0, 0], max: [10, 10, 5] }; const mn = [Infinity, Infinity, Infinity], mx = [-Infinity, -Infinity, -Infinity]; for (let i = 0; i < P.length; i++) { mn[i % 3] = Math.min(mn[i % 3], P[i]); mx[i % 3] = Math.max(mx[i % 3], P[i]); } return { kind: 'box', min: mn.map((v) => v - pad), max: mx.map((v, k) => v + (k === 2 ? 1 : pad)) }; };
const tools = {
  flat: { ...T.newTool('flat'), d: 4 }, ball: { ...T.newTool('ball'), d: 3 }, bull: { ...T.newTool('bull'), d: 5, cornerR: 1 }, face: { ...T.newTool('face'), d: 6 }, big: { ...T.newTool('flat'), d: 9 },
};
const optSets = [{ cell: 1 }, { cell: 0.8, leave: 0.3 }, { cell: 1, bottom: 1 }, { cell: 1.2, keep: 5 }, { cell: 1, simCell: 1.5 }, { cell: 1, maxPoints: 300 }, { cell: 1, keep: 2.5, leave: 0.2 }];
let nGrid = 0;
for (const [mn, m] of Object.entries({ box: meshes.box, pyramid, two: meshes.two, r1: meshes.r1, wall, empty: meshes.empty })) {
  for (const [tn, tool] of Object.entries(tools)) {
    const o = optSets[nGrid++ % optSets.length];
    const stock = stockBox(m);
    const cyl = nGrid % 4 === 0;
    const st = cyl ? { kind: 'cylinder', min: stock.min, max: stock.max, c: [(stock.min[0] + stock.max[0]) / 2, (stock.min[1] + stock.max[1]) / 2], r: Math.min(stock.max[0] - stock.min[0], stock.max[1] - stock.min[1]) / 2 } : stock;
    run('RoughGrid', { mn, tn, tool, o, stock: st, mesh: m }, () => {
      const model = { stock: st, mesh: { positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) } };
      const G = new R.RoughGrid(model, tool, { ...o });
      const out = { g: G.g, m: G.m, R: G.R, x0: G.x0, y0: G.y0, nx: G.nx, ny: G.ny, keptArea: G.keptArea, off: G.off.length, need: G.offNeed.length, near: G.offNear.length, touch: G.offTouch.length, offSum: G.off.reduce((a, [i, j, h]) => a + i * 3 + j * 7 + h, 0), T0: sm(G.T), S0: sm(G.S) };
      // work: stamp, lines, queries
      const z0 = st.max[2] - 1.5;
      G.stamp(G.ix(5), G.iy(5), z0);
      G.stampLine([1, 1], [9, 6], z0 - 0.5);
      G.stampPath([2.2, 3.1], [8.7, 9.3], z0 - 1);
      const q = [];
      for (let j = 0; j < G.ny; j += 3) for (let i = 0; i < G.nx; i += 3) q.push([G.touch(i, j), G.needed(i, j, z0 - 2, 0.2), G.needed(i, j, z0 - 3, 0.5, true), G.allowed(i, j, z0)]);
      out.q = q; out.S1 = sm(G.S);
      out.clear = [[[0, 0], [10, 10], 1], [[3, 3], [4, 3], 20], [[-5, -5], [30, 30], 0], [[5, 5], [5, 5], -50]].map(([a, b, z]) => G.clearLine(a, b, z));
      out.ix = [-100, 0, 5.5, 1e9].map((v) => [G.ix(v), G.iy(v), G.X(3), G.Y(4)]);
      out.outline = [z0, -1].map((z) => G.outline(z));
      return out;
    });
  }
}
finish();
