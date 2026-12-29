// Oracle for mline_edit.rs (mline-edit.js, CadCraft 0.17.0):
//   node mline_edit_oracle.mjs <0.17.0 app dir> > data/mline_edit_oracle.json
// Math.random is replaced by a counter so the mark ids it draws are the same on every run; the ids drawn are recorded and the
// Rust test hands them out in the same order.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const ML = await import(pathToFileURL(path.join(APP, 'mline-edit.js')).href);
let tick = 0;
Math.random = () => { tick++; return (tick * 0.123456789) % 1; };
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
let nid = 1;
const ln = (x1, y1, x2, y2, extra = {}) => ({ id: nid++, type: 'line', layer: '0', x1, y1, x2, y2, ...extra });
const poly = (pts, closed = false, extra = {}) => ({ id: nid++, type: 'poly', layer: '0', closed, pts: pts.map(([x, y, b]) => ({ x, y, b: b || 0 })), ...extra });
const mark = (id, n) => ({ xd: { CADCRAFT_MLINE: [[1000, id], [1070, n]] } });
// a run of n parallel lines, spacing s, along (x0,y0)-(x1,y1) through offsets centered on the axis
const run = (n, s, [x0, y0], [x1, y1], extra = {}) => {
  const L = Math.hypot(x1 - x0, y1 - y0), ux = (x1 - x0) / L, uy = (y1 - y0) / L, nx = -uy, ny = ux;
  return Array.from({ length: n }, (_, i) => { const o = (i - (n - 1) / 2) * s; return ln(x0 + nx * o, y0 + ny * o, x1 + nx * o, y1 + ny * o, extra); });
};
const out = { cases: [] };
const add = (name, kind, pool, firstI, secondI, fp, sp) => {
  tick = 0;
  const first = { e: pool[firstI], point: { x: fp[0], y: fp[1] } }, second = { e: pool[secondI], point: { x: sp[0], y: sp[1] } };
  const r = ML.planMledit(kind, first, second, pool);
  const drawn = Array.from({ length: tick }, (_, i) => 'ml' + (((i + 1) * 0.123456789) % 1).toString(36).slice(2, 12));
  out.cases.push({ name, kind, pool, first: { id: pool[firstI].id, x: fp[0], y: fp[1] }, second: { id: pool[secondI].id, x: sp[0], y: sp[1] }, drawn, r: fix(r) });
};
const kinds = ['CC', 'OC', 'MC', 'CT', 'OT', 'MT', 'CO'];
for (const [tag, build] of Object.entries({
  plain3x3: () => [...run(3, 1, [-10, 0], [10, 0]), ...run(3, 1, [0, -10], [0, 10])],
  marked3x2: () => { const a = run(3, 1, [-10, 0], [10, 0], mark('mA', 3)), b = run(2, 1.5, [0, -10], [0, 10], mark('mB', 2)); return [...a, ...b]; },
  tee: () => [...run(3, 1, [-10, 0], [10, 0]), ...run(3, 1, [0, -10], [0, 0])],
  corner: () => [...run(2, 1, [-10, 0], [0, 0]), ...run(2, 1, [0, 0], [0, 10])],
  corner3: () => [...run(3, 1, [-10, 0], [2, 0]), ...run(3, 1, [-2, -10], [-2, 10])],
  skew: () => [...run(3, 1, [-10, -4], [10, 4]), ...run(2, 2, [0, -10], [3, 10])],
  single: () => [ln(-10, 0, 10, 0), ln(0, -10, 0, 10)],
  polys: () => [poly([[-10, -1], [10, -1]]), poly([[-10, 1], [10, 1]]), poly([[-1, -10], [-1, 0], [-1, 10]]), poly([[1, -10], [1, 0], [1, 10]])],
})) {
  for (const kind of kinds) {
    for (const [pn, p] of [['a', [[-5, 0], [0, 5]]], ['b', [[5, 0], [0, -5]]], ['c', [[1, 0], [0, 1]]]]) {
      const pool = (nid = 1, build());
      const n = pool.length; 
      // the first pick: the first line of the first run; the second: the last of the pool
      add(`${tag}-${kind}-${pn}`, kind, pool, 0, n - 1, p[0], p[1]);
    }
  }
}
// closed poly in a run, an arc, other layer, same object, not an object type
{ nid = 1; const pool = [...run(2, 1, [-10, 0], [10, 0]), poly([[-3, -5], [3, -5], [3, 5], [-3, 5]], true), poly([[-6, -5], [-6, 5]])];
  for (const kind of kinds) add(`closed-${kind}`, kind, pool, 0, 2, [-5, 0], [0, 5]); }
{ nid = 1; const pool = [...run(2, 1, [-10, 0], [10, 0]), poly([[0, -5], [0, 0, 0.5], [0, 5]])];
  for (const kind of ['CC', 'CT']) add(`arc-${kind}`, kind, pool, 0, 2, [-5, 0], [0, 3]); }
{ nid = 1; const pool = [...run(2, 1, [-10, 0], [10, 0]), ...run(2, 1, [0, -10], [0, 10], { layer: 'other' })];
  for (const kind of kinds) add(`layers-${kind}`, kind, pool, 0, 2, [-5, 0], [0, 3]); }
{ nid = 1; const pool = run(2, 1, [-10, 0], [10, 0]);
  for (const kind of ['CC', 'OT']) add(`same-${kind}`, kind, pool, 0, 1, [-5, 0], [3, 0]); add('badkind', 'XX', pool, 0, 1, [0, 0], [0, 0]); }
{ nid = 1; const pool = [...run(2, 1, [-10, 0], [10, 0]), ln(0, -10, 0, 10, mark('m1', 2)), ln(5, -10, 5, 10, mark('m1', 2))];
  for (const kind of ['CC', 'MC']) add(`shared-${kind}`, kind, pool, 0, 2, [-5, 0], [0, 3]); }
// runOf
out.runs = [];
{ nid = 1; const pool = [...run(3, 1, [-10, 0], [10, 0]), ...run(3, 1, [0, -10], [0, 10]), poly([[20, 0], [20, 5], [25, 5]]), ln(-10, 5, 10, 5, mark('z', 2))];
  for (const i of [0, 1, 3, 6, 7]) out.runs.push({ pool, id: pool[i].id, r: ML.runOf(pool[i], pool) }); }
console.log(JSON.stringify(out));
