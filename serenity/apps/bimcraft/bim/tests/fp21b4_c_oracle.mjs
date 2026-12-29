// Node oracle for res-roofcurved.js (BimCraft 0.17.0). Writes data/fp21b4_c_oracle.json:
//   node tests/fp21b4_c_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const R = await imp('res-roofcurved.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : typeof v === 'function' ? undefined : v)));
const cases = [];
const run = (fn, args, f) => { let out; try { out = clean(f(...args)); } catch (e) { out = { throws: String(e.key ?? e.message) }; } cases.push({ fn, args: clean(args), out }); };
const rects = [{ x0: 0, y0: 0, x1: 10000, y1: 6000 }, { x0: 0, y0: 0, x1: 6000, y1: 10000 }, { x0: -500, y0: 200, x1: 5500, y1: 4200 }, { x0: 0, y0: 0, x1: 0, y1: 5 }, { x0: 0, y0: 0, x1: 4000, y1: 4000 }, [[0, 0], [8000, 0], [8000, 5000], [0, 5000]], [[0, 0], [8000, 1000], [8000, 5000], [0, 5000]], [[0, 0], [5000, 5000], [0, 5000], [5000, 0]], [[0, 0], [10, 0], [10, 5]], [[100, 100], [100, 5100], [8100, 5100], [8100, 100]]];
const under = (r) => { const probe = [[0, 0], [5000, 3000], [5000, 0], [5000, 6000], [5000, -100], [5000, 6100], [5000, 6700], [-10, 3000], [10000, 3000], [10001, 3000], [2500, 1500], [1000, 2999], [3000, 3000], [-200, 3200]]; return probe.map((p) => r.underside(p)); };
const barrel = (rect, o) => { const r = R.barrelRoof(rect, o); return r.error ? r : { ...r, under: under(r) }; };
for (const rect of rects) for (const o of [{ rise: 1500 }, { rise: 3000 }, { rise: 3500 }, { radius: 4000 }, { radius: 2000 }, { rise: 1000, eave: 300, thickness: 150, curves: 8 }, { rise: 1000, along: 'y', curves: 1.6 }, { rise: 3000, eave: 300 }, {}, { rise: -3, radius: 3500 }, { rise: 1000, eave: 500, along: 'x' }]) run('barrelRoof', [rect, o], barrel);
const loops = {
  tri: [{ x: 0, y: 0 }, { x: 4000, y: 0 }, { x: 2000, y: 1500 }],
  house: [{ x: 0, y: 0 }, { x: 6000, y: 0 }, { x: 6000, y: 2000 }, { x: 3000, y: 3500 }, { x: 0, y: 2000 }],
  arc: [{ x: 0, y: 0 }, { x: 6000, y: 0, bulge: 0 }, { x: 6000, y: 1000, bulge: -0.4 }, { x: 0, y: 1000 }],
  bulgebase: [{ x: 0, y: 0, bulge: 0.3 }, { x: 5000, y: 0 }, { x: 5000, y: 1500 }, { x: 0, y: 1500 }],
  fold: [{ x: 0, y: 0 }, { x: 4000, y: 0 }, { x: 4000, y: 2000 }, { x: 2000, y: 1000 }, { x: 3000, y: 3000 }, { x: 0, y: 2000 }],
  flat: [{ x: 0, y: 0 }, { x: 0, y: 5 }, { x: 0, y: 10 }],
  cw: [{ x: 0, y: 0 }, { x: 0, y: 2000 }, { x: 3000, y: 3000 }, { x: 6000, y: 2000 }, { x: 6000, y: 0 }],
  saw: [{ x: 0, y: 0 }, { x: 5000, y: 0 }, { x: 5000, y: 3000 }, { x: 0, y: 1000 }],
  slanted: [{ x: 0, y: 500 }, { x: 5000, y: 0 }, { x: 5000, y: 3000 }, { x: 0, y: 1000 }],
  tol: [{ x: 0, y: 0 }, { x: 5000, y: 0 }, { x: 5000.0000001, y: 2000 }, { x: 2500, y: 2500 }, { x: 0, y: 2000 }],
  two: [{ x: 0, y: 0 }, { x: 5000, y: 0 }],
};
for (const [n, l] of Object.entries(loops)) run('sectionOfProfile', [l], R.sectionOfProfile);
run('sectionOfProfile', [null], R.sectionOfProfile);
const proj = (rect, o) => { const r = R.profileRoof(rect, o); return r.error ? r : { ...r, under: under(r) }; };
const secs = [[[0, 0], [0.5, 1500], [1, 0]], [[0, 0], [0.3, 1000], [0.7, 1000], [1, 200]], [[0, 100], [1, 1100]], [[0, 0], [1, 0]], [[0, 0], [0, 100], [1, 0]], [[0, 0], [0.1, 3000], [1, 0]], [[0, 0]], null, [[0, 0], [0.5, 1500], [0.5, 1500], [1, 0]]];
for (const section of secs) for (const rect of [rects[0], rects[1], rects[5], rects[7], rects[3]]) for (const o of [{}, { eave: 400 }, { eave: 400, flip: true, along: 'y', thickness: 100 }, { eave: -5 }]) run('profileRoof', [rect, { section, ...o }], proj);
for (const [lower, upper, breakHeight, half] of [[60, 30, 2000, 5000], [70, 20, 1500, 4000], [30, 60, 1000, 3000], [60, 30, 0, 5000], [60, 30, 9000, 5000], [89.5, 20, 1000, 4000], [1, 0.5, 100, 500], [60, 30, 2000, 1000], ['60', 30, 2000, 5000], [60, 30, 2000, NaN], [45, 45, 1000, 3000]]) run('mansardProfile', [{ lower, upper, breakHeight, half }], (o) => { const r = R.mansardProfile(o); return r.error ? r : { ...r, z: [-1, 0, 100, 500, 1000, 1500, 2000, 3000, 4999, 5000, 9999].map((d) => r.z(d)) }; });
for (const o of [{ length: 6000, width: 3000, alongSpacing: 1000, acrossSpacing: 750 }, { length: 6000, width: 3000, alongCount: 4, acrossCount: 3 }, { length: 6000, width: 3000, alongSpacing: 1000, acrossCount: 2.6, barWidth: 100 }, { length: 6000, width: 3000, alongSpacing: 1000 }, { length: 0, width: 3000, alongSpacing: 1000, acrossSpacing: 1000 }, { length: 100, width: 3000, alongCount: 5, acrossSpacing: 1000, barWidth: 50 }, { length: 6000, width: 3000, alongSpacing: 1000, acrossSpacing: 750, barWidth: -1 }, { length: 6000, width: 3000, alongSpacing: 5000, acrossSpacing: 7000, barWidth: 0 }, { length: 6000, width: 3000, alongSpacing: 1e-9, acrossSpacing: 1000 }]) run('glazedPanes', [o], R.glazedPanes);
for (const raw of [null, undefined, '', 'x', '{"on":false}', '{}', '[]', 'null', '5', '{"edges":[]}', '{"edges":[1,2,2,"3",3.5,-1,1000,999,"x",null,true]}', { edges: 'all', along: 300, across: '400', barW: 5, barD: 400 }, { edges: [0], along: '', across: null, barW: 200, barD: 20 }, { on: false }, { edges: 'none' }, { edges: [1000, 2000] }, { along: 200, across: 5000, barW: 10, barD: 300 }, JSON.stringify({ edges: [3, 1], along: 700.5 }), true, 7]) { run('cleanGlazing', [raw], R.cleanGlazing); run('glazingText', [R.cleanGlazing(raw)], R.glazingText); }
const plane = [[0, 0], [6000, 0], [6000, 3000], [0, 3000]], tri = [[0, 0], [6000, 0], [3000, 3000]], trap = [[0, 0], [6000, 0], [4500, 3000], [1500, 3000]], L = [[0, 0], [6000, 0], [6000, 1500], [2000, 1500], [2000, 3000], [0, 3000]];
for (const p of [plane, tri, trap, L, [[0, 0], [10, 0], [10, 10]]]) for (const o of [{ along: 600, across: 600 }, { along: 1000, across: 500, barW: 80 }, { along: 100, across: 100 }, { along: 0, across: 600 }, { along: 600, across: 600, barW: 2000 }, { along: 3000, across: 3000, barW: 0 }]) run('glazePlane', [p, o], R.glazePlane);
fs.writeFileSync(path.join(OUT, 'fp21b4_c_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_c_oracle.json')).size);
