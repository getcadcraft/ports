// MC_APP=<modelcraft-0.17.0>/app node o_relief17.mjs <out.json>
// mesh/relief.js (0.17.0): the roof tile pattern (rooftiles: PERIOD and height on a grid, with and without sharpness), the finer limits of the patterns (coarseLimit
// and levelsFor for every pattern), and relief() in the lay Down the slope ('slope') on height-field meshes: a gable roof (two pitches, level eaves), a hip roof, a
// lean-to with a level flat top and a standing wall, a steep and a shallow pitch, with grooves, bricks, rooftiles, knurl, at turns and sizes.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const R = await import(path.resolve(A + 'mesh/relief.js'));
const { Mesh } = await import(path.resolve(A + 'mesh.js'));
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? String(x) : x)));
const out = {};
out.patterns = R.PATTERNS;
out.period = R.PATTERNS.map((p) => [p, R.PERIOD[p]]);
out.heights = [];
for (const pattern of ['rooftiles', 'grooves', 'material']) for (const sharp of [0, 0.5]) for (let i = -3; i <= 9; i++) for (let j = -3; j <= 9; j++) out.heights.push([pattern, sharp, i * 0.137 - 0.02, j * 0.331 - 0.5, R.height(pattern, i * 0.137 - 0.02, j * 0.331 - 0.5, { sharp })]);
out.fine = [];
for (const pattern of [...R.PATTERNS, 'other']) for (const size of [0.01, 0.2]) { out.fine.push([pattern, size, R.coarseLimit(pattern, size)]); for (const [longest, corners] of [[0.5, 100], [0.05, 100], [3, 100000], [0.001, 10]]) out.fine.push([pattern, size, longest, corners, R.levelsFor(longest, pattern, size, corners)]); }
// height-field meshes: z = f(x, y) on an n × n grid of quads
const grid = (n, w, f) => { const pts = [], faces = []; for (let j = 0; j <= n; j++) for (let i = 0; i <= n; i++) { const x = (i / n) * w, y = (j / n) * w; pts.push([x, y, f(x, y)]); } for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) { const a = j * (n + 1) + i; faces.push([a, a + 1, a + n + 2, a + n + 1]); } return { pts, faces }; };
const meshes = {
  gable: grid(8, 4, (x) => (x < 2 ? x * 0.7 : (4 - x) * 0.7) + 1),
  hip: grid(8, 4, (x, y) => Math.min(Math.min(x, 4 - x), Math.min(y, 4 - y)) * 0.6 + 1),
  leanTo: grid(8, 4, (x) => (x < 2 ? 0 : (x - 2) * 1.5)),
  steep: grid(6, 3, (x) => x * 2.5),
  shallow: grid(6, 3, (x) => x * 0.05),
  flat: grid(4, 2, () => 0),
  wall: { pts: [[0, 0, 0], [3, 0, 0], [3, 0, 2], [0, 0, 2], [0, 0.1, 0], [3, 0.1, 0], [3, 0.1, 2], [0, 0.1, 2]], faces: [[0, 1, 2, 3], [5, 4, 7, 6], [4, 0, 3, 7], [1, 5, 6, 2], [3, 2, 6, 7], [4, 5, 1, 0]] },
};
out.meshes = fix(meshes);
out.relief = [];
for (const [name, g] of Object.entries(meshes)) {
  for (const [pattern, size, angle, sharp, seed] of [['grooves', 0.25, 0, 0, 1], ['rooftiles', 0.3, 0, 0, 1], ['rooftiles', 0.45, 30, 0.4, 1], ['bricks', 0.2, 0, 0, 1], ['knurl', 0.15, 15, 0.2, 3], ['bumps', 0.5, 0, 0, 1], ['rooftiles', 0.33, 0, 0, 2]]) {
    const p = { pattern, size, depth: 0.02, angle, sharp, seed, lay: 'slope' };
    const r = R.relief(Mesh.fromLists(g.pts, g.faces), p);
    out.relief.push({ mesh: name, p, P: Array.from(r.mesh.P.slice(0, r.mesh.nv * 3)), edge: r.edge, longest: r.longest, noUV: r.noUV });
  }
}
fs.writeFileSync(process.argv[2], JSON.stringify(fix(out)));
