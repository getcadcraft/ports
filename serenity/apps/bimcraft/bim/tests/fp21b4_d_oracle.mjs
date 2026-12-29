// Node oracle for res-roofshape.js geometry (BimCraft 0.17.0). Writes data/fp21b4_d_oracle.json:
//   node tests/fp21b4_d_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const S = await import(pathToFileURL(path.join(APP, 'res-roofshape.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : typeof v === 'function' ? undefined : v)));
const cases = [];
const probes = []; for (let i = -1; i <= 11; i += 3) for (let j = -1; j <= 7; j += 3) probes.push([i * 1000 + 37, j * 1000 + 11]);
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const rot = (P, a) => P.map(([x, y]) => [x * Math.cos(a) - y * Math.sin(a) + 300, x * Math.sin(a) + y * Math.cos(a) - 200]);
const outlines = { r: rect(0, 0, 10000, 6000), rot: rot(rect(0, 0, 9000, 5000), 0.4), L: [[0, 0], [8000, 0], [8000, 3000], [4000, 3000], [4000, 7000], [0, 7000]], tri: [[0, 0], [8000, 0], [3000, 6000]], hex: [[2000, 0], [6000, 0], [8000, 3000], [6000, 6000], [2000, 6000], [0, 3000]], tilt: [[0, 0], [8000, 1000], [8000, 5000], [0, 5000]] };
const kindsOf = (n, k) => Array.from({ length: n }, (_, i) => (k === 'all' ? { kind: 'pitch' } : k === 'alt' ? { kind: i % 2 ? 'gable' : 'pitch' } : k === 'one' ? (i === 0 ? { kind: 'pitch' } : { kind: 'gable' }) : i === 2 ? null : { kind: 'pitch' }));
const summary = (p) => {
  if (p.error) return p;
  const o = { ...p }; delete o.under; delete o.shape; delete o.kinds; delete o.lines;
  o.under = probes.map((q) => (p.under ? p.under(q) : null));
  return o;
};
const shapes = [
  { kind: 'barrel', rise: 1500, springs: 'long' }, { kind: 'barrel', rise: 3000, springs: 'short' }, { kind: 'barrel', rise: 5000 }, { kind: 'barrel', rise: 1200, barsAlong: 800, barsAcross: 600, barW: 50, barD: 80 },
  { kind: 'barrel', rise: 3000, barsAlong: 100000, barsAcross: 600 }, { kind: 'barrel', rise: 0 }, { kind: 'barrel', rise: 2000, barsAlong: 50, barsAcross: 50 },
  { kind: 'mansard', lower: 70, upper: 20, brk: 2400 }, { kind: 'mansard', lower: 60, upper: 30, brk: 1500 }, { kind: 'mansard', lower: 20, upper: 30, brk: 1500 }, { kind: 'mansard', lower: 70, upper: 20, brk: 0 }, { kind: 'mansard', lower: 70, upper: 20, brk: 9000 }, { kind: 'mansard', lower: 95, upper: 20, brk: 1000 },
  { kind: 'profile', section: [[0, 0], [0.5, 1500], [1, 0]] }, { kind: 'profile', section: [[0, 0], [0.3, 1000], [0.7, 1000], [1, 200]], flip: true, springs: 'short' }, { kind: 'profile' }, { kind: 'profile', section: [[0, 0], [1, 1200]] },
];
for (const [name, P] of Object.entries(outlines)) for (const raw of shapes) for (const kk of ['all', 'alt', 'one', 'null']) for (const opt of [{}, { overhang: 400, plate: 2700, thickness: 150, fascia: 180, soffit: true }]) {
  if (['sq', 'tall', 'hex'].includes(name) && raw.kind === 'mansard' && kk !== 'all') continue;
  if (['sq', 'tall'].includes(name) && !opt.overhang) continue;
  if (kk !== 'all' && !(raw.kind === 'mansard')) continue;
  if (kk === 'null' && !['r', 'L'].includes(name)) continue;
  if (name === 'hex' && kk === 'alt') continue;
  const shape = S.readShape(raw); const kinds = kindsOf(P.length, kk);
  let out; try { out = clean(summary(S.shapedGeometry(P, kinds, shape, opt))); } catch (e) { out = { throws: String(e.message) }; }
  cases.push({ fn: 'shapedGeometry', args: [{ outline: P, kinds, shape: clean(shape), opt, name }], out });
}
cases.push({ fn: 'shapedGeometry', args: [{ outline: outlines.r, kinds: kindsOf(4, 'all'), shape: null, opt: {} }], out: clean(S.shapedGeometry(outlines.r, kindsOf(4, 'all'), null, {})) });
fs.writeFileSync(path.join(OUT, 'fp21b4_d_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_d_oracle.json')).size);
