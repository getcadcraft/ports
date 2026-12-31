// Node oracle for resizehole.js (0.17.0): moveAxes, resizeholeStart, resizeholeProblem, readResizehole, usesResizehole.
//   node tests/oracle_js/resizehole.mjs <partcraft-0.17.0>/app > tests/data/resizehole_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const R = await imp('resizehole.js');
const out = { axes: [], start: [], problem: [], read: [], uses: [] };
for (const d of [[1, 0, 0], [0, 1, 0], [0, 0, 1], [-1, 0, 0], [0, -1, 0], [0, 0, -1], [1, 1, 0], [1, 1, 1], [0, 0.6, 0.8], [-0.3, 0.2, 0.9], [0, 0, 2], [3, 0, 0], [0.9999999, 1e-4, 0], [0.99999999, 1e-3, 0], [-1, -1, -1], [0, -1e-10, 1e-12], [0, -0.7, 0.7], [1e-10, -0.7, 0.7], [-1e-10, -0.7, 0.7], [0, 0, 0], [0, 1e-12, 0]]) out.axes.push({ d, r: jn(R.moveAxes(d)) });
for (const f of [null, undefined, {}, { r: 3 }, { r: 0 }, { r: -1 }, { r: 1.23456789 }, { r: 0.0000004 }, { r: 'x' }, { r: 12.7 }, { r: 1e9 }]) out.start.push({ f: jn(f ?? null), undef: f === undefined, r: jn(R.resizeholeStart(f)) });
for (const f of [{ diameter: 5, moveU: 0, moveV: 0 }, { diameter: 0, moveU: 0, moveV: 0 }, { diameter: -1, moveU: 0, moveV: 0 }, { diameter: 1e5, moveU: 0, moveV: 0 }, { diameter: 100001, moveU: 0, moveV: 0 }, { diameter: '5', moveU: 0, moveV: 0 }, { diameter: NaN, moveU: 0, moveV: 0 }, { diameter: Infinity, moveU: 0, moveV: 0 }, { moveU: 0, moveV: 0 }, { diameter: 5, moveU: 1e5, moveV: -1e5 }, { diameter: 5, moveU: 100001, moveV: 0 }, { diameter: 5, moveU: 0, moveV: -100001 }, { diameter: 5, moveU: '1', moveV: 0 }, { diameter: 5, moveU: 0 }, { diameter: 5, moveU: null, moveV: 0 }, { diameter: 5, moveU: NaN, moveV: 0 }]) out.problem.push({ f: jn(f), r: jn(R.resizeholeProblem(f)) });
const ids = new Set(['f1', 'f2']), c = { goodName: (n) => typeof n === 'string' && /^[A-Za-z]\w*$/.test(n), nameFeatures: (n) => n.split('.').slice(0, 2), ids };
const reads = [{ faces: [], diameter: 4 }, { faces: [{ name: 'f1.top' }], diameter: 4.5, moveU: 1, moveV: -2 }, { faces: [{ name: 'f1', at: [1, 2, 3] }] }, { faces: [{ name: 'f1', at: [1, 2] }] }, { faces: [{ name: 'f1', at: [1, 2, 'x'] }] }, { faces: [{ name: 'f1', at: [1, 2, 1e9] }] }, { faces: [{ name: 'f1', at: [1, 2, 1.1e9] }] }, { faces: [{ name: 'f1', at: null }] }, { faces: [{ name: 'f1', at: 5 }] },
  { faces: [{ name: 'f1' }, { name: 'f2' }] }, { faces: [{ name: 'zz' }] }, { faces: [{ name: 5 }] }, { faces: [null] }, { faces: 'x' }, {}, { faces: [], diameter: -5 }, { faces: [], diameter: 5, moveU: 1e6 }, { faces: [], diameter: null, moveU: null, moveV: null }, { faces: [{ name: 'f1' }], diameter: '5' }, { faces: { length: 0 } }, { faces: [{ name: 'f1', at: [0, 0, 0], junk: 1 }] }];
for (const f of reads) { const g = { name: 'Resize 1', type: 'resizehole' }; const r = tryit(() => R.readResizehole(f, g, c)); out.read.push({ f: jn(f), r, g: jn(g) }); }
for (const p of [{ features: [] }, { features: [{ type: 'box' }] }, { features: [{ type: 'box' }, { type: 'resizehole' }] }]) out.uses.push({ p, r: R.usesResizehole(p) });
out.base = R.RESIZEHOLE_BASE;
console.log(JSON.stringify(out));
