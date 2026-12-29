// Oracle for laser/laser-rotary.js and laser/laser-register.js: runs the 0.17.0 JS and writes JSON.
// usage: JSAPP=<folder holding the 0.17.0 app/> node laser_small_oracle.mjs > laser_small_oracle.json   (default folder: cadcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'cadcraft-0.17.0';
const imp = (f) => import(pathToFileURL(path.resolve(app, 'app/laser', f)).href);
const R = await imp('laser-rotary.js'), G = await imp('laser-register.js');
const safe = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const out = {};
const machines = [
  {}, { rotary: null }, { rotary: { kind: 'chuck', axis: 'x', mmPerTurn: 120, objectDia: 40 } }, { rotary: { kind: 'roller', axis: 'y', rollerDia: 50, mmPerTurn: 360 } },
  { rotary: { kind: 'chuck', axis: 'y', mmPerTurn: 120, objectDia: 0 } }, { rotary: { kind: 'roller', axis: 'q', rollerDia: 30, mmPerTurn: 90 } },
];
const moves = [[{ x: 0, y: 0 }, { x: 10, y: 5 }, 1000], [{ x: 3, y: 3 }, { x: 3, y: 3 }, 500], [{ x: 0, y: 0 }, { x: 0, y: 20 }, 800], [{ x: 5, y: 1 }, { x: -7, y: 9 }, 1200]];
out.rotaryMove = machines.map((m) => moves.map(([a, b, f]) => safe(R.rotaryMove(m, a, b, f))));
const boxes = [null, { x0: 0, y0: 0, x1: 100, y1: 40 }, { x0: -10, y0: 5, x1: 150, y1: 300 }, { x0: 0, y0: 0, x1: 0, y1: 0 }];
out.rotaryStats = machines.map((m) => boxes.map((b) => safe(R.rotaryStats(m, b))));
out.fromTest = [[100, 90], [100, 0], [50, -3], [10, 360]].map(([s, d]) => R.mmPerTurnFromTest(s, d));
const pairs = [
  [[0, 0], [100, 0], [10, 20], [110, 20]], [[0, 0], [100, 0], [10, 20], [10, 120]], [[0, 0], [100, 0], [0, 0], [-100, 0]], [[0, 0], [100, 50], [5, 5], [104, 57]],
  [[0, 0], [10, 0], [0, 0], [100, 0]], [[0, 0], [100, 0], [3, 3], [3.2, 3.2]], [[10, 10], [60, 80], [-5, 3], [90, 40]], [[0, 0], [100, 0], [0, 0], [0, 50]], [[0, 0], [0, 100], [0, 0], [100, 0]],
];
out.fit = [];
for (const [a1, a2, b1, b2] of pairs) for (const sc of [false, true]) {
  const f = G.registerFit(a1, a2, b1, b2, sc);
  const rec = { args: [a1, a2, b1, b2, sc], fit: safe(f.ok ? { ok: f.ok, angle: f.angle, drawn: f.drawn, measured: f.measured, percent: f.percent, s: f.s } : f) };
  if (f.ok) { rec.mapped = [[0, 0], [10, 20], [-5, 7.5], [100, 100]].map(([x, y]) => safe(f.map({ x, y }))); rec.back = [[0, 0], [10, 20], [-5, 7.5]].map(([x, y]) => safe(f.unmap(f.map({ x, y })))); rec.comments = G.registerComments(f); }
  out.fit.push(rec);
}
const P = (x, y, b) => (b === undefined ? { x, y } : { x, y, b });
const shapes = [
  { loops: [[P(0, 0), P(100, 0), P(100, 50), P(0, 50)]] },
  { closed: false, loops: [[P(0, 0), P(50, 0), P(50, 30)]] },
  { loops: [[P(0, 0, 1), P(20, 0, 1)]] },
  { loops: [[P(5, 5), P(9, 5), P(9, 9), P(5, 9)]] },
  { closed: false, loops: [[P(0, 0), P(10, 10)], [P(0, 10), P(10, 0)]] },
  { closed: false, loops: [[P(0, 0), P(10, 0)], [P(20, 20), P(25, 22)], [P(5, -5), P(5, 5)]] },
  { loops: [[P(0, 0, 0.4), P(40, 0), P(40, 40, -0.3), P(0, 40)]] },
  { closed: false, loops: [[P(0, 0, 0.5), P(30, 0)]] },
  { closed: false, loops: [[P(0, 0), P(60, 0)], [P(1, 1)], 'x'] },
  { loops: [[P(0, 0), P(30, 0), P(30, 3, 2), P(0, 3)]] },
  {}, { loops: 'x' },
];
out.shapes = shapes.map((s) => safe(G.markPoints([s])));
out.shapesAll = safe(G.markPoints(shapes.slice(0, 11)));
out.shapesNone = [safe(G.markPoints(null)), safe(G.markPoints([]))];
const pts = [{ x: 0, y: 0 }, { x: 10, y: 10 }, { x: 3, y: 4 }];
out.nearest = [[{ x: 3, y: 3 }, 5], [{ x: 3, y: 3 }, 1], [{ x: 100, y: 100 }, 1000], [{ x: 0, y: 0 }, 0]].map(([at, w]) => safe(G.nearestPoint(pts, at, w)));
out.places = [safe(G.markPlaces({ x0: 0, y0: 0, x1: 100, y1: 50 })), safe(G.markPlaces({ x0: 5, y0: -5, x1: 10, y1: 20 }, 3))];
console.log(JSON.stringify(out));
