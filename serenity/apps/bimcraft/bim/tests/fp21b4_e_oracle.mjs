// Node oracle for res-terrain-shape.js (BimCraft 0.17.0). Writes data/fp21b4_e_oracle.json:
//   node tests/fp21b4_e_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const T = await import(pathToFileURL(path.join(APP, 'res-terrain-shape.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
let seed = 12345; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const cases = [], meshes = [];
const grid = (nx, ny, step, wob) => { const pts = [], faces = []; for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) pts.push({ x: i * step + (wob ? (rnd() - 0.5) * wob : 0), y: j * step + (wob ? (rnd() - 0.5) * wob : 0), z: 100 * Math.sin(i * 0.7) * Math.cos(j * 0.5) + rnd() * 30 }); const id = (i, j) => j * (nx + 1) + i; for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { if ((i + j) % 2) faces.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)], [id(i, j), id(i + 1, j + 1), id(i, j + 1)]); else faces.push([id(i, j), id(i + 1, j), id(i, j + 1)], [id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]); } return { pts, faces }; };
const call = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { throws: String(e.message) }; } cases.push({ fn, args, out }); };
const rings = [[[0, 0], [10000, 0], [10000, 10000], [0, 10000]], [[0, 0], [10000, 0]], [[0, 0], [1, 0], [0, 0.5]], [[0, 0], [10000, 10000], [10000, 0], [0, 10000]], [[0, 0], [100, 0], [100, 100], [0, 100]], [[0, 0], [10000, 0], [10000, 10000], [0, 10000], [0, 0.5]], [[0, 0], [10000, 0], [5000, 0], [5000, 8000]], [], [[0, 0], [4000, 0], [4000, 4000], [2000, 0.2], [0, 4000]], [[0, 0], [3000, 0], [3000, 3000], [0, 3000], [1500, 1500]], [[0, 0], [5000, 5000], [5000, 0], [0, 5000], [2500, 7000]], [[0, 0], [100000, 0], [100000, 1], [0, 1]]];
for (const r of rings) call('ringProblem', [r], T.ringProblem);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const mid = (g) => { let k = meshes.findIndex((m) => m === g); if (k < 0) { meshes.push(g); k = meshes.length - 1; } return k; };
const edit = (fn, g, ...rest) => call(fn, [mid(g), ...rest], (k, ...r) => { const pts = JSON.parse(JSON.stringify(g.pts)); const res = T[fn](pts, g.faces, ...r); return { res, n: pts.length, last: pts[pts.length - 1] }; });
for (const [nx, ny, wob] of [[3, 3, 0], [4, 3, 300], [5, 5, 500]]) {
  const g = grid(nx, ny, 2000, wob);
  const ps = [{ x: 1000, y: 1000, z: 50 }, { x: 2000, y: 2000, z: 10 }, { x: 3000.4, y: 1000, z: 0 }, { x: -500, y: 0, z: 0 }, { x: 1999, y: 3000, z: 7 }, { x: nx * 2000, y: ny * 1000, z: 3 }, { x: 0, y: 0, z: 9 }, { x: 4100, y: 2500, z: -5 }];
  for (const p of ps) edit('addPoint', g, p);
  for (let i = 0; i < g.pts.length; i += 1) edit('removePoint', g, i);
  edit('removePoint', g, 999);
  for (let i = 0; i < g.pts.length; i += 2) for (const p of [{ x: g.pts[i].x + 60, y: g.pts[i].y - 40, z: 1 }, { x: g.pts[i].x + 1900, y: g.pts[i].y + 1500, z: 2 }, { x: g.pts[i].x, y: g.pts[i].y, z: 77 }]) edit('movePoint', g, i, p);
  edit('movePoint', g, 999, { x: 0, y: 0, z: 0 });
}
const lay = (g, mode, thick) => { const g0 = g.pts.map((p, i) => (mode === 'flat' ? 120 : p.z + 80 * Math.sin(i))); const base = g.pts.map(() => -900); return { pts: g.pts, faces: g.faces, g0, base, thick }; };
for (const [nx, ny, wob] of [[2, 2, 0], [4, 3, 300], [5, 4, 400]]) for (const mode of ['flat', 'wavy']) for (const thick of [[], [100], [50, 200], [30, 60, 90], [0], [100, 100000]]) { const g = grid(nx, ny, 2000, wob); { const o = lay(g, mode, thick); call('layerSolids', [mid(g), o.g0, thick], () => T.layerSolids(o)); } }
fs.writeFileSync(path.join(OUT, 'fp21b4_e_oracle.json'), JSON.stringify({ meshes, cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_e_oracle.json')).size);
