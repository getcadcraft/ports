// Node oracle for app/fence/index.js (the fence generator, BimCraft 0.17.0). Writes data/fp21b4_j_oracle.json:
//   node tests/fp21b4_j_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
// The ground under a fence is given as a small spec ({ kind: 'plane' | 'wave' | 'hole' | 'nan', ... }); the Rust test builds the same function.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const F = await import(pathToFileURL(path.join(APP, 'fence', 'index.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : typeof v === 'function' ? undefined : v)));
const zfn = (z) => { if (!z) return null; if (z.kind === 'flat') return () => z.z || 0; if (z.kind === 'plane') return (x, y) => z.a * x + z.b * y + z.c; if (z.kind === 'wave') return (x, y) => z.amp * Math.sin(x / z.w) + 0.1 * y; if (z.kind === 'hole') return (x, y) => (x > z.x ? null : 0.2 * x); if (z.kind === 'nan') return (x) => (x > z.x ? NaN : 0); return null; };
let seed = 2024; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f()); } catch (e) { out = { throws: String(e.message) }; } cases.push({ fn, args, out }); };
for (const u of ['m', 'ft', 'x', undefined, null]) add('defaults', [u === undefined ? null : u], () => F.defaults(u));
const P = (...xs) => xs.map(([x, y]) => ({ x, y }));
const R = (o) => ({ id: 'fc1', name: 'Fence', pts: P([0, 0], [20, 0]), closed: false, ...o });
const recs = [
  R({}), R({ pts: P([0, 0], [10, 0], [10, 8]) }), R({ pts: P([0, 0], [10, 0], [10, 8], [0, 8]), closed: true }), R({ pts: P([0, 0], [10, 0], [20, 3]), cornerDeg: 10 }),
  R({ pts: P([0, 0], [10, 0], [10, 8]), bulges: [0.3, -0.5] }), R({ pts: P([0, 0], [8, 0], [8, 6], [0, 6]), closed: true, bulges: [0, 0.4, 0, 0] }), R({ pts: P([0, 0], [6, 3], [12, 0], [18, 4]), smooth: true }),
  R({ pts: P([0, 0], [6, 3], [12, 0], [18, 4], [24, 0]), smooth: true, closed: false, style: 'rails', rails: 3 }), R({ pts: P([0, 0], [12, 0], [12, 12], [0, 12]), closed: true, smooth: true }),
  R({ style: 'rails', rails: 3, terrain: 'stepped' }), R({ style: 'pickets' }), R({ style: 'pickets', terrain: 'stepped', pts: P([0, 0], [14, 2]) }), R({ style: 'rails', pts: P([0, 0], [10, 0], [10, 8]), bulges: [0.4, 0] }),
  R({ style: 'pickets', pts: P([0, 0], [10, 0], [10, 8]), bulges: [0.5, 0] }), R({ gates: [{ s: 4, width: 3, name: 'Front' }] }), R({ gates: [{ s: 4, width: 7, name: 'Wide' }, { s: 15, width: 2, name: 'Back' }] }),
  R({ pts: P([0, 0], [10, 0], [10, 8]), gates: [{ s: 8, width: 4, name: 'Span' }] }), R({ gates: [{ s: 4, width: 3 }, { s: 5, width: 3 }] }), R({ pts: P([0, 0], [10, 0], [10, 8]), bulges: [0.5, 0], gates: [{ s: 3, width: 2, name: 'Arc' }] }),
  R({ pts: P([0, 0], [4, 0]), gates: [{ s: 0, width: 4, name: 'All' }] }), R({ pts: P([0, 0], [10, 0]), postSpacing: 0.6, gates: [] }), R({ height: 2.4, gap: 0.3, maxGap: 0.1 }), R({ pts: P([0, 0], [10, 0]), id: 'fc123456789' }),
  R({ pts: P([0, 0], [10, 0]), postSpacing: 3, embed: 1, postSize: 0.2 }), R({ pts: P([0, 0], [0.0000000001, 0]) }), R({ pts: P([0, 0], [10, 0], [10, 0], [10, 8]) }),
];
const zs = [null, { kind: 'flat', z: 0 }, { kind: 'flat', z: 1.5 }, { kind: 'plane', a: 0.1, b: 0.05, c: 0.3 }, { kind: 'wave', amp: 0.6, w: 3 }, { kind: 'hole', x: 12 }, { kind: 'nan', x: 5 }, { kind: 'plane', a: 0.3, b: 0, c: 0 }];
for (const units of ['m', 'ft']) for (const [i, rec] of recs.entries()) for (const z of (units === 'ft' ? (i % 6 === 0 ? [zs[3]] : []) : i < 12 ? [zs[0], zs[3], zs[5]] : [zs[0]])) { const r = { ...rec, units }; add('build', [r, z, units], () => F.build(r, { zAt: zfn(z), units })); }
for (const bad of [null, undefined, 5, 'x', [], {}, { id: 'fc1' }, { id: 'xx1', pts: P([0, 0], [1, 1]) }, { id: 'fc1', pts: P([0, 0]) }, { id: 'fc1', pts: P([0, 0], [1, 0]), closed: true }, { id: 'fc1234567890', pts: P([0, 0], [1, 1]) }, { id: 'fc1', pts: [{ x: 'a', y: 1 }, { x: 0, y: 0 }, { x: 5, y: 5 }] }, { id: 'fc1', pts: [{ x: 1e10, y: 1 }, { x: 0, y: 0 }, { x: 5, y: 5 }] }]) add('clean', [bad === undefined ? null : bad, 'm'], () => F.clean(bad, 'm'));
for (const o of [{ height: -1 }, { height: 101 }, { height: '2' }, { height: 3, postSize: 0, embed: 0, gap: 0, maxGap: 0, picketGap: 0, cornerDeg: 0, chordTol: 0.5, doubleFrom: 5, rails: 4 }, { rails: 9 }, { rails: 2.5 }, { rails: 8 }, { style: 'x' }, { style: 'rails', terrain: 'stepped' }, { terrain: 5 }, { name: '' }, { name: 'a\u0001b\u007fc' + 'x'.repeat(200) }, { type: 'T\n1', typeRef: 'ABCDEF12-3456' }, { typeRef: 'zz' }, { typeRef: 123456789 },
  { smooth: true, bulges: [0.1, 0.2] }, { bulges: [0, 0] }, { bulges: [2, -0.5, 'x', 0.1] }, { bulges: [0.5], closed: true }, { closed: 'true' }, { gates: [{ s: 3, width: 1, name: 'A\tB' }, { s: -1, width: 1 }, { s: 1, width: 0 }, { s: 1, width: 1000 }, null, { s: 1, width: 2 }, { s: '1', width: 1 }] }, { gates: 'x' }, { pts: [...P([0, 0], [3, 3]), null, { x: 1 }, { y: 2 }, 'p', [1, 2]] }]) { const r = R(o); add('clean', [r, 'ft'], () => F.clean(r, 'ft')); }
