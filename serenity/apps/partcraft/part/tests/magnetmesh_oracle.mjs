// Node oracle for magnetmesh.js (0.17.0): the 2-D profile mesher (pure numbers, no wasm).
//   node tests/magnetmesh_oracle.mjs <partcraft-0.17.0>/app > tests/data/magnetmesh_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const MM = await import(pathToFileURL(path.join(appDir, 'magnetmesh.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const disc = (cx, cy, r, n) => Array.from({ length: n }, (_, i) => [cx + r * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)]);
const cases = [
  { name: 'empty', box: [0, 0, 10, 10], loops: [], size: 2 },
  { name: 'nosize', box: [0, 0, 10, 6], loops: [], size: null },
  { name: 'magnet', box: [-20, -20, 20, 20], loops: [{ region: 1, poly: rect(-5, -3, 5, 3) }], size: 3 },
  { name: 'two', box: [-20, -20, 20, 20], loops: [{ region: 1, poly: rect(-8, -4, 0, 4) }, { region: 2, poly: rect(0, -4, 8, 4) }], size: 2.5 },
  { name: 'nested', box: [-30, -30, 30, 30], loops: [{ region: 3, poly: rect(-12, -12, 12, 12) }, { region: 1, poly: rect(-4, -4, 4, 4) }], size: 4, minAngle: 25 },
  { name: 'disc', box: [-15, -15, 15, 15], loops: [{ region: 4, poly: disc(0, 0, 5, 16) }], size: 2, minAngle: 20 },
  { name: 'field', box: [-20, -20, 20, 20], loops: [{ region: 1, poly: rect(-5, -3, 5, 3) }], field: { base: 6, grow: 0.3, zones: [{ box: [-6, -4, 6, 4], h: 1 }] } },
  { name: 'polyzone', box: [-20, -20, 20, 20], loops: [{ region: 2, poly: disc(0, 0, 6, 12) }], field: { base: 5, grow: 0.5, zones: [{ poly: disc(0, 0, 8, 8), h: 1.5 }] } },
  { name: 'cap', box: [-20, -20, 20, 20], loops: [{ region: 1, poly: rect(-5, -3, 5, 3) }], size: 0.5, maxPoints: 300 },
  { name: 'sharp', box: [-10, -10, 10, 10], loops: [{ region: 1, poly: [[-5, -1], [5, 0], [-5, 1]] }], size: 3, maxPoints: 2000 },
  { name: 'badbox', box: [0, 0, 0, 5], loops: [], size: 1 },
  { name: 'touching', box: [-10, -10, 10, 10], loops: [{ region: 1, poly: rect(-4, -4, 0, 4) }, { region: 2, poly: rect(0, -4, 4, 4) }, { region: 5, poly: rect(-4, 4, 4, 8) }], size: 2 },
];
const calls = cases.map((c) => {
  let out;
  try {
    const size = c.field ? MM.sizeField(c.field) : c.size;
    const r = MM.meshProfile({ box: c.box, loops: c.loops, size, minAngle: c.minAngle ?? 20, maxPoints: c.maxPoints ?? 60000 });
    out = jn({ nodes: Array.from(r.nodes), tris: Array.from(r.tris), region: Array.from(r.region), stats: r.stats });
  } catch (e) { out = { threw: String(e.message) }; }
  return { c: jn(c), out };
});
const samples = [[0, 0], [3, 4], [-7, 2], [30, 30]].map(([x, y]) => ({ x, y, h: MM.sizeField({ base: 6, grow: 0.3, zones: [{ box: [-6, -4, 6, 4], h: 1 }, { poly: disc(0, 0, 8, 8), h: 2 }] })(x, y) }));
console.log(JSON.stringify({ calls, samples }));
