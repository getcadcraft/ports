// Oracle for shapes-shelf-stud.js (0.17.0) and the stud recipes of shapes-shelf.js (clampSizes, defaultSizes, wholeScaled).
// usage: JSAPP=<folder holding the 0.17.0 app/> node stud_oracle.mjs > stud_oracle.json   (default folder: modelcraft-0.17.0)
// Small bricks are written in full (pts, faces); bigger ones as a digest: counts, the sum of each coordinate, a face checksum
// (sum of index * (face number % 97 + 1) over all faces) and the first / last three points and faces.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const S = await import(pathToFileURL(path.resolve(app, 'app/shapes-shelf.js')).href);
const out = { cases: [], clamp: [], whole: [], defaults: {} };
const shapeOf = (m, full) => {
  const o = { np: m.pts.length, nf: m.faces.length, sum: [0, 1, 2].map((i) => m.pts.reduce((a, p) => a + p[i], 0)), chk: m.faces.reduce((a, f, k) => a + f.reduce((b, v) => b + v * (k % 97 + 1), 0) + f.length, 0), head: m.pts.slice(0, 3), tail: m.pts.slice(-3), fhead: m.faces.slice(0, 3), ftail: m.faces.slice(-3) };
  if (full) { o.pts = m.pts; o.faces = m.faces; }
  return o;
};
const base = S.defaultSizes('studBrick');
const brick = (o) => ({ ...base, ...o });
const sets = [
  ['default', {}], ['plate1x1', { nx: 1, ny: 1, kind: 1 }], ['tile2x2', { nx: 2, ny: 2, kind: 2, plates: 1 }], ['round', { kind: 4 }], ['round-x2', { kind: 4, bscale: 1 }],
  ['slope2x4', { kind: 3 }], ['slope1x3', { kind: 3, nx: 1, ny: 3, plates: 2 }], ['slope3x3-tall', { kind: 3, nx: 3, ny: 3, plates: 6 }], ['slope-plate', { kind: 3, plates: 1 }],
  ['brick1x1', { nx: 1, ny: 1, plates: 1 }], ['brick1x4', { nx: 1, ny: 4 }], ['brick3x1', { nx: 3, ny: 1, plates: 2 }], ['brick2x2', { nx: 2, ny: 2 }],
  ['x2', { bscale: 1 }], ['x4-3x3', { bscale: 2, nx: 3, ny: 3 }], ['fit0', { fit: 0 }], ['fit-max', { fit: 0.0005 }], ['thick-wall', { swall: 0.01, fit: 0 }],
  ['thin-studs', { studd: 0.001, studh: 0.0005 }], ['big-studs', { studd: 0.04 }], ['small-pitch', { pitch: 0.002, studd: 0.001 }], ['big', { nx: 6, ny: 8, plates: 4 }],
  ['no-tubes-wide-studd', { studd: 0.0075, fit: 0.0005 }], ['tall', { nx: 2, ny: 2, plates: 36 }],
];
for (const [name, o] of sets) {
  const sizes = S.clampSizes('studBrick', brick(o));
  const plan = S.studBrickPlan(sizes);
  const m = S.makeShape('studBrick', sizes);
  const small = m.pts.length < 400;
  out.cases.push({ name, fn: 'studBrick', sizes, plan: { ...plan, studs: plan.studs.length ? plan.studs : [], tubes: plan.tubes }, shape: shapeOf(m, small) });
}
for (const id of ['studHoles', 'studUnder', 'studsOnly']) {
  for (const [name, o] of [['default', {}], ['1x1', { nx: 1, ny: 1 }], ['3x2', { nx: 3, ny: 2 }], ['x2', { bscale: 1, nx: 2, ny: 3 }], ['hollow', { hollow: 0.004 }], ['fit', { fit: 0.0005 }], ['5x5', { nx: 5, ny: 5 }]]) {
    const sizes = S.clampSizes(id, { ...S.defaultSizes('studBrick'), hollow: 0, ...o });
    const m = S.makeShape(id, sizes);
    out.cases.push({ name: id + '-' + name, fn: id, sizes, plan: S.studPiecePlan(id, sizes), shape: shapeOf(m, m.pts.length < 400) });
  }
}
// clampSizes of hostile records
const hostile = [{}, { nx: 'abc', ny: NaN, plates: Infinity }, { nx: 3.5, ny: -4, plates: 99, kind: 9, bscale: 5 }, { kind: 1, plates: 7 }, { kind: 4, nx: 8, ny: 9 }, { fit: 1, pitch: 1, studd: -1 }, { hollow: 5 }, { nx: '3', ny: '2' }];
for (const id of ['studBrick', 'studHoles', 'studUnder', 'studsOnly']) for (const h of hostile) out.clamp.push({ id, in: h, out: S.clampSizes(id, h) });
for (const id of ['studBrick', 'studHoles', 'studUnder', 'studsOnly']) out.defaults[id] = S.defaultSizes(id);
const fs = [{ x: 1, y: 1, z: 1 }, { x: 1.6, y: 1, z: 2 }, { x: 0.1, y: 0.1, z: 0.1 }, { x: 3.5, y: 0.5, z: 1.5 }, { x: 100, y: 100, z: 100 }, { x: NaN, y: 2, z: 2 }, { y: 2 }, { x: 2.5, y: 0.25, z: 0.5 }];
for (const id of ['studBrick', 'studHoles', 'studUnder', 'studsOnly']) for (const sz of [{}, { kind: 1 }, { kind: 4 }, { nx: 5, ny: 7, plates: 9, bscale: 1 }]) for (const f of fs) out.whole.push({ id, sizes: sz, f: [f.x ?? null, f.y ?? null, f.z ?? null], out: S.wholeScaled(id, { ...S.defaultSizes('studBrick'), ...sz }, f) });
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
