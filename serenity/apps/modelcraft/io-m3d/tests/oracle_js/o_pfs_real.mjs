// MC_APP=<modelcraft-0.17.0>/app node o_pfs_real.mjs <out.json> <manifold-3d>/manifold.js <data/pictureframe_real_oracle.json: its option sets and button spots are the inputs>
// picture-frame-solid.js (0.17.0) with the real booleans: frameSolid over each option set of the data file (tabs, keyholes, turn buttons, deep, twin, hostile), the
// turn buttons' solids, and splitFrame on every third frame that was made, with print-solid.js booleanTris on manifold-3d 3.5.4 (cut = subtract, join = union).
// The triangles are summed up (counts, signed volume, area, distinct corners at 1e-6, box).
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.env.MC_APP || './app');
const M = await (await import(pathToFileURL(path.resolve(process.argv[3])).href)).default();
M.setup();
const PS = await import(path.join(APP, 'print-solid.js'));
const PF = await import(path.join(APP, 'picture-frame-solid.js'));
const input = JSON.parse(fs.readFileSync(process.argv[4], 'utf8'));
const cut = (keep, cutters) => PS.booleanTris(M, [keep], [cutters], 'subtract');
const join = (list) => PS.booleanTris(M, list, [], 'union');
const digest = (t) => {
  let vol = 0, area = 0; const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity], seen = new Map();
  for (const [a, b, c] of t) {
    vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2;
    for (const p of [a, b, c]) { for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], p[k]); hi[k] = Math.max(hi[k], p[k]); } seen.set(p.map((x) => Math.round(x * 1e6)).join(','), p); }
  }
  const us = [0, 1, 2].map((k) => [...seen.values()].reduce((s, p) => s + p[k], 0));
  return { tris: t.length, vol, area, uv: seen.size, us, lo, hi };
};
const results = [];
let made = 0;
for (const row of input.results) {
  const o = row.o;
  let f;
  try { f = PF.frameSolid({ ...o, cut, join }); } catch (e) { results.push({ o, err: { code: e.code, message: e.message } }); continue; }
  const ok = { stats: f.stats, spots: f.spots, tris: digest(f.tris) };
  if (made++ % 3 === 0) ok.split = PF.splitFrame(f, { cut, join, gap: 12 }).map((p) => ({ index: p.index, dx: p.dx, dy: p.dy, stats: p.stats, tris: digest(p.tris) }));
  results.push({ o, ok });
}
const solids = input.helpers.solids.map((r) => { const m = PF.buttonSolids(r.b, r.play, cut); return { b: r.b, play: r.play, pocket: digest(m.pocket), pin: digest(m.pin), head: digest(m.head), bar: digest(m.bar) }; });
fs.writeFileSync(process.argv[2], JSON.stringify({ results, helpers: { solids } }));
