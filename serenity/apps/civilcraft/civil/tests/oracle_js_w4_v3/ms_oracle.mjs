// APP=<0.17.0 app folder> node --import ./loader.mjs ms_oracle.mjs > ../data/massing_shape_oracle.json   (APP defaults to ./app)
// massing.js measureMass (with and without a ground) and shapedMesh (valid, turned, malformed shapes).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const M = await import(pathToFileURL(resolve(APP, 'massing.js')).href);
const sum = (a) => { a = Array.from(a); let s = 0, w = 0; a.forEach((v, i) => { s += v; w += v * ((i % 13) + 1); }); return { n: a.length, sum: s, wsum: w, first: a.slice(0, 12), last: a.slice(-12) }; };
const sq = (x, y, a, b) => [{ x, y }, { x: x + a, y }, { x: x + a, y: y + b }, { x, y: y + b }];
const mk = (pts, floors = 3, fh = 3.2, base = 'mean') => ({ id: 'm', name: 'M', pts, floors, floorHeight: fh, base, ground: 'eg', use: 'x', parcel: null });
const elev = (x, y) => 40 + 0.05 * (x - 100) + 0.02 * (y - 200) + 0.3 * Math.sin(x / 7);
const nan = (x, y) => (x > 110 ? NaN : 41);
const measures = [];
for (const base of ['mean', 'min', 'max', 'first']) for (const [n, f] of [['slope', elev], ['nan', nan], ['none', null]]) {
  const m = mk(sq(100, 200, 20, 15), 3, 3.2, base);
  const r = M.measureMass(m, f);
  measures.push({ base, ground: n, mass: m, out: { ground: r.ground && { min: r.ground.min, max: r.ground.max, mean: r.ground.mean, n: r.ground.n, missing: r.ground.missing, cellArea: r.ground.cellArea, samples: sum(r.ground.samples.flatMap((q) => [q.x, q.y, q.z, q.dA])) }, z0: r.z0, zBottom: r.zBottom, fill: r.fill, cut: r.cut, levels: r.levels.map((l) => ({ n: l.n, z: l.z, top: l.top, h: l.h })) } });
}
const ref = sq(0, 0, 20, 12), pos = [0, 0, 0, 20, 0, 0, 20, 12, 0, 0, 12, 0, 10, 6, 9], ind = [0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
const shapes = [
  ['same', { ref, positions: pos, indices: ind }, mk(sq(0, 0, 20, 12)), 40],
  ['moved', { ref, positions: pos, indices: ind }, mk(sq(100, 50, 20, 12)), 41.5],
  ['turned', { ref, positions: pos, indices: ind }, mk([{ x: 100, y: 50 }, { x: 100, y: 70 }, { x: 88, y: 70 }, { x: 88, y: 50 }]), 40],
  ['fewer', { ref, positions: pos, indices: ind }, mk([{ x: 5, y: 5 }, { x: 25, y: 5 }, { x: 15, y: 20 }]), 40],
  ['noref', { ref: [], positions: pos, indices: ind }, mk(sq(0, 0, 1, 1)), 0],
  ['badindex', { ref, positions: pos, indices: [0, 1, 9] }, mk(sq(0, 0, 1, 1)), 0],
  ['nanpos', { ref, positions: [NaN, 0, 0, 1, 1, 1, 2, 2, 2], indices: [0, 1, 2] }, mk(sq(0, 0, 1, 1)), 0],
  ['empty', { ref, positions: pos, indices: [] }, mk(sq(0, 0, 1, 1)), 0],
  ['null', null, mk(sq(0, 0, 1, 1)), 0],
].map(([name, shape, m, z0]) => { const r = M.shapedMesh(shape, m, z0); return { name, shape, mass: m, z0, out: r && { positions: sum(r.positions), normals: sum(r.normals), indices: sum(r.indices) } }; });
console.log(JSON.stringify({ maxTriangles: M.SHAPE_MAX_TRIANGLES, measures, shapes }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
