// APP=<0.17.0 app folder> node --import ./loader.mjs cl_oracle.mjs > ../data/site3d_clip_oracle.json   (APP defaults to ./app)
// site3d-clip.js clipBuilder over site3d.js meshBuilder: recorded operations (owner / vert / tri / body / done) replayed by the Rust.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const S = await imp('site3d.js'), CL = await imp('site3d-clip.js');
const rec = (rings, fn) => {
  const B = S.meshBuilder(), C = CL.clipBuilder(B, rings), ops = [];
  const api = {
    owner(o) { ops.push(['o', o]); C.owner(o); },
    vert(p, n, c) { ops.push(['v', p, n, c]); return C.vert(p, n, c); },
    tri(a, b, c) { ops.push(['t', a, b, c]); C.tri(a, b, c); },
    body() { ops.push(['b']); C.body(); },
    done() { ops.push(['d']); C.done(); },
  };
  fn(api);
  const r = B.done();
  return { rings, ops, out: { positions: Array.from(r.positions), normals: Array.from(r.normals), colors: Array.from(r.colors), indices: Array.from(r.indices), owners: r.owners, triOwner: Array.from(r.triOwner) } };
};
const sq = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const tri3 = (A, a, b, c, col) => { const n = [0, 0, 1]; A.tri(A.vert(a, n, col), A.vert(b, n, col), A.vert(c, n, col)); };
const box = (A, x0, y0, z0, x1, y1, z1, col) => {
  const P = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
  const F = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
  A.body();
  for (const f of F) { const n = [0, 0, 1]; const v = f.map((i) => A.vert(P[i], n, col)); A.tri(v[0], v[1], v[2]); A.tri(v[0], v[2], v[3]); }
  A.done();
};
const cases = [];
cases.push(rec([sq(0, 0, 10, 10)], (A) => { A.owner({ kind: 'alignment', id: 'a', name: 'A' }); tri3(A, [-3, -2, 1], [8, 1, 2], [4, 14, 3], [0.2, 0.4, 0.6]); tri3(A, [2, 2, 1], [5, 2, 1], [3, 5, 2], [1, 0, 0]); tri3(A, [20, 20, 0], [30, 20, 0], [20, 30, 0], [0, 1, 0]); }));
cases.push(rec([sq(0, 0, 10, 10)], (A) => { A.owner({ kind: 'alignment', id: 'b', name: 'B' }); box(A, 4, 2, 0, 16, 7, 3, [0.5, 0.5, 0.5]); box(A, 1, 1, 0, 3, 3, 1, [0.1, 0.2, 0.3]); }));
cases.push(rec([sq(0, 0, 10, 10), [[20, 0], [30, 0], [30, 5], [25, 10], [20, 5]]], (A) => { A.owner({ kind: 'alignment', id: 'c' }); box(A, 8, -2, 0, 24, 12, 4, [0.9, 0.2, 0.2]); tri3(A, [22, 1, 0], [28, 1, 1], [25, 8, 2], [0, 0, 1]); }));
cases.push(rec([[[0, 0], [12, 0], [12, 12], [8, 12], [8, 4], [4, 4], [4, 12], [0, 12]]], (A) => { A.owner({ kind: 'alignment', id: 'u' }); box(A, -2, 6, 0, 14, 9, 2, [0.3, 0.6, 0.9]); box(A, 2, 2, -1, 6, 10, 5, [0.3, 0.6, 0.1]); }));
const inr = [[5, 5], [0, 0], [10, 10], [-1, 5], [10, 5], [5, 10.0001]].map(([x, y]) => [x, y, CL.inRing(x, y, [[0, 0], [10, 0], [10, 10], [0, 10]])]);
const spl = CL.split([{ p: [0, 0, 0], n: [0, 0, 1], c: [1, 0, 0] }, { p: [4, 0, 2], n: [0, 0, 1], c: [0, 1, 0] }, { p: [4, 4, 4], n: [0, 0, 1], c: [0, 0, 1] }, { p: [0, 4, 6], n: [0, 0, 1], c: [1, 1, 1] }], (p) => p[0] - 1.5);
console.log(JSON.stringify({ cases, inRing: inr, split: spl }));
