// Oracle for the pure parts of cam-waterline.js (PartCraft 0.17.0), run unchanged under node: outlineGrid, levelOutlines, steepPieces,
// thin, relate, cutHeights, and the private helpers (epsOf, lengthOf, distSeg, areaSign, arcParam). The drop cutter is a closed-form
// height function (kinds below), the same one the Rust test builds.
//   node tests/cam_waterline_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_waterline_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, copy, rnd, finish } = await start(import.meta, process.argv);
const W = await copy('cam-waterline.js', 'epsOf, thin, steepPieces, lengthOf, distSeg, areaSign, arcParam, refine, samples');
const tipOf = (kind, x, y) => {
  const h = (cx, cy, k, top) => top - k * Math.hypot(x - cx, y - cy);
  switch (kind) {
    case 'hill': return Math.max(-5, h(6, 5, 0.8, 10));
    case 'two': return Math.max(-5, h(3, 3, 1.2, 8), h(10, 8, 0.6, 9));
    case 'step': return Math.abs(x - 6) < 3 && Math.abs(y - 5) < 2.5 ? 6 : 0;
    case 'ramp': return 0.5 * x + 0.1 * y;
    case 'flat': return 2;
    case 'ring': { const r = Math.hypot(x - 6, y - 5); return r > 2 && r < 4 ? 5 : 1; }
    default: return 0;
  }
};
const dropper = (kind, R = 2) => ({ R, tip: (x, y) => tipOf(kind, x, y) });
const kinds = ['hill', 'two', 'step', 'ramp', 'flat', 'ring'];
const model = { box: { min: [0, 0, -2], max: [14, 11, 10] } };
const gridOut = (g) => ({ nx: g.nx, ny: g.ny, x: Array.from(g.X), y: Array.from(g.Y), z: Array.from(g.Z), c: g.c });
for (const kind of kinds) for (const cell of [1, undefined, 0.001]) run('outlineGrid', { kind, cell, box: model.box }, () => {
  const g = W.outlineGrid(dropper(kind), cell === 0.001 ? { box: { min: [0, 0, 0], max: [3, 2, 1] } } : model, cell);
  return cell === 0.001 ? { nx: g.nx, ny: g.ny, c: g.c, z: Array.from(g.Z).filter((_, k) => k % 997 === 0) } : gridOut(g);
});
const store = {};
for (const kind of kinds) {
  const dr = dropper(kind), grid = W.outlineGrid(dr, model, 0.5);
  store[kind] = grid;
  for (const z of [-1, 0.5, 1.5, 3, 5.5, 7, 9.5]) for (const tol of [0.05, 0.01]) {
    run('levelOutlines', { kind, z, tol }, () => W.levelOutlines(dr, grid, z, { tol }));
    if (tol === 0.05) run('levelThin', { kind, z, tol }, () => W.levelOutlines(dr, grid, z, { tol }).map((l) => ({ ...l, thin: W.thin(l.pts, l.closed, tol / 4), len: W.lengthOf(l.pts, l.closed), sign: W.areaSign(l.pts) })));
    if (tol === 0.05) for (const limit of [0, 60]) run('steepPieces', { kind, z, tol, limit }, () => W.levelOutlines(dr, grid, z, { tol }).flatMap((l) => W.steepPieces(dr, l, limit, tol, grid.c)));
  }
}
// relate: loops from consecutive heights
for (const kind of ['hill', 'two', 'ring', 'step']) for (const [za, zb] of [[8, 7], [5, 4], [3, 2], [1.5, 0.5]]) for (const reach of [1, 3]) {
  const dr = dropper(kind), grid = store[kind];
  const loops = (z) => W.levelOutlines(dr, grid, z, { tol: 0.02 }).map((l) => ({ ...l, sense: l.closed ? W.areaSign(l.pts) : 0 }));
  run('relate', { kind, za, zb, reach }, () => { const a = loops(za), b = loops(zb); return { a: a.length, b: b.length, groups: W.relate(a, b, reach) }; });
}
// thin, arcParam, distSeg, lengthOf on synthetic lines
for (let c = 0; c < 14; c++) {
  const n = 2 + Math.floor(rnd() * 24), closed = c % 2 === 0;
  const pts = Array.from({ length: n }, (_, k) => [Math.cos((k / n) * 6.283) * 5 + rnd() * 0.2, Math.sin((k / n) * 6.283) * 3 + rnd() * 0.2]);
  for (const eps of [0.01, 0.3]) run('thin', { pts, closed, eps }, () => W.thin(pts, closed, eps));
  run('arcParam', { pts, closed, from: c % n }, () => { const a = W.arcParam(pts, closed, c % n); return { length: a.length, shares: a.shares, pts: [-1, 0, 0.1, 0.37, 0.5, 0.99, 1, 2].map((u) => a.point(u)) }; });
  run('lengthOf', { pts, closed }, () => [W.lengthOf(pts, closed), W.areaSign(pts), W.areaSign(pts.slice().reverse())]);
}
run('distSeg', {}, () => [W.distSeg([1, 1], [0, 0], [2, 0]), W.distSeg([5, 1], [0, 0], [2, 0]), W.distSeg([-3, 4], [0, 0], [2, 0]), W.distSeg([1, 1], [3, 3], [3, 3]), W.areaSign([]), W.areaSign([[0, 0], [1, 0], [0, 1]]), W.epsOf(0.01), W.epsOf(0.0001), W.epsOf(1)]);
// cutHeights
const bx = (x0, y0, z0, x1, y1, z1) => ({ positions: [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1], indices: [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7] });
const cat = (...ms) => { const P = [], I = []; for (const m of ms) { const o = P.length / 3; P.push(...m.positions); I.push(...m.indices.map((i) => i + o)); } return { positions: P, indices: I }; };
const meshes = { box: bx(0, 0, 0, 10, 10, 5), stairs: cat(bx(0, 0, 0, 10, 10, 2), bx(0, 0, 2, 6, 10, 4), bx(0, 0, 4, 3, 10, 7)), tiny: bx(0, 0, 0, 0.5, 0.5, 1), none: { positions: [], indices: [] } };
for (const [mn, m] of Object.entries(meshes)) for (const [top, bottom, step, leave] of [[5, 0, 2, 0], [7, 0, 1.5, 0.2], [10, -3, 4, 0], [3, 3, 1, 0], [7, 0, 0.01, 0], [7, 0, 1000, 0]]) {
  run('cutHeights', { mn, mesh: m, top, bottom, step, leave }, () => W.cutHeights({ mesh: { positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) } }, top, bottom, step, leave));
}
finish();
