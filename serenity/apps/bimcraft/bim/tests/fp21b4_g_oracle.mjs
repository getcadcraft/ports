// Node oracle for res-terrain-cut.js (BimCraft 0.17.0). Writes data/fp21b4_g_oracle.json:
//   node tests/fp21b4_g_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const C = await import(pathToFileURL(path.join(APP, 'res-terrain-cut.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
let seed = 4242; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const cases = [], meshes = [];
const grid = (nx, ny, step, wob) => { const pts = [], faces = []; for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) pts.push({ x: i * step + (wob ? (rnd() - 0.5) * wob : 0), y: j * step + (wob ? (rnd() - 0.5) * wob : 0), z: Math.round((2000 + 100 * Math.sin(i * 0.7) * Math.cos(j * 0.5) + rnd() * 30) * 1000) / 1000 }); const id = (i, j) => j * (nx + 1) + i; for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { if ((i + j) % 2) faces.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)], [id(i, j), id(i + 1, j + 1), id(i, j + 1)]); else faces.push([id(i, j), id(i + 1, j), id(i, j + 1)], [id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]); } return { pts, faces, g0: pts.map((p, i) => p.z + 20 * Math.sin(i)), base: pts.map((p, i) => 1000 + 5 * Math.cos(i)) }; };
const mid = (g) => { let k = meshes.indexOf(g); if (k < 0) { meshes.push(g); k = meshes.length - 1; } return k; };
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const L = [[1000, 1000], [3500, 1000], [3500, 2000], [2000, 2000], [2000, 3500], [1000, 3500]];
const regionSets = {
  inside: [{ points: rect(1000, 1000, 3000, 2500), cut: 300 }],
  cw: [{ points: rect(1000, 1000, 3000, 2500).reverse(), cut: 150 }],
  partly: [{ points: rect(3000, 3000, 7000, 7000), cut: 250 }],
  all: [{ points: rect(-100, -100, 9000, 9000), cut: 100 }],
  tiny: [{ points: rect(2000, 2000, 2003, 2003), cut: 100 }],
  L: [{ points: L, cut: 400 }],
  two: [{ points: rect(500, 500, 2200, 1700), cut: 200 }, { points: rect(3000, 2500, 4500, 3900), cut: 350 }],
  overlap: [{ points: rect(1000, 1000, 3000, 3000), cut: 200 }, { points: rect(2000, 2000, 4000, 4000), cut: 500 }],
  zero: [{ points: rect(1000, 1000, 3000, 2500), cut: 0 }],
  few: [{ points: [[0, 0], [1000, 0]], cut: 100 }],
  none: [],
  deep: [{ points: rect(1500, 1500, 2500, 2500), cut: 5000 }],
  tri: [{ points: [[1000, 1000], [4000, 1500], [2500, 3800]], cut: 220 }],
  edge: [{ points: rect(2000, 0, 4000, 2000), cut: 120 }],
};
for (const [nx, ny, step, wob] of [[4, 4, 1000, 0], [5, 4, 900, 250], [3, 3, 1500, 0]]) { const g = grid(nx, ny, step, wob); for (const [name, rg] of Object.entries(regionSets)) { if (step === 900 && !['inside', 'partly', 'L', 'two', 'overlap', 'tri'].includes(name)) continue; if (step === 1500 && !['inside', 'tri', 'edge', 'deep'].includes(name)) continue; let out; try { out = clean(C.cutGround({ pts: g.pts, faces: g.faces, g0: g.g0, base: g.base }, rg)); } catch (e) { out = { throws: String(e.message) }; } cases.push({ fn: 'cutGround', args: [mid(g), name, rg], out }); } }
fs.writeFileSync(path.join(OUT, 'fp21b4_g_oracle.json'), JSON.stringify({ meshes, cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_g_oracle.json')).size);
