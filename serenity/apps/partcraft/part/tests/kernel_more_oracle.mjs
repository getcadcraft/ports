// Node oracle for kernel.js (0.17.0) thickPatch, sweptAlong and importFaceBody (not exported: their source is cut out of the file and
// run on the real manifold-3d 3.5.4 wasm).
//   node tests/kernel_more_oracle.mjs /path/to/partcraft-0.17.0/app /path/to/manifold-3d/manifold.js > tests/data/kernel_more_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const manUrl = pathToFileURL(path.resolve(process.argv[3])).href;
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const V = await import(url('vec.js'));
const W = await import(manUrl);
const M = await W.default(); M.setup();
const src = readFileSync(path.join(appDir, 'kernel.js'), 'utf8');
const cut = (n) => src.match(new RegExp('^function ' + n + '\\([^]*?^}', 'm'))[0];
const F = new Function('V', cut('thickPatch') + '\n' + cut('sweptAlong') + '\n' + cut('importFaceBody') + '\nreturn { thickPatch, sweptAlong, importFaceBody };')(V);

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const summary = (m) => {
  if (!m) return null;
  const g = m.getMesh(), np = g.numProp, P = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i < P.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], P[i + k]); hi[k] = Math.max(hi[k], P[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [P[b] - P[a], P[b + 1] - P[a + 1], P[b + 2] - P[a + 2]], v = [P[c] - P[a], P[c + 1] - P[a + 1], P[c + 2] - P[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), lo, hi, area };
};
// ---- thickPatch on patches of a sphere and a cube
const sph = M.Manifold.sphere(3, 12), sg = sph.getMesh(), SP = sg.vertProperties, SI = sg.triVerts;
const vtx = (i) => [SP[i * 3], SP[i * 3 + 1], SP[i * 3 + 2]];
const triList = [];
for (let t = 0; t < SI.length; t += 3) triList.push([SI[t], SI[t + 1], SI[t + 2]]);
const upper = triList.filter((tr) => tr.every((i) => vtx(i)[2] > 0.5));
const outerFns = { lift: (i) => [vtx(i)[0], vtx(i)[1], vtx(i)[2] + 2], radial: (i) => vtx(i).map((x) => x * 1.2) };
const innerFns = { back: (i) => [vtx(i)[0], vtx(i)[1], vtx(i)[2] - 0.0003], radial: (i) => vtx(i).map((x) => x * 0.8), same: (i) => vtx(i) };
for (const [pn, tris] of [['upper', upper], ['all', triList], ['one', [triList[0]]], ['two', triList.slice(0, 2)], ['empty', []], ['quad', [[0, 1, 2], [0, 2, 3]]]]) for (const o of Object.keys(outerFns)) for (const inn of Object.keys(innerFns)) {
  K('thickPatch', { pn, o, inn }, () => { const m = F.thickPatch(M, tris, outerFns[o], innerFns[inn]); return summary(m); });
}
// ---- sweptAlong
const cube = (a, b, c) => M.Manifold.cube([a, b, c]);
const solids = { cube: () => cube(4, 3, 2), sphere: () => sph, cyl: () => M.Manifold.cylinder(3, 2, 2, 16), L: () => cube(6, 2, 2).add(cube(2, 2, 6)), moved: () => cube(3, 3, 3).translate([1, 2, 3]), cone: () => M.Manifold.cylinder(4, 3, 0.5, 12) };
const norms = [[0, 0, 1], [1, 0, 0], [0.6, 0, 0.8], [0, 0, -1], [0, 1, 0]];
for (const [sn, mk] of Object.entries(solids)) for (const n of norms) for (const len of [3, 0.5, 0, -1]) {
  if (sn !== 'cube' && sn !== 'L' && len !== 3 && len !== 0.5) continue;
  K('sweptAlong', { sn, n, len }, () => summary(F.sweptAlong({ M, T: (x) => x }, mk(), n, len)));
}
// ---- importFaceBody
const boxMesh = (x0, y0, z0, x1, y1, z1, first, f0) => {
  const P = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const q = [[0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]];
  const I = [], T = [];
  q.forEach(([a, b, c, d], f) => { I.push(first + a, first + b, first + c, first + a, first + c, first + d); T.push(f0 + f, f0 + f); });
  return { P, I, T };
};
const two = (b2) => { const a = boxMesh(0, 0, 0, 2, 2, 2, 0, 0), b = boxMesh(...b2, 8, 6); return { positions: a.P.concat(b.P), indices: a.I.concat(b.I), triFace: a.T.concat(b.T) }; };
const solidsOf = (bx) => [{ id: 'A', box: [0, 0, 0, 2, 2, 2] }, { id: 7, box: bx }];
const cases2 = [
  ['two boxes', two([10, 0, 0, 13, 1, 1]), 12, solidsOf([10, 0, 0, 13, 1, 1])],
  ['box tolerance', two([10, 0, 0, 13, 1, 1]), 12, solidsOf([10, 0, 0, 13.0005, 1, 1])],
  ['box off', two([10, 0, 0, 13, 1, 1]), 12, solidsOf([10, 0, 0, 13.01, 1, 1])],
  ['a solid without a box', two([10, 0, 0, 13, 1, 1]), 12, [{ id: 'A', box: [0, 0, 0, 2, 2, 2] }, { id: 7 }]],
  ['no triFace', { ...two([10, 0, 0, 13, 1, 1]), triFace: null }, 12, solidsOf([10, 0, 0, 13, 1, 1])],
  ['zero faces', two([10, 0, 0, 13, 1, 1]), 0, solidsOf([10, 0, 0, 13, 1, 1])],
  ['faces beyond', two([10, 0, 0, 13, 1, 1]), 5, solidsOf([10, 0, 0, 13, 1, 1])],
  ['negative face ids', { ...two([10, 0, 0, 13, 1, 1]), triFace: two([10, 0, 0, 13, 1, 1]).triFace.map((f, i) => (i % 3 === 0 ? -1 : f)) }, 12, solidsOf([10, 0, 0, 13, 1, 1])],
  ['same box twice', two([0, 0, 0, 2, 2, 2]), 12, solidsOf([0, 0, 0, 2, 2, 2])],
  ['large', two([1000, 0, 0, 1003, 1, 1]), 12, solidsOf([1000, 0, 0, 1003, 1, 1])],
  ['no solids', two([10, 0, 0, 13, 1, 1]), 12, []],
];
for (const [name, mesh, nFaces, solids2] of cases2) K('importFaceBody', { name, mesh, nFaces, solids: solids2 }, () => F.importFaceBody({ positions: mesh.positions, indices: mesh.indices, triFace: mesh.triFace }, nFaces, solids2));
process.stdout.write(JSON.stringify({ cases }));
