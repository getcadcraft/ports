// Oracle for laser/laser-image.js: runs the 0.17.0 JS on small grey pictures and writes JSON.
// usage: JSAPP=<folder holding the 0.17.0 app/> node laser_image_oracle.mjs > laser_image_oracle.json   (default folder: cadcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'cadcraft-0.17.0';
const L = await import(pathToFileURL(path.resolve(app, 'app/laser/laser-image.js')).href);
const arr = (a) => Array.from(a);
const out = {};
let seed = 5;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const pic = (w, h, f) => { const g = new Uint8Array(w * h); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) g[y * w + x] = f(x, y); return g; };
const pics = {
  ramp: [37, 23, pic(37, 23, (x, y) => Math.round(255 * x / 36))],
  noise: [20, 15, pic(20, 15, () => Math.floor(rnd() * 256))],
  ring: [31, 31, pic(31, 31, (x, y) => (Math.hypot(x - 15, y - 15) < 10 ? 30 : 230))],
  tiny: [1, 1, Uint8Array.of(90)],
};
out.spot = [];
for (const spot of ['dot', 'line', 'diamond', 'x']) for (const fu of [-0.5, -0.31, 0, 0.12, 0.5]) for (const fv of [-0.4, 0, 0.25, 0.5]) out.spot.push([spot, fu, fv, L.screenSpot(spot, fu, fv)]);
out.resample = [];
for (const [name, [w, h, g]] of Object.entries(pics)) for (const [c, r] of [[w, h], [10, 7], [53, 41], [5, 40], [1, 1], [0, 3]]) out.resample.push({ name, cols: c, rows: r, v: arr(L.resample(g, w, h, c, r)) });
out.dither = [];
const opts = [{}, { method: 'threshold' }, { method: 'threshold', threshold: 60, gamma: 1.8, invert: true }, { method: 'floyd', gamma: 0.6 }, { method: 'atkinson' }, { method: 'bayer', gamma: 2 }, { method: 'gray', levels: 4 }, { method: 'gray', levels: 1000 }, { method: 'gray', levels: NaN },
  { method: 'halftone' }, { method: 'halftone', lpi: 30, dx: 0.2, dy: 0.2, screenAngle: 15 }, { method: 'newsprint' }, { method: 'newsprint', spot: 'line', lpi: 20 }, { method: 'newsprint', spot: 'diamond', dx: 0.05, dy: 0.05 }, { method: 'newsprint', spot: 'bogus' }, { method: 'halftone', spot: 'line' }, { method: 'nonsense' }, { gamma: -3 }, { gamma: NaN, invert: true }];
for (const [name, [w, h, g]] of Object.entries(pics)) {
  const v = L.resample(g, w, h, Math.min(w, 24), Math.min(h, 16)), c = Math.min(w, 24), r = Math.min(h, 16);
  for (const o of opts) out.dither.push({ name, opts: JSON.parse(JSON.stringify(o, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? 'NaN' : x))), cols: c, rows: r, values: arr(v), v: arr(L.dither(v, c, r, o)) });
}
out.runs = [];
{
  const lv = L.dither(L.resample(pics.ring[2], 31, 31, 31, 31), 31, 31, { method: 'threshold' });
  for (const row of [0, 10, 15, 30]) out.runs.push({ row, levels: arr(lv), v: L.runs(lv, 31, 31, row) });
  out.runs.push({ row: 0, levels: [], v: L.runs(new Uint8Array(0), 0, 0, 0), cols: 0 });
}
const box = { x0: 0, y0: 0, x1: 40, y1: 30 };
const sq = [{ x: 5, y: 5 }, { x: 35, y: 5 }, { x: 35, y: 25 }, { x: 5, y: 25 }], hole = [{ x: 15, y: 10 }, { x: 25, y: 10 }, { x: 25, y: 20 }, { x: 15, y: 20 }], tri = [{ x: 0, y: 0 }, { x: 40, y: 0 }, { x: 20, y: 30 }];
out.coverage = [];
for (const [loops, o, cols, rows] of [[[sq], {}, 40, 30], [[sq, hole], {}, 40, 30], [[sq, hole], { side: 'outside' }, 40, 30], [[tri], { feather: 5 }, 40, 30], [[sq, hole], { feather: 3 }, 80, 60], [[sq], { side: 'outside', feather: 2 }, 20, 15], [[], {}, 5, 5], [[tri], { feather: 100 }, 13, 9]])
  out.coverage.push({ loops, o, cols, rows, v: arr(L.coverage(loops, box, cols, rows, o)) });
{
  const lv = L.dither(L.resample(pics.ramp[2], 37, 23, 40, 30), 40, 30, { method: 'floyd' });
  const cov = L.coverage([sq, hole], box, 40, 30, { feather: 3 });
  out.mask = { levels: arr(lv), cov: arr(cov), v: arr(L.maskLevels(lv, 40, 30, cov)) };
}
out.depth = [];
for (const o of [{}, { steps: 3, deep: 'light' }, { steps: 8, gamma: 2, invert: true }, { steps: 0 }, { steps: 100 }, { steps: NaN }, { steps: 2.9 }]) {
  const [w, h, g] = pics.ramp; const v = L.resample(g, w, h, 12, 6);
  out.depth.push({ o: JSON.parse(JSON.stringify(o, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? 'NaN' : x))), values: arr(v), v: L.depthSteps(v, 12, 6, o).map(arr) });
}
console.log(JSON.stringify(out));