for (const rec of [recs[1], recs[4], recs[5], recs[6], recs[8], recs[14]]) { const r = F.clean(rec, 'm'); const segs = F.pathSegs(r); add('pathSegs', [clean(r)], () => segs.map((g) => ({ a: g.a, b: g.b, l: g.l, curved: g.curved, pt: [0, 0.1, 0.25, 0.5, 0.9, 1, -1, 2].map((f) => g.pt(f)), tan: [0, 0.3, 0.5, 1].map((f) => g.tan(f)) }))); }
for (const [old, next, how] of [[recs[14], { ...recs[14], pts: P([0, 0], [30, 0]) }, {}], [{ ...recs[1], gates: [{ s: 3, width: 1 }, { s: 12, width: 1 }] }, { ...recs[1], pts: P([0, 0], [5, 0], [10, 0], [10, 8]) }, { insert: 1 }], [{ ...recs[1], gates: [{ s: 3, width: 1 }, { s: 12, width: 1 }] }, { ...recs[1], pts: P([0, 0], [10, 8]) }, { remove: 1 }], [{ ...recs[1], gates: [{ s: 3, width: 1 }, { s: 12, width: 1 }] }, { ...recs[1], pts: P([10, 0], [10, 8]) }, { remove: 0 }], [{ ...recs[2], gates: [{ s: 3, width: 1 }, { s: 12, width: 1 }, { s: 25, width: 1 }] }, { ...recs[2], pts: P([0, 0], [10, 0], [12, 4], [10, 8], [0, 8]) }, { insert: 2 }], [{ ...recs[2], gates: [{ s: 3, width: 1 }, { s: 12, width: 1 }, { s: 25, width: 1 }] }, { ...recs[2], pts: P([0, 0], [10, 0], [0, 8]) }, { remove: 2 }], [{ ...recs[1], gates: [{ s: 3, width: 1 }] }, { ...recs[1], pts: [] }, {}], [{ ...recs[1], gates: undefined }, recs[1], {}], [{ ...recs[1], pts: [], gates: [{ s: 1, width: 1 }] }, recs[1], {}]]) add('carryGates', [clean(old), clean(next), how], () => F.carryGates(old, next, how));
const lay = (rec, units, z) => F.build({ ...rec, units }, { zAt: zfn(z), units });
for (const units of ['m']) for (const [i, rec] of recs.entries()) { if (![1, 2, 4, 6, 9, 10, 11, 13, 14, 15, 17].includes(i)) continue; for (const z of [i % 2 ? zs[3] : null]) {
  const r = { ...rec, units };
  add('schedule', [r, z, units], () => F.schedule(lay(rec, units, z), units));
  add('scheduleCsv', [r, z, units], () => F.scheduleCsv(lay(rec, units, z), units));
  if ([1, 14].includes(i)) add('planItems', [r, z, units], () => F.planItems(lay(rec, units, z), { mmPerUnit: 1 }));
  if (i === 1) add('ifcModel', [r, z, units], () => F.ifcModel(lay(rec, units, z), units));
  if ([10, 11, 13].includes(i)) add('pickets', [r, z, units], () => F.pickets(lay(rec, units, z), r));
  if ([2, 9, 14].includes(i)) add('parts', [r, z, units], () => F.parts(lay(rec, units, z), r));
} }
const items = [
  { kind: 'type', name: 'Picket fence', uuid: 'abcdef12-1234', type: { element: 'barrier', barrier: { subtype: 'fence', height: 1800, style: 'pickets', terrain: 'stepped', postSize: 100, postSpacing: 2400, rails: 3, railSize: 50, picketW: 90, picketGap: 10, panelThk: 30, gap: 50, maxGap: 150, embed: 600 } } },
  { kind: 'type', name: 'Guard', type: { element: 'barrier', barrier: { subtype: 'guard', height: 1100 } } }, { kind: 'type', name: 'x', type: { element: 'wall', barrier: { subtype: 'fence' } } },
  { kind: 'fence-type', name: 'Old', uuid: 'zzz', params: { height: 1.5, style: 'rails', terrain: 'raked', rails: 9, postSize: -1, embed: 1e3, gap: 0.1, maxGap: 'x' } }, { kind: 'fence-type', params: null }, { kind: 'fence-type', params: [] }, { kind: 'fence-type', name: 'A\nB', params: { height: 2.0, rails: 8 } },
  { kind: 'type', name: 'Big', type: { element: 'barrier', barrier: { subtype: 'fence', height: 2e6, postSpacing: 999999, rails: 0, style: 'glass' } } }, null, 5, 'x', [], {}, { kind: 'type' }, { kind: 'type', type: { element: 'barrier' } }, { kind: 'type', name: 'N', uuid: 'ABCDEF1234567890', type: { element: 'barrier', barrier: { subtype: 'fence', height: 0 } } },
];
for (const it of items) for (const u of ['ft', 'm']) add('typeFromItem', [it, u], () => F.typeFromItem(it, u));
for (const t of [JSON.stringify(items[0]), '\uFEFF' + JSON.stringify(items[0]), JSON.stringify({ ...items[0], format: 'cadcraft-library-item' }), JSON.stringify({ ...items[0], format: 'other' }), JSON.stringify(items[1]), '{', '', 'null', '[]', '5', JSON.stringify(items[3]), JSON.stringify({ ...items[3], format: undefined })]) add('typeFromFile', [t], () => F.typeFromFile(t));
fs.writeFileSync(path.join(OUT, 'fp21b4_j_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_j_oracle.json')).size);
