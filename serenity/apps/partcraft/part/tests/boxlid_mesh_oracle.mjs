// Node oracle for boxlid-mesh.js (0.17.0): rrect, ringSolid (not exported: its source is cut out of the file and run on the
// real manifold-3d 3.5.4 wasm) and faceRing on hand-built rim faces (good and hostile).
//   node tests/boxlid_mesh_oracle.mjs /path/to/partcraft-0.17.0/app /path/to/manifold-3d/manifold.js > tests/data/boxlid_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const manUrl = pathToFileURL(path.resolve(process.argv[3])).href;
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const W = await import(manUrl);
const M = await W.default(); M.setup();
const BM = await import(url('boxlid-mesh.js'));
const src = readFileSync(path.join(appDir, 'boxlid-mesh.js'), 'utf8');
const ringSolid = new Function('rrect', cut());
function cut() { const m = src.match(/^function ringSolid\([^]*?^}/m)[0]; return m + '; return ringSolid;'; }
const ring = ringSolid(BM.rrect);

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });

for (const [L, W2, r, n] of [[10, 6, 0, 4], [10, 6, 2, 4], [10, 6, 3, 1], [10, 6, 5, 8], [4, 4, 1, 3], [0, 0, 0, 1], [-4, 6, 1, 2], [10, 6, 2, 0], [10, 6, 2, 2.5]]) for (const [cx, cy] of [[0, 0], [3, -2]]) K('rrect', { L, W: W2, r, n, cx, cy }, () => BM.rrect(L, W2, r, n, cx, cy));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, P = g.vertProperties, I = g.triVerts;
  let lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity], area = 0;
  for (let i = 0; i < P.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], P[i + k]); hi[k] = Math.max(hi[k], P[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [P[b] - P[a], P[b + 1] - P[a + 1], P[b + 2] - P[a + 2]], v = [P[c] - P[a], P[c + 1] - P[a + 1], P[c + 2] - P[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const profiles = {
  box: [[0, 0], [2, 0], [2, 3], [0, 3]], boxRev: [[0, 0], [0, 3], [2, 3], [2, 0]], step: [[0, 0], [3, 0], [3, 1], [1, 1], [1, 4], [0, 4]], neg: [[-1, 0], [0, 0], [0, 2], [-1, 2]],
  inward: [[-6, 0], [-4, 0], [-4, 5], [-6, 5]], tri: [[0, 0], [2, 0], [1, 2]], line: [[0, 0], [1, 0]], flat: [[0, 1], [2, 1], [2, 1], [0, 1]], bowtie: [[0, 0], [2, 3], [2, 0], [0, 3]], one: [[0, 0]],
};
for (const [pn, prof] of Object.entries(profiles)) for (const [L, W2, r, n] of [[10, 6, 0, 2], [10, 6, 2, 3], [8, 8, 4, 4], [10, 6, 1, 6]]) {
  K('ringSolid', { pn, prof, L, W: W2, r, n }, () => { const s = ring(M, (x) => x, L, W2, r, n, prof); return summary(s); });
}
// ---- faceRing
const V = (a) => a;
const quadRing = (o, i, z) => { // 8 points: outer rect o (half sizes), inner rect i; annulus of 8 triangles in plane z
  const P = [[-o[0], -o[1]], [o[0], -o[1]], [o[0], o[1]], [-o[0], o[1]], [-i[0], -i[1]], [i[0], -i[1]], [i[0], i[1]], [-i[0], i[1]]];
  const positions = P.flatMap(([x, y]) => [x, y, z]);
  const indices = [0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
  return { positions, indices };
};
const plane = (name, n, o) => ({ name, type: 'plane', n, o, at: o, area: 1 });
const mk = (positions, indices, triFace, faces) => ({ mesh: { positions, indices }, triFace, faces });
const run2 = (B, fi) => { const r = BM.faceRing(B, B.faces[fi]); return { loops: r.loops, n: r.n, X: r.X, Y: r.Y, o: r.o }; };
const faceCases = [];
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['annulus up', mk(q.positions, q.indices, Array(8).fill(0), [plane('f.end', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 0); faceCases.push(['annulus down', mk(q.positions, q.indices.slice().reverse(), Array(8).fill(0), [plane('f.start', [0, 0, -1], [0, 0, 0])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['two pieces one name', mk(q.positions, q.indices, [0, 0, 0, 0, 1, 1, 1, 1], [plane('f.end', [0, 0, 1], [0, 0, 2]), plane('f.end', [0, 0, 1], [0, 0, 2.00001])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['piece in another plane', mk(q.positions, q.indices, [0, 0, 0, 0, 1, 1, 1, 1], [plane('f.end', [0, 0, 1], [0, 0, 2]), plane('f.end', [0, 0, 1], [0, 0, 3])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['other name', mk(q.positions, q.indices, [0, 0, 0, 0, 1, 1, 1, 1], [plane('f.end', [0, 0, 1], [0, 0, 2]), plane('g.end', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['curved piece ignored', mk(q.positions, q.indices, [0, 0, 0, 0, 1, 1, 1, 1], [plane('f.end', [0, 0, 1], [0, 0, 2]), { name: 'f.end', type: 'cylinder', at: [0, 0, 2], area: 1 }]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['normal x', mk(q.positions.map((v, i) => (i % 3 === 2 ? v : v)), q.indices, Array(8).fill(0), [plane('f.end', [1, 0, 0], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['normal y', mk(q.positions, q.indices, Array(8).fill(0), [plane('f.end', [0, 1, 0], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); const ind = q.indices.concat(q.indices.slice(0, 3).reverse()); faceCases.push(['doubled triangle', mk(q.positions, ind, Array(9).fill(0), [plane('f.end', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); const ind = q.indices.concat([0, 1, 1]); faceCases.push(['degenerate triangle', mk(q.positions, ind, Array(9).fill(0), [plane('f.end', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['no triangles in the face', mk(q.positions, q.indices, Array(8).fill(1), [plane('f.end', [0, 0, 1], [0, 0, 2]), plane('x', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['short triFace', mk(q.positions, q.indices, [0, 0, 0], [plane('f.end', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2), p2 = q.positions.concat([30, 0, 2, 40, 0, 2, 40, 5, 2, 30, 5, 2]); faceCases.push(['an island', mk(p2, q.indices.concat([8, 9, 10, 8, 10, 11]), Array(10).fill(0), [plane('f.end', [0, 0, 1], [0, 0, 2])]), 0]); }
{ const q = quadRing([10, 6], [8, 4], 2); faceCases.push(['slanted normal', mk(q.positions, q.indices, Array(8).fill(0), [plane('f.end', [0.6, 0, 0.8], [0, 0, 2])]), 0]); }
for (const [name, B, fi] of faceCases) K('faceRing', { name, B, fi }, () => run2(B, fi));
process.stdout.write(JSON.stringify({ cases }));
