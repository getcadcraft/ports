// The Node oracle for hazard.js (BimCraft 0.17.0). Writes <out-dir>/hazard_oracle.json.
//   node tests/oracle_js/hazard.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { write, release } from './pure.mjs';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
// jacobi is not exported: run a copy of hazard.js with an export line added
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hazard-'));
fs.writeFileSync(path.join(tmp, 'hazard.js'), fs.readFileSync(path.join(release(process.argv[3]), 'app', 'hazard.js'), 'utf8') + '\nexport { jacobi };\n');
const H = await import(pathToFileURL(path.join(tmp, 'hazard.js')).href);
const tr = (f) => { try { return { ok: f() }; } catch (e) { return { err: String(e.message).slice(0, 50) }; } };
const arr = (x) => (x instanceof Float64Array ? Array.from(x) : x);
const flat = (o) => JSON.parse(JSON.stringify(o, (k, v) => (v instanceof Float64Array ? Array.from(v) : v === Infinity ? '$Inf' : v === -Infinity ? '$-Inf' : typeof v === 'number' && Number.isNaN(v) ? '$NaN' : v)));
const out = { flood: [], push: [], wind: [], jac: [], build: [], unif: [], ground: [], quake: [], sway: [] };
const rooms = [{ id: 'A', name: 'Ground', floor: 0, area_m2: 20 }, { id: 'B', name: 'Hall', floor: 0.1, area_m2: 10 }, { id: 'C', name: 'Up', floor: 3, area_m2: 15 }, { id: 'D', floor: -1.2, area_m2: 8 }, { id: 'E', name: 'Dry', floor: 1.5, area_m2: 5 }];
const ops = [{ a: 'A', b: null, sill: 0.9 }, { a: 'A', b: 'B', sill: 0 }, { a: 'B', b: 'C', sill: 0.2 }, { a: 'D', b: 'A', sill: 0.1 }, { a: 'E', b: 'B', sill: 1.8 }, { a: 'D', b: null }];
const hydros = [[[0, 0], [3600, 2], [7200, 0.5]], [[0, -1], [600, 0.2], [1200, 4]], [[0, 0], [100, 0]], [[0, 1]], [], [[7200, 1], [0, 0], [3600, 3.5]], [[0, 0], [90, 2.5]]];
for (const h of hydros) for (const dt of [60, 600, 45.5]) out.flood.push({ hydro: h, dt, out: tr(() => flat(H.floodRun({ rooms, openings: ops, hydrograph: h, dt }))) });
out.flood.push({ hydro: hydros[0], dt: 0, out: tr(() => flat(H.floodRun({ rooms, openings: ops, hydrograph: hydros[0], dt: 0 }))) });
out.flood.push({ hydro: hydros[0], dt: -5, out: tr(() => flat(H.floodRun({ rooms, openings: ops, hydrograph: hydros[0], dt: -5 }))) });
out.flood.push({ hydro: hydros[0], dt: 600, ops: [{ a: 'A', b: null, sill: 0 }, { a: 'A', b: 'ZZ', sill: 0 }], out: tr(() => flat(H.floodRun({ rooms, openings: [{ a: 'A', b: null, sill: 0 }, { a: 'A', b: 'ZZ', sill: 0 }], hydrograph: hydros[0], dt: 600 }))) });
out.flood.push({ hydro: hydros[0], dt: 600, ops: [], out: tr(() => flat(H.floodRun({ rooms, openings: [], hydrograph: hydros[0], dt: 600 }))) });
for (const d of [0, 0.1, 1, 2.5, -1, 1e3, NaN]) out.push.push({ d, out: flat(H.wallPush(d)) });
const st = [{ z: 1.5, h: 3, width: 12 }, { z: 4.5, h: 3, width: 12 }, { z: 7.5, h: 3, width: 12 }, { z: 10.5, h: 3, width: 10 }, { z: 30, h: 3.5, width: 8 }];
for (const a of [{ V10: 30, storeys: st }, { V10: 40, alpha: 0.25, G: 1.5, cpWind: 0.7, cpLee: 0.3, storeys: st, rho: 1.2 }, { V10: 0, storeys: st }, { V10: 30, storeys: [] }, { V10: 30 }, { V10: -3, storeys: st }, { V10: NaN, storeys: st }, { V10: 25, storeys: [{ z: 0, h: 3, width: 5 }, { z: -3, h: 3, width: 5 }] }]) out.wind.push({ a, out: tr(() => flat(H.windRun(a))) });
const bs = [{ m: [1e5], k: [2e7] }, { m: [1e5, 1e5], k: [2e7, 2e7] }, { m: [2e5, 1.5e5, 1e5, 1e5, 5e4], k: [9e7, 8e7, 6e7, 5e7, 3e7] }, { m: [1e5, 1e5], k: [2e7] }, { m: [], k: [] }, { m: [1e5, 0], k: [1, 1] }, { m: [1e5, 1e5], k: [1, -1] }, { m: [1e5, 1e5], k: [1, NaN] }, { m: [3e5, 2e5, 1e5], k: [1e8, 1e8, 1e8] }];
for (const b of bs) out.build.push({ b, out: tr(() => flat(H.shearBuilding(b))) });
const fullK = [[5e7, -2e7, -1e7], [-2e7, 4e7, -1.5e7], [-1e7, -1.5e7, 3e7]];
const fm = [2e5, 1.5e5, 1e5];
out.full = { m: fm, K: fullK, out: flat(H.buildingFromK({ m: fm, K: fullK })), sway: flat(H.staticSway(H.buildingFromK({ m: fm, K: fullK }), [1e4, 2e4, 3e4])), swaySing: flat(H.staticSway(H.buildingFromK({ m: [1, 1], K: [[1, 1], [1, 1]] }), [1, 1])) };
out.jac = [[[2, 1, 0], [1, 2, 1], [0, 1, 2]], [[4, 1], [1, 3]], [[1]], [[5, 0, 0], [0, 3, 0], [0, 0, 1]], [[1, 2, 3, 4], [2, 5, 6, 7], [3, 6, 8, 9], [4, 7, 9, 10]]].map((A) => ({ A, out: flat(H.jacobi ? H.jacobi(A, A.length) : null) }));
for (const [m, T] of [[[1e5, 1e5, 1e5], 0.5], [[2e5, 1e5], 1], [[1e5], 0.2], [[5e4, 5e4, 5e4, 5e4], 0.8], [[], 1], [[1, -1], 1]]) out.unif.push({ m, T, out: tr(() => H.uniformFor(m, T)) });
const grounds = [{}, { kind: 'ricker', pga: 3, duration: 5, dt: 0.02, f: 2 }, { kind: 'noise', pga: 2.5, duration: 8, dt: 0.02, f: 1.2, seed: 7 }, { kind: 'noise', duration: 4, dt: 0.05, seed: 0 }, { kind: 'noise', duration: 4, dt: 0.05, seed: -3 }, { kind: 'noise', duration: 4, dt: 0.05, seed: 4294967299 }, { kind: 'noise', duration: 4, dt: 0.05, seed: 1.9 }, { kind: 'other', duration: 3, dt: 0.1 }, { kind: 'ricker', pga: 0, duration: 3, dt: 0.1 }, { kind: 'ricker', duration: 0, dt: 0.1 }, { duration: 2, dt: 0 }];
for (const g of grounds) { const gg = g.duration === undefined ? { ...g, duration: 6, dt: 0.02 } : g; out.ground.push({ g: gg, out: tr(() => flat(H.groundMotion(gg))) }); }
const qb = [H.shearBuilding(bs[0]), H.shearBuilding(bs[1]), H.shearBuilding(bs[2]), H.buildingFromK({ m: fm, K: fullK })];
const accs = [H.groundMotion({ kind: 'ricker', pga: 3, duration: 6, dt: 0.02, f: 1.5 }), H.groundMotion({ kind: 'noise', pga: 2, duration: 6, dt: 0.02, seed: 3 }), new Float64Array([0.5]), new Float64Array([]), new Float64Array([1, -1, 1])];
qb.forEach((b, bi) => accs.forEach((a, ai) => { for (const o of [{ dt: 0.02 }, { dt: 0.02, zeta: 0.1, keep: 3 }]) { if (ai > 2 && o.keep) continue; out.quake.push({ bi, ai, o, out: tr(() => flat(H.quakeRun(b, a, o))) }); } }));
out.quakeBad = flat(H.quakeRun({ ok: false }, accs[0], {}));
out.sw = [];
qb.slice(0, 3).forEach((b, bi) => { for (const F of [[1e4, 2e4, 3e4, 1e4, 1e4], [0, 0, 0, 0, 0], [1e4], []]) out.sway.push({ bi, F, out: tr(() => flat(H.staticSway(b, F))) }); });
out.accs = accs.map((a) => Array.from(a)); out.bs = qb.map((b) => flat(b));
fs.rmSync(tmp, { recursive: true, force: true });
write(process.argv[2] || '.', 'hazard_oracle.json', out);
