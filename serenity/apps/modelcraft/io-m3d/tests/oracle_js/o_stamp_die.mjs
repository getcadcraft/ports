// MC_APP=<modelcraft-0.17.0>/app node o_stamp_die.mjs <out.json> <manifold-3d>/manifold.js <data/mold_stamp_die_oracle.json: its `solids` are the inputs>
// mold-solid.js (0.17.0) stampAndDie on the real manifold-3d 3.5.4 wasm: a cube, a plate, a sphere, a mushroom, a bowl, a slanted block, an open box, a lone triangle
// and an empty list (the triangles are read from the `solids` of the data file, they are not made here) under the 23 option sets below (cone/round/no keys, both
// layouts, the grip bar, four pull directions, hostile options). Each result is summed up: triangle counts, signed volume, area, distinct corners (count and sums), box.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.env.MC_APP || './app');
const M = await (await import(pathToFileURL(path.resolve(process.argv[3])).href)).default();
M.setup();
const { stampAndDie } = await import(path.join(APP, 'mold-solid.js'));
const solids = JSON.parse(fs.readFileSync(process.argv[4], 'utf8')).solids;
const OPTS = [{}, { key: 'round' }, { key: 'none' }, { layout: 'place' }, { grip: 'bar' }, { grip: 'bar', key: 'none' }, { step: 0.002, sheet: 0.002 },
  { step: 0.003, wall: 0.02, base: 0.008, keyR: 0.004, keyH: 0.006 }, { dir: [0, 0, -1], step: 0.003 }, { dir: [1, 0, 0], step: 0.003 },
  { dir: [0.3, -0.5, 0.8], step: 0.003, key: 'round', grip: 'bar' }, { sheet: 0 }, { gap: 0.001, step: 0.002 }, { wall: 0.001, step: 0.002 }, { maxTris: 3000 },
  { wall: 0 }, { sheet: -1 }, { base: 0 }, { keyR: 0 }, { keyR: 0, key: 'none' }, { step: -1 }, { gap: -0.1 }, { step: 0.001, maxTris: 20000 }];
const ALL = Array.from({ length: 23 }, (_, i) => i), SMALL = [0, 1, 2, 3, 4, 5, 6, 7, 21, 22];
const PLAN = { cube: ALL, plate: SMALL, sphere: ALL, mushroom: ALL, bowl: ALL, slanted: SMALL, open: SMALL, lone: SMALL, empty: SMALL };
const digest = (t) => {
  let vol = 0, area = 0; const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity], seen = new Map();
  for (const [a, b, c] of t) {
    vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2;
    for (const p of [a, b, c]) { for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], p[k]); hi[k] = Math.max(hi[k], p[k]); } seen.set(p.map((x) => Math.round(x * 1e8)).join(','), p); }
  }
  const us = [0, 1, 2].map((k) => [...seen.values()].reduce((s, p) => s + p[k], 0));
  return { tris: t.length, vol, area, uv: seen.size, us, lo, hi };
};
const sumUp = (a) => { let s = 0, w = 0; a.forEach((x, i) => { s += x; w += x * ((i % 13) + 1); }); return { n: a.length, s, w }; };
const cases = [];
for (const [name, list] of Object.entries(PLAN)) for (const oi of list) {
  const o = OPTS[oi], r = stampAndDie(M, solids[name], { step: 0.0025, ...o });   // a step of 0.0025 unless the set has one
  const out = r.ok
    ? { ok: true, notes: r.notes, stats: r.stats, die: digest(r.die), stamp: digest(r.stamp), dieFrame: digest(r.dieFrame), stampFrame: digest(r.stampFrame), frame: r.frame, h: sumUp(r.field.h), sf: sumUp(r.field.s), field: { nx: r.field.nx, ny: r.field.ny, x0: r.field.x0, y0: r.field.y0, dx: r.field.dx, dy: r.field.dy } }
    : r;
  cases.push({ s: name, oi, o, out });
}
fs.writeFileSync(process.argv[2], JSON.stringify({ cases, solids }, (k, v) => (typeof v === 'number' && !isFinite(v) ? (v > 0 ? '@inf' : v < 0 ? '@-inf' : '@nan') : v)));
