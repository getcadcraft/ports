// Node oracle for sketch-grid.js (0.17.0): everything but draw (a canvas call).
//   node tests/oracle_js/sketch_grid.mjs <partcraft-0.17.0>/app > tests/data/sketch_grid_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const G = await imp('sketch-grid.js');
const units = [null, undefined, {}, { unit: 'mm' }, { unit: 'cm' }, { unit: 'm' }, { unit: 'in' }, { unit: 'in', style: 'fraction' }, { unit: 'in', style: 'decimal' }, { unit: 'ft' }, { unit: 'ftin' }, { unit: 'own', mm: 7.5, mark: 'sp' }, { unit: 'own', mm: 0, mark: 'sp' }, { unit: 'own', mm: 12.7 }, { unit: 'bogus' }, { unit: '' }];
const out = { steps: [], stepFor: [], words: [], lines: [], floor: [], grid: [], draw: [], snap: [], consts: { MIN_PX: G.MIN_PX, GRID_MM: G.GRID_MM } };
for (const u of units) {
  out.steps.push({ u: jn(u), r: jn(G.stepsFor(u)) });
  for (const px of [undefined, 0, -1, 0.01, 0.3, 1, 3.7, 25, 1e6, NaN]) out.stepFor.push({ u: jn(u), px: jn(px ?? null), r: jn(G.stepFor(u, px)) });
  for (const mm of [0.1, 0.5, 1, 10, 25.4, 6.35, 3.175, 0.396875, 304.8, 30.48, 12.7, 38.1, 300, 1, 0.001, 1e5, 76.2, 7.5, 15, 22.5, 0, -5]) out.words.push({ u: jn(u), mm, r: G.stepWords(mm, u) });
  out.floor.push({ u: jn(u), own: null, r: jn(G.floorFor(u)) });
  out.floor.push({ u: jn(u), own: { step: 2.5, every: 4 }, r: jn(G.floorFor(u, { step: 2.5, every: 4 })) });
}
for (const [step, lo, hi, every] of [[10, 0, 100, undefined], [10, -35, 35, 5], [2.5, 0, 20, 4], [0.1, 0, 1, 10], [5, 3, 3, 5], [5, 10, 3, 5], [0, 0, 10, 5], [-1, 0, 10, 5], [1, 0, 4000, 5], [1, 0, 4001, 5], [1, 0, 4002, 5], [25.4, -100, 100, 1], [10, 0, 100, 0], [10, 0, 100, NaN], [3, 1e-10, 9, 3]]) out.lines.push({ step, lo, hi, every: jn(every ?? null), r: jn(G.lines(step, lo, hi, every)) });
for (const v of [null, undefined, 0, 'x', [], {}, { step: 5 }, { step: 5, every: 1 }, { step: 5, every: 64 }, { step: 5, every: 65 }, { step: 5, every: 0 }, { step: 5, every: 2.5 }, { step: 0.001 }, { step: 0.0009 }, { step: 100000 }, { step: 100001 }, { step: -1 }, { step: 'a' }, { step: 5, every: null }, { step: 5, every: '3' }, { step: 5, every: NaN }, { step: NaN }]) out.grid.push({ v: jn(v ?? null), r: jn(G.readGrid(v)) });
for (const own of [{ step: 10, every: 5 }, { step: 0.5, every: 4 }, { step: 0.01, every: 10 }, { step: 1, every: 1 }, { step: 3, every: 3 }, { step: 7, every: 2 }, { step: 100, every: 5 }]) for (const px of [undefined, 0, 0.001, 0.05, 0.5, 1, 4, 40, 4000, -3]) out.draw.push({ own, px: px ?? null, r: jn(G.drawStep(own, px)) });
for (const step of [0.1, 0.25, 1, 2.5, 25.4, 0.003]) for (const v of [0, 1, -1, 19.05, 19.049999999999997, 100.123456, 0.049, 0.05, 0.051, -0.05, 1e-9, 12345.6789, 2.5, -2.5, 0.125]) out.snap.push({ v, step, r: jn(G.snapTo(v, step)) });
console.log(JSON.stringify(out));
