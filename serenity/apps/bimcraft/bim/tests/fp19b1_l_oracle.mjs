// Node oracle for layoutMm and zAtOf of fence-bim.js (BimCraft 0.17.0); writes data/fp19b1_l_oracle.json.
//   node tests/fp19b1_l_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const F = await import(pathToFileURL(path.join(APP, 'fence-bim.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const pt = (x, y, z) => ({ x, y, z });
const L = { posts: [{ id: 'p1', kind: 'end', x: 0, y: 0.5, ground: 0.1, base: -0.5, top: 1.9, size: 0.1 }, { id: 'p2', kind: 'line', x: 2.4, y: 0.5, ground: 0.2, base: -0.4, top: 2, size: 0.1 }],
  panels: [{ id: 'a', a: pt(0, 0.5, 0.05), b: pt(2.4, 0.5, 0.15), height: 1.8, len: 2.4, plan: 'x', gapMax: 0.1, gapMin: 0 }], rails: [{ id: 'r', a: pt(0, 0, 1), b: pt(1, 1, 1.2), size: 0.05 }, { id: 's', a: pt(1, 0, 1), b: pt(1, 1, 1.2), size: 0.04 }],
  gates: [{ id: 'g', name: 'Gate', a: pt(3, 0, 0), b: pt(4, 0, 0), width: 1, height: 1.5, leaves: 1, normal: { x: 0, y: 1 } }], stats: { length: 5.5, spans: 2, steps: 0, panelArea: 4.32, railLength: 3.2, pickets: 0 }, problems: [{ code: 'gap', at: 1 }] };
const E = { posts: [], panels: [], rails: [], gates: [], stats: { length: 0, panelArea: 0, railLength: 0 }, problems: [] };
const cases = [L, E, { ...L, posts: [{ id: 'q', x: 0.0001, y: 1e-7, ground: 1.2345678, base: 0, top: 0.3333333, size: 0.075 }] }];
const out = { layout: cases.map((l) => ({ l: clean(l), out: clean(F.layoutMm(l)) })), z: [] };
const g = (x, y) => (x > 5000 ? null : x > 4000 ? undefined : x / 10 + y / 100);
for (const [x, y] of [[0, 0], [1, 2], [5, 5], [4.5, 1], [6, 0], [0.0123, 0.456]]) out.z.push({ x, y, ground: F.zAtOf(g)(x, y) });
out.z.push({ x: 1, y: 1, ground: null, none: F.zAtOf(null)(1, 1) });
fs.writeFileSync(path.join(OUT, 'fp19b1_l_oracle.json'), JSON.stringify(clean(out)));
console.log(out.layout.length, out.z.length);
