// The Node oracle for walls/shape.js and quantities/rules.js of BimCraft 0.17.0 (draw/wall_geom.rs, draw/qty_rules.rs).
// Writes <out>/wall_geom_oracle.json.
//   node tests/wall_geom_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const imp = (f) => import(pathToFileURL(path.join(REL, 'app', f)).href);
const S = await imp('walls/shape.js'), Q = await imp('quantities/rules.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
const tryit = (fn) => { try { return { ok: clean(fn()) }; } catch (e) { return { threw: String(e.key || e.message) }; } };
const line1 = [[0, 2400], [2000, 2400], [3000, 3200], [6000, 3200]];
const hs = {
  top: { flat: () => 3000, slope: (p, s) => 2500 + 0.1 * s, prof: (p, s) => S.profileAt(line1, s), low: () => 5, nan: () => NaN, ypos: (p) => 2600 + 0.05 * p[1] },
  base: { zero: () => 0, ramp: (p, s) => 0.02 * s, step: (p, s) => (s > 2500 ? 300 : 0), neg: () => -200 },
};
// parse / format
const texts = ['', null, 'x', '{', '[]', '0', '{"profile":{"top":[[0,1],[5,2]]}}', '{"profile":{"bottom":[[0,1],[5,2]],"top":[[0,1]]}}', '{"profile":{"top":[[0,1],[5,"a"]]}}',
  '{"profile":{"top":[[0,1,2],[5,2]]}}', '{"profile":5}', '{"profile":{"top":null}}', '{"slant":[3]}', '{"slant":[3,-2]}', '{"slant":[0]}', '{"slant":[0,0]}', '{"slant":[3,2,1]}', '{"slant":[70]}', '{"slant":[]}',
  '{"slant":["3"]}', '{"attachTop":"abc","attachBase":"d"}', '{"attachTop":5}', '{"attachTop":"g","slant":[1.5],"profile":{"bottom":[[0,0],[1000.5,200]]}}', '{"profile":{"top":[[0,1],[5,2]]},"slant":[0,1e-12]}', '"str"', '[1,2]', 'true'];
const parse = texts.map((t) => { const o = S.parseShape(t); return { json: t, shape: clean(o), has: S.hasShape(o), fmt: S.formatShape(o) }; });
// profile
const lines = [null, [], [[0, 5]], [[0, 5], [10, 15]], [[0, 5], [10, 15], [10, 20], [20, 0]], line1];
const profile = [];
for (const l of lines) for (const s of [-5, 0, 3, 10, 10.0000001, 15, 2000, 2500, 5999, 6000, 7000]) profile.push({ line: l, s, out: tryit(() => S.profileAt(l, s)) });
const checks = [];
const chl = [null, [[0, 1]], [[0, 1], [5, 2]], [[0, 1], [5, 2], [5, 3]], [[0, 1], [5, 2], [4, 3]], [[-1, 1], [5, 2]], [[-1.5, 1], [5, 2]], [[0, 1], [101, 2]], [[0, 1], [102.5, 2]], [[0, 1], [NaN, 2]], [[0, 1], [5, Infinity]], [[-3, 1], [104, 2]]];
for (const l of chl) for (const L of [100, 0, 50.5]) for (const over of [undefined, [0, 0], [2, 3]]) checks.push({ line: clean(l), L, over: over ?? null, out: tryit(() => (S.checkProfile(l, L, over), 'ok')) });
const polys = [[[-100, -200], [3000, -200], [3000, 800], [-100, 800]], [[500, -1000], [1500, 1000], [-300, 600]], [[1000, 0], [1000, 1], [1001, 1]], [[0, 0], [10, 0], [10, 10], [0, 10]]];
const walls = [
  { a: [0, 0], b: [6000, 0], t: 200, height: 3000 }, { a: [100, 100], b: [4000, 2500], t: 300, height: 2800 }, { a: [0, 0], b: [0, 4000], t: 150, height: 3000, bulge: 0 },
  { a: [0, 0], b: [5000, 0], t: 250, height: 3000, bulge: 0.2 }, { a: [0, 0], b: [5000, 0], t: 250, height: 3000, bulge: -0.4 }, { a: [1000, 500], b: [1000, 4500], t: 200, height: 3200, bulge: 0.9 },
  { a: [0, 0], b: [0, 0], t: 200, height: 3000 }, { a: [0, 0], b: [3000, 0], t: 200, height: 3000, bulge: 1e-12 }, { a: [0, 0], b: [3000, 1000], t: 0, height: 3000, bulge: 0.1 },
];
const outlineOf = (w, ext = 0) => {
  const F = S.arcFrame(w);
  if (!F) { const L = Math.hypot(w.b[0] - w.a[0], w.b[1] - w.a[1]), u = [(w.b[0] - w.a[0]) / L, (w.b[1] - w.a[1]) / L], n = [-u[1], u[0]], h = w.t / 2;
    const P = (s, o) => [w.a[0] + u[0] * s + n[0] * o, w.a[1] + u[1] * s + n[1] * o];
    return [P(-ext, -h), P(L + ext, -h), P(L, h), P(0, h)]; }
  const pts = []; const N = 4;
  for (let k = 0; k <= N; k++) pts.push(F.toW([F.L * k / N, -w.t / 2]));
  for (let k = N; k >= 0; k--) pts.push(F.toW([F.L * k / N, w.t / 2]));
  return pts;
};
const breaksCases = [];
for (const w of walls) for (const ps of [polys, [polys[0]], [polys[1], polys[2]], []]) breaksCases.push({ wall: w, polys: ps, out: tryit(() => S.lineBreaks(w, ps)) });
const frames = walls.map((w) => { const F = S.arcFrame(w); return { wall: w, out: tryit(() => { if (!F) return null; return { C: F.C, R: F.R, sg: F.sg, theta: F.theta, L: F.L, toL: [[0, 0], [1500, 600], [2500, -50], [5000, 0], [-300, 40]].map((p) => F.toL(p)), toW: [[0, 0], [100, 50], [F.L / 2, -30], [F.L, 30]].map((p) => F.toW(p)), normal: [0, 100, F.L].map((s) => F.normal(s)) }; }) }; });
const bodies = [];
const slants = [undefined, [3], [4, -2], [10, 10]];
for (const w of walls) for (const [tk, bk, brk, sl] of [['flat', 'zero', [], undefined], ['prof', 'zero', [2000, 3000], undefined], ['slope', 'ramp', [1500, 2500.0004, -5, 99999], [3]], ['prof', 'step', [2000, 2500, 3000], [4, -2]], ['flat', 'neg', [100], [10, 10]], ['low', 'zero', [], undefined], ['ypos', 'ramp', [1000], [-5]], ['nan', 'zero', [], undefined]]) {
  for (const ext of [0, 120]) {
    const o = outlineOf(w, ext);
    bodies.push({ wall: w, outline: o, top: tk, base: bk, breaks: brk, slant: sl ?? null, out: tryit(() => { const b = S.shapeBody(w, o, { topAt: hs.top[tk], baseAt: hs.base[bk], breaks: brk, slant: sl }); return b; }) });
  }
}
const cuts = [];
for (const w of walls) for (const sl of slants) for (const cut of [500, 5000]) for (const [tk, bk] of [[null, null], ['prof', 'ramp'], ['flat', 'step']]) {
  const o = outlineOf(w, 0);
  cuts.push({ wall: w, outline: o, slant: sl ?? null, cut, top: tk, base: bk, out: tryit(() => S.cutOutline(w, o, { slant: sl, cut, topAt: tk ? hs.top[tk] : null, baseAt: bk ? hs.base[bk] : null })) });
}
const inpoly = [];
for (const p of polys) for (const q of [[0, 0], [500, 500], [1000, 0.5], [5, 5], [-5, 5], [3000, 800], [2999, 799]]) inpoly.push({ poly: p, p: q, out: S.inPoly(q, p) });
// quantities/rules.js
const wsides = [];
const oset = [[], [{ width: 900, height: 2100 }], [{ id: 'a', width: 900, height: 2100 }, { id: 'a', width: 900, height: 2100 }, { id: 'b', area: 1.5e6 }], [null, { area: 0 }, { width: -5, height: 3 }, { area: 'x' }],
  [{ id: 1, area: 1e6 }, { id: '1', area: 1e6 }], [{ area: 500000 }, { area: 500100 }, { area: 499900 }, { area: 1.2e6 }], [{ id: 0, area: 7e5 }, { id: 0, area: 7e5 }]];
const rules = [null, { minArea: 500000 }, { minArea: 500000, inclusive: false }, { minArea: 500000, inclusive: true }, { minArea: 0 }, { minArea: -1 }];
for (const o of oset) for (const r of rules) for (const g of [{ length: 5000, height: 3000 }, { length: 5000, height: 3000, gross: 12e6, cut: 1e6 }, { gross: 0 }, { length: 1000, height: 1000, cut: 5e6 }, { length: -1, height: 3 }, { length: 1e4, height: 3e3, cut: 100 }])
  wsides.push({ args: { ...g, openings: o, rule: r }, out: tryit(() => Q.wallSide({ ...g, openings: o, rule: r })) });
wsides.push({ args: {}, out: tryit(() => Q.wallSide({})) });
const measures = []; for (const g of [0, 5, 1e6, -3, NaN, Infinity]) for (const d of [[], [1], [2, 3], [1e7], [-1, 5], 4, 0]) measures.push({ g: clean(g), d: clean(d), out: tryit(() => Q.measure(g, d)) });
const deds = []; for (const a of [0, 1, 499899, 499900, 500000, 500100, 500101, 1e9, NaN]) for (const r of rules) deds.push({ a: clean(a), r, out: tryit(() => Q.deducts(a, r)) });
const oas = []; for (const h of [[], [1, 2], [5e6], 7, [500000, 600000]]) for (const r of rules) oas.push({ outer: 1e7, holes: h, r, out: tryit(() => Q.outlineArea(1e7, h, r)) });
const layerSets = [[], [{ t: 10, function: 'finish', mat: 'p' }, { t: 100, core: true }, { t: 10, function: 'finish', mat: 'q', materialId: 7 }], [{ t: 10, function: 'finish' }, { t: 20, function: 'finish', kind: 'cavity' }, { t: 5, function: 'finish', mat: 'z' }],
  [{ t: 10, core: true, function: 'finish' }, { t: 10, function: 'finish', mat: 'x' }, { t: 0, function: 'finish' }, null], [{ t: 10, function: 'finish', mat: 'a' }, { t: 12, function: 'finish', mat: 'b' }, { t: 10, function: 'finish', mat: 'c' }],
  [{ t: 5, function: 'finish', mat: 'a' }, { t: 50, core: true }, { t: 30 }, { t: 50, core: true }, { t: 5, function: 'finish', mat: 'b' }, { t: 5, function: 'finish', mat: 'c' }]];
const ffs = layerSets.map((l) => ({ layers: l, out: tryit(() => Q.finishFaces(l)) }));
const adds = [[], [{ gross: 5, deductions: 1, net: 4 }, null, { gross: -1, net: 'x' }, { gross: 1e6, deductions: 5e5, net: 5e5 }]].map((l) => ({ list: l, out: tryit(() => Q.addMeasures(l)) }));
const all = { parse, profile, checks, breaksCases, frames, bodies, cuts, inpoly, wsides, measures, deds, oas, ffs, adds };
fs.writeFileSync(path.join(out, 'wall_geom_oracle.json'), JSON.stringify(all));
console.log('bytes', fs.statSync(path.join(out, 'wall_geom_oracle.json')).size, 'bodies ok', bodies.filter((b) => b.out.ok).length, '/', bodies.length, 'cuts', cuts.length);
