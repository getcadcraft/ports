// The Node oracle for res-terrain.js clipSurface / keepFaces and tin.js aspectOf (BimCraft 0.17.0), over surfaces built by tin.js buildSurface.
// The vendored Delaunator is not in the source tree: load() puts a brute-force Delaunay triangulation in its place, exact for points in general
// position (the points here are jittered), so every triangulation is the unique Delaunay / constrained Delaunay one.
//   node tests/fp19f3_b_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, loadSet, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const SET = await loadSet(APP, ['res-terrain.js', 'tin.js'], { stubs: ['model-ops.js', 'model-write.js'] });
const T = SET['tin.js'], RT = SET['res-terrain.js'];
await RT.loadTin();
let seed = 12345; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const grid = (nx, ny, step, pit) => { const out = []; for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) { const x = i * step + (rnd() - 0.5) * step * 0.4, y = j * step + (rnd() - 0.5) * step * 0.4; let z = 100 + 0.01 * x + 0.02 * y + (pit ? -30 * Math.exp(-((x - 2500) ** 2 + (y - 2500) ** 2) / 1e6) : 3 * Math.sin(x / 700)); out.push({ x: Math.round(x * 1000) / 1000, y: Math.round(y * 1000) / 1000, z: Math.round(z * 1000) / 1000 }); } return out; };
// canonical triangle list: each triangle as 9 numbers from its lowest vertex, the list sorted by rounded numbers
const canon = (s) => { if (!s) return null; const { pts, faces } = s.toFaces(); const tr = faces.map((f) => { const v = f.map((i) => pts[i]); let k = 0; for (let i = 1; i < 3; i++) if (v[i].x < v[k].x || (v[i].x === v[k].x && v[i].y < v[k].y)) k = i; return [0, 1, 2].flatMap((m) => { const p = v[(k + m) % 3]; return [p.x, p.y, p.z]; }); }); const area2 = (t) => Math.abs((t[3] - t[0]) * (t[7] - t[1]) - (t[6] - t[0]) * (t[4] - t[1]));
  const solid = tr.filter((t) => area2(t) >= 2);   // slivers (under 1 mm2) of points that are collinear to rounding are left out: the stand-in Delaunay and the real library may part there
  solid.sort((a, b) => { for (let i = 0; i < 9; i++) { const d = Math.round(a[i] * 1e5) - Math.round(b[i] * 1e5); if (d) return d; } return 0; }); const verts = pts.map((p) => [p.x, p.y, p.z]).sort(srt); const area = tr.reduce((a, t) => a + area2(t) / 2, 0); return { points: pts.length, area, verts, tris: solid }; };
const srt = (a, b) => { for (let i = 0; i < a.length; i++) { const d = Math.round(a[i] * 1e6) - Math.round(b[i] * 1e6); if (d) return d; } return 0; };
const cases = [];
const surfaces = { flat: grid(7, 7, 1000, false), pit: grid(9, 9, 700, true), small: grid(4, 3, 1500, false) };
const S = Object.fromEntries(Object.entries(surfaces).map(([k, p]) => [k, T.buildSurface({ points: p }).surface]));
for (const [sn, sf] of Object.entries(S)) cases.push({ fn: 'build', args: [sn], out: clean(canon(sf)) });
const rings = {
  inner: [[1200.5, 1100.2], [3900.7, 1300.9], [3700.3, 3800.4], [1000.1, 3500.6]],
  tri: [[-800.3, 1200.7], [2500.9, 5200.1], [4700.4, -300.8]],
  ell: [[900.3, 900.1], [4100.7, 950.2], [4150.1, 2100.9], [2050.6, 2000.3], [2100.2, 4300.4], [880.9, 4250.7]],
  out: [[9000.5, 9000.1], [9500.2, 9100.6], [9400.9, 9600.3]],
  big: [[-1000.5, -1000.1], [9000.7, -900.3], [9100.2, 9000.9], [-950.4, 9050.6]],
  edge: [[3000.5, -500.2], [5500.1, 1500.8], [4800.9, 4200.3], [2900.3, 3100.7]],
  sliver: [[1000.5, 1000.1], [1000.9, 4000.3], [1001.4, 4000.6], [1001.2, 1000.2]],
  two: [[100.5, 100.2], [2000.1, 150.9]],
};
for (const [sn, s] of Object.entries(S)) for (const [rn, ring] of Object.entries(rings)) {
  let out; try { out = clean(canon(RT.clipSurface(s, ring))); } catch (e) { out = { $throws: true, msg: String(e.message) }; }
  cases.push({ fn: 'clipSurface', args: [sn, rn, ring], out, loose: rn === 'tri' });   // loose: five hull points within a few mm of a line, where an exact Delaunay (the stand-in) and Delaunator itself may part: the triangles are not compared, the points and the area are
}
const preds = { half: (x, y) => x < 3000, none: (x, y) => false, all: (x, y) => true, diag: (x, y) => x + y < 5000, strip: (x, y) => y > 1500 && y < 2600, odd: (x, y) => Math.floor(x / 500) % 2 === 0 };
const src = { half: 'x < 3000', none: 'false', all: 'true', diag: 'x + y < 5000', strip: 'y > 1500 && y < 2600', odd: 'Math.floor(x / 500) % 2 === 0' };
for (const [sn, s] of Object.entries(S)) for (const [pn, p] of Object.entries(preds)) {
  const r = RT.keepFaces(s, p); cases.push({ fn: 'keepFaces', args: [sn, pn, src[pn]], out: { same: r === s, surface: r === s ? null : clean(canon(r)) } });
}
for (const [sn, s] of Object.entries(S)) { const n = s.toFaces().faces.length; const first = clean(Array.from({ length: n }, (_, t) => [s.aspectOf(t), s.aspectOf(t, 5), s.aspectOf(t, 50)]).sort(srt)); cases.push({ fn: 'aspectOf', args: [sn], out: first }); }
// a flat plane: aspect -1
const flat = T.buildSurface({ points: [{ x: 0, y: 0, z: 5 }, { x: 10.5, y: 0.3, z: 5 }, { x: 5.2, y: 9.1, z: 5 }, { x: 11.1, y: 10.7, z: 5 }] }).surface;
cases.push({ fn: 'aspectOf', args: ['flatplane'], out: clean(Array.from({ length: flat.toFaces().faces.length }, (_, t) => [flat.aspectOf(t), flat.aspectOf(t, 5)]).sort(srt)) });
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f3_b_oracle.mjs', surfaces, flat: [{ x: 0, y: 0, z: 5 }, { x: 10.5, y: 0.3, z: 5 }, { x: 5.2, y: 9.1, z: 5 }, { x: 11.1, y: 10.7, z: 5 }], cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
