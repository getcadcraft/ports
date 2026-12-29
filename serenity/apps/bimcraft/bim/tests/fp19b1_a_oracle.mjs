// Node oracle for model-grids.js and model-footings.js (BimCraft 0.17.0), the pure rules, strips included. Writes data/fp19b1_a_oracle.json:
//   node tests/fp19b1_a_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
await imp('res-foundation.js');   // the app's own import order (model-footings and res-foundation import each other)
const G = await imp('model-grids.js'), F = await imp('model-footings.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn, args, f) => { let out; try { out = { ok: clean(f(...args)) }; } catch (e) { out = { throws: String(e.key ?? e.message) }; } cases.push({ fn, args, out }); };
// --- grids
for (const t of ['', '1', '9', 'A', 'H', 'I', 'N', 'O', 'Z', 'AZ', 'ZZ', 'A9', 'A1B', 'Grid 12', '007', 'a', 'x-', 'HZ', 'AI', null, undefined, '99999999999999999999']) run('nextTag', [t === undefined ? null : t], G.nextTag);
for (const t of ['', '1', 'A', 'A1', '1A', 'a2', null]) run('tagFamily', [t], G.tagFamily);
const L = (o) => run('gridLayout', [o], G.gridLayout);
L({}); L({ u: { count: 3 }, v: { count: 2 } });
L({ origin: [100, 50], angle: 30, u: { count: 4, spacing: [3000, 4000], first: '3' }, v: { count: 3, spacing: 5000, first: 'H' }, extend: 800 });
L({ u: { count: 5, spacing: [1000] }, v: { count: 0 } }); L({ u: { count: 2.9, spacing: [] }, v: { count: -4 } });
L({ u: { count: 3, spacing: 'x' }, v: { count: 2, first: 'Z' } }); L({ u: { count: 1 }, v: { count: 1 }, angle: 90 });
L({ u: { count: 3, spacing: [2000, null, 3000] }, v: { count: 4, spacing: [100, 200] } });
const ax = (tag, a, b, fam, style) => ({ tag, a, b, fam, ...(style ? { style } : {}) });
const GR = [ax('1', [0, -1500], [0, 7500], 'u'), ax('2', [6000, -1500], [6000, 7500], 'u'), ax('3', [14000, -1500], [14000, 7500], 'u', 's1'), ax('A', [-1500, 0], [15500, 0], 'v'), ax('B', [-1500, 5000], [15500, 5000], 'v'), ax('C', [-1500, 5000.4], [15500, 5000.4], 'v')];
const SK = [ax('1', [0, 0], [3000, 4000], 'u'), ax('2', [3000, 0], [0, 4000], 'u'), ax('3', [0, 0], [0, 0], 'u'), ax('4', [10, 0], [10, 1], 'u')];
for (const a of [[], GR, SK, [ax('x', [0, 0], [100, 0], 'v')]]) run('gridSnap', [a], G.gridSnap);
for (const d of [[0, 1], [1, 0], [1, 1], [0, 0], [-3, 0.2]]) { run('gridsInView', [GR, d], G.gridsInView); run('gridsInView', [SK, d], G.gridsInView); }
for (const t of ['1', '2', '3', 'A', 'B', 'C', 'nope']) run('gridSpacing', [GR, t], G.gridSpacing);
run('gridSpacing', [SK, '1'], G.gridSpacing); run('gridSpacing', [SK, '3'], G.gridSpacing);
const NAT = [ax('10', [0, 0], [0, 100], 'u'), ax('9', [500, 0], [500, 100], 'u'), ax('2', [900, 0], [900, 100], 'u'), ax('11', [1200, 0], [1200, 100], 'u')];
for (const t of ['10', '9', '2', '11']) run('gridSpacing', [NAT, t], G.gridSpacing);
for (const [t, v] of [['2', 5000], ['2', 0.5], ['2', NaN], ['2', Infinity], ['A', 1], ['B', 4999.9], ['nope', 5]]) run('gridSpacingMove', [GR, t, v], G.gridSpacingMove);
for (const a of [[], GR, GR.slice(0, 2), SK, NAT, [ax('a', [0, 0], [10, 0], 'v'), ax('b', [0, 0.2], [10, 0.2], 'v')]]) run('gridDims', [a], (x) => G.gridDims(x, (mm) => 'T' + Math.round(mm)));
// --- footings
for (const n of [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -1, NaN, 2.5]) { run('pileLayout', [n, 1350], F.pileLayout); run('capSize', [n, 1350, 450], F.capSize); }
run('capSize', [4, 1000, 300, 0], F.capSize); run('capSize', [9, 900, 600, 50], F.capSize);
const FT = [{ at: [0, 0], width: 1200, length: 800, angle: 0, top: -300 }, { at: [5000, 1000], width: 1000, length: 1000, angle: 30, top: -400 }, { at: [0, 0], width: 100, length: 100, angle: null, top: 0 }];
for (const f of FT) run('footingPoly', [f], F.footingPoly);
for (const p of [[0, 0], [600.4, 400.4], [600.6, 0], [5000, 1000], [5500, 1400], [5600, 1600], [-1, -1]]) run('footingAt', [FT, p], (l, q) => { const f = F.footingAt(l, q); return f ? l.indexOf(f) : null; });
run('footingAt', [[], [0, 0]], F.footingAt);
const SQ = (g, a, b, w, st = 1, top = -600) => ({ guid: g, storey: st, a, b, width: w, top });
const STR = [[SQ('s1', [0, 0], [6000, 0], 600), SQ('s2', [6000, 0], [6000, 4000], 600), SQ('s3', [6000, 4000], [0, 4000], 600), SQ('s4', [0, 4000], [0, 0], 600)],
  [SQ('t1', [0, 0], [6000, 0], 500), SQ('t2', [3000, 0], [3000, 3000], 400)], [SQ('u1', [0, 0], [4000, 0], 500, 1, -600), SQ('u2', [0, 100], [4000, 100], 500, 2, -600), SQ('u3', [0, 200], [4000, 200], 500, 1, -300.4)],
  [], [SQ('d1', [0, 0], [5000, 0], 500), SQ('d2', [0, 0], [5000, 0], 500)]];
for (const s of STR) run('stripOutlines', [s], (l) => [...F.stripOutlines(l)].map(([k, v]) => [k, v]));
for (const p of [[[0, 0], [4, 0], [4, 3], [0, 3]], [[0, 0], [4, 3], [4, 0]], []]) run('polyArea', [p], F.polyArea);
run('constants', [], () => ({ d: F.FOOTING_DEFAULTS, p: F.PILE_DEFAULTS, c: F.PILE_COUNTS, k: F.FOOTING_KINDS, pk: F.PILE_KINDS, ps: [F.FOOTING_PSET, F.PILE_PSET, G.GRID_PSET], b: G.BUBBLES, sd: F.STRIP_DEFAULTS, dim: G.GRID_DIM_PX }));
fs.writeFileSync(path.join(OUT, 'fp19b1_a_oracle.json'), JSON.stringify({ cases }));
