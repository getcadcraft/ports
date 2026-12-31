// node o_smlib_hull.mjs > ../data/smlib_hull_oracle.json   (MC_APP = the ModelCraft 0.17.0 app folder; default ./app)
// kernel-smlib/hull.js: hullOfPoints, minkowskiPoints and hullOfCircles on boxes, a tetrahedron, an octahedron, coplanar and
// repeated points, and circle pairs (coaxial, tilted, skew, one in the other's plane, parallel with a shared plane).
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const H = await import(path.resolve(A + 'kernel-smlib/hull.js'));
const flat = (a) => a.flat(Infinity);
const summ = (a) => (a.length > 40 ? { n: a.length, sum: a.reduce((s, v) => s + v, 0), first: a.slice(0, 3), last: a.slice(-3) } : a);
const pts = {
  box: [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
  boxPlus: [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1], [0.5, 0.5, 0.5], [0.5, 0, 0], [0, 0, 0]],
  tet: [[0, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 4]],
  oct: [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]],
  flat: [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]],
  line: [[0, 0, 0], [1, 1, 1], [2, 2, 2], [3, 3, 3]],
  one: [[1, 2, 3]],
  same: [[1, 2, 3], [1, 2, 3]],
  empty: [],
  skewed: [[0.1, 0.2, 0.3], [4, 0.5, 0.1], [0.3, 5, 0.2], [0.2, 0.1, 6], [3, 3, 3], [1, 1, 1], [-2, 1, 0.5]],
};
const out = { points: {}, minkowski: {}, circles: {} };
for (const [k, v] of Object.entries(pts)) {
  const r = H.hullOfPoints(v);
  out.points[k] = { input: v, r: r === null ? null : { faces: r.faces, size: r.size } };
}
const many = []; for (let i = 0; i < 401; i++) many.push([i, i * i % 7, i % 3]);
out.points.many = { n: many.length, r: H.hullOfPoints(many) };
out.minkowski.boxTet = { v: pts.box, w: pts.tet, r: H.minkowskiPoints(pts.box, pts.tet) };
out.minkowski.empty = { v: [], w: pts.tet, r: H.minkowskiPoints([], pts.tet) };
const mink = H.hullOfPoints(H.minkowskiPoints(pts.box, pts.oct));
out.minkowski.hullBoxOct = { faces: mink.faces, size: mink.size };
const ci = (c, x, y, r) => ({ c, x, y, r });
const s2 = Math.SQRT1_2;
const circ = {
  coaxial: [ci([0, 0, 0], [1, 0, 0], [0, 1, 0], 1), ci([0, 0, 2], [1, 0, 0], [0, 1, 0], 0.5)],
  coaxialBig: [ci([0, 0, 0], [1, 0, 0], [0, 1, 0], 1), ci([0, 0, 2], [1, 0, 0], [0, 1, 0], 3)],
  tilted: [ci([0, 0, 0], [1, 0, 0], [0, 1, 0], 1), ci([0.3, 0, 3], [1, 0, 0], [0, s2, s2], 0.8)],
  skewSide: [ci([0, 0, 0], [1, 0, 0], [0, 1, 0], 1), ci([4, 0, 0.5], [0, 1, 0], [0, 0, 1], 1)],
  coplanar: [ci([0, 0, 0], [1, 0, 0], [0, 1, 0], 1), ci([3, 0, 0], [1, 0, 0], [0, 1, 0], 1)],
  touching: [ci([0, 0, 0], [1, 0, 0], [0, 1, 0], 1), ci([0.5, 0, 0], [0, 1, 0], [0, 0, 1], 1)],
};
const normals = [[0, 0, 1], [1, 0, 0], [0, 1, 0], [s2, 0, s2], [-0.6, 0.8, 0]];
for (const [k, [a, b]] of Object.entries(circ)) {
  const r = H.hullOfCircles(a, b, 24);
  out.circles[k] = { a, b, r: r === null ? null : {
    size: r.size,
    faces: r.faces.map((f) => (f.kind === 'bspline' ? { k: 'b', knots: f.knotsU, cps: summ(flat(f.cps)) } : { k: 'd', c: f.loops[0][0].c, x: f.loops[0][0].x, y: f.loops[0][0].y, r: f.loops[0][0].r })),
    samples: summ(flat(r.samples)), support: normals.map((n) => r.support(n)) } };
}
console.log(JSON.stringify(out));
