// Oracle for clearance.rs (clearance.js: primDistance, clearanceBetween, clearancePairs, cloudFrame; CadCraft 0.17.0):
//   node clearance_oracle.mjs <0.17.0 app dir> > data/clearance_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const C = await imp('clearance.js');
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const L = (x1, y1, x2, y2) => ({ k: 'L', x1, y1, x2, y2 });
const A = (cx, cy, r, a0, a1) => ({ k: 'A', cx, cy, r, a0, a1 });
const circ = (cx, cy, r) => ({ ...A(cx, cy, r, 0, 2 * Math.PI), full: true });
const out = { prims: [], between: [], pairs: [], cloud: [] };
const P = Math.PI;
const prs = [
  ['lines-cross', L(0, 0, 10, 10), L(0, 10, 10, 0)], ['lines-parallel', L(0, 0, 10, 0), L(0, 3, 10, 3)], ['lines-apart', L(0, 0, 1, 0), L(5, 5, 8, 9)],
  ['lines-skew-end', L(0, 0, 10, 0), L(12, -3, 12, 4)], ['line-circle-hit', L(-10, 0, 10, 0), circ(0, 3, 3)], ['line-circle-miss', L(-10, 0, 10, 0), circ(0, 5, 3)],
  ['line-circle-inside', L(-1, 0, 1, 0), circ(0, 0, 10)], ['line-arc-miss', L(5, 0, 5, 10), A(0, 0, 3, 0, P / 2)], ['line-arc-hit', L(0, 2, 10, 2), A(0, 0, 3, 0, P / 2)],
  ['circles-apart', circ(0, 0, 2), circ(10, 0, 3)], ['circles-overlap', circ(0, 0, 2), circ(3, 0, 2)], ['circles-nested', circ(0, 0, 10), circ(1, 0, 2)],
  ['concentric', circ(0, 0, 10), circ(0, 0, 4)], ['arcs-apart', A(0, 0, 2, 0, P), A(0, 10, 2, P, 2 * P)], ['arcs-hit', A(0, 0, 5, 0, P), A(4, 0, 5, 0, P)],
  ['arc-far-side', A(0, 0, 2, P / 2, P), A(10, 0, 2, 0, P / 2)], ['degenerate', L(1, 1, 1, 1), L(1, 1, 1, 1)], ['point-line', L(2, 2, 2, 2), L(0, 0, 10, 0)],
  ['arc-circle', A(0, 0, 3, 0, P / 3), circ(10, 0, 2)], ['line-arc-endpoint', L(10, 10, 20, 10), A(0, 0, 3, 0, P / 2)],
];
for (const [name, p, q] of prs) out.prims.push({ name, p, q, r: fix(C.primDistance(p, q)) });
// entities
const E = (e, id) => ({ id, ...e });
const ents = [
  E({ type: 'line', x1: 0, y1: 0, x2: 10, y2: 0 }, 1), E({ type: 'line', x1: 0, y1: 3, x2: 10, y2: 3 }, 2), E({ type: 'circle', cx: 20, cy: 0, r: 2 }, 3),
  E({ type: 'circle', cx: 25, cy: 0, r: 2 }, 4), E({ type: 'poly', closed: true, pts: [{ x: 0, y: 10, b: 0 }, { x: 5, y: 10, b: 0 }, { x: 5, y: 15, b: 0.5 }, { x: 0, y: 15, b: 0 }] }, 5),
  E({ type: 'point', x: 2, y: 1.5 }, 6), E({ type: 'arc', cx: 40, cy: 0, r: 4, a0: 0, a1: 3 }, 7), E({ type: 'text', x: 0, y: 20, s: 'hello', h: 2 }, 8),
  E({ type: 'line', x1: 8, y1: -1, x2: 8, y2: 5 }, 9), E({ type: 'ellipse', cx: 30, cy: 12, rx: 5, ry: 2, rot: 0.3 }, 10), E({ type: 'line', x1: 100, y1: 100, x2: 110, y2: 120 }, 11),
  E({ type: 'dim', kind: 'linear', p1: { x: 0, y: 30 }, p2: { x: 10, y: 30 }, loc: { x: 5, y: 33 } }, 12),
];
out.ents = ents;
for (const [a, b] of [[1, 2], [1, 3], [3, 4], [1, 5], [6, 1], [6, 2], [7, 3], [8, 5], [1, 9], [10, 4], [11, 1], [12, 8], [2, 2], [5, 7]]) {
  const ea = ents.find((e) => e.id === a), eb = ents.find((e) => e.id === b);
  out.between.push({ a, b, r: fix(C.clearanceBetween(ea, eb, undefined)) });
}
const sets = [
  ['all', ents, null, {}], ['all-gap5', ents, null, { minGap: 5 }], ['all-limit3', ents, null, { limit: 3 }], ['gap0', ents, null, { minGap: 0 }],
  ['ab', ents.slice(0, 4), ents.slice(4, 8), { minGap: 100 }], ['ab-auto', ents.slice(0, 5), ents.slice(5), { limit: 4 }],
  ['same', ents.slice(0, 5), ents.slice(0, 5), { minGap: 4 }], ['one', [ents[0]], null, {}], ['none', [], null, {}],
];
for (const [name, a, b, o] of sets) out.pairs.push({ name, a: a.map((e) => e.id), b: b ? b.map((e) => e.id) : null, minGap: o.minGap ?? null, limit: o.limit ?? 200, r: fix(C.clearancePairs(a, b, o)) });
for (const [pa, pb, h] of [[{ x: 0, y: 0 }, { x: 10, y: 0 }, 1], [{ x: 1, y: 1 }, { x: 1.5, y: 1 }, 3], [{ x: 0, y: 0 }, { x: 0, y: 0 }, 0]]) out.cloud.push({ pa, pb, h, r: fix(C.cloudFrame(pa, pb, h)) });
console.log(JSON.stringify(out));
