// node o_register.mjs > ../data/register_oracle.json   (BIM_APP = the BimCraft 0.17.0 app folder; default ./app)
// register.js: 4 x 4 helpers, eigenSym, fitRigid (few / collinear / coplanar / noisy), Grid nearest + knn, estimateNormals,
// decimate, icpRun in the three modes, and a Session (pairs, solvePairs, icp, project file in and out).
import path from 'node:path'; import fs from 'node:fs'; import os from 'node:os'; import { pathToFileURL } from 'node:url';
const A = (process.env.BIM_APP || './app').replace(/\/?$/, '/');
// transformPts and solveLinear are not exported: import a copy of the file with an export line added
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'register-'));
fs.writeFileSync(path.join(tmp, 'register.mjs'), fs.readFileSync(path.resolve(A + 'register.js'), 'utf8') + '\nexport { transformPts, solveLinear };\n');
const R = await import(pathToFileURL(path.join(tmp, 'register.mjs')).href);
fs.rmSync(tmp, { recursive: true });
const clean = (v) => JSON.parse(JSON.stringify(v, (k, x) => (ArrayBuffer.isView(x) ? Array.from(x) : typeof x === 'number' && !Number.isFinite(x) ? null : x === undefined ? null : x)));
const run = (f) => { try { return { r: clean(f()) }; } catch (e) { return { err: e.code ?? String(e), n: e.n ?? null, matched: e.matched ?? null, why: e.why ?? null }; } };
const runA = async (f) => { try { return { r: clean(await f()) }; } catch (e) { return { err: e.code ?? String(e), n: e.n ?? null, matched: e.matched ?? null, why: e.why ?? null }; } };
let seed = 12345;
const rnd = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 4294967296; };
const out = {};
const rotz = R.rotation4([0, 0, 1], 0.3, [1, 2, 3]), rotx = R.rotation4([1, 0, 0], -0.7, [0, 0, 0]);
const M = R.mul4(rotz, rotx); M[3] += 5; M[7] -= 2; M[11] += 0.5;
out.m4 = { I4: R.I4(), mul: R.mul4(rotz, rotx), apply: R.apply4(M, [1, 2, 3]), inv: R.inv4(M), shiftFwd: R.shiftM(M, [100, 200, 300]), shiftBack: R.shiftM(M, [100, 200, 300], true), rotz, rotx, M,
  rigid: [R.isRigid(M), R.isRigid(rotz), R.isRigid([...M.slice(0, 15), 2]), R.isRigid([2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]), R.isRigid([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1]), R.isRigid(M, 1e-12), R.isRigid([1, 2])],
  describe: [R.describeM(M), R.describeM(R.I4()), R.describeM(R.rotation4([0, 1, 0], 3.0))] };
const sym = [[4, 1, 0.5], [1, 3, 0.2], [0.5, 0.2, 2]], sym4 = [[4, 1, 0, 2], [1, 3, 0.2, 0], [0, 0.2, 2, 1], [2, 0, 1, 1]], diag = [[3, 0, 0], [0, 2, 0], [0, 0, 1]], rep = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
out.eigen = [sym, sym4, diag, rep].map((a) => ({ a, r: clean(R.eigenSym(a)) }));
const pts = Array.from({ length: 12 }, () => [rnd() * 10, rnd() * 8, rnd() * 5]);
const dst = pts.map((p) => R.apply4(M, p));
const noisy = dst.map((p) => p.map((v) => v + (rnd() - 0.5) * 0.01));
out.fit = {
  exact: { src: pts, dst, r: run(() => R.fitRigid(pts, dst)) }, noisy: { src: pts, dst: noisy, r: run(() => R.fitRigid(pts, noisy)) },
  three: { src: pts.slice(0, 3), dst: dst.slice(0, 3), r: run(() => R.fitRigid(pts.slice(0, 3), dst.slice(0, 3))) },
  few: { src: pts.slice(0, 2), dst: dst.slice(0, 2), r: run(() => R.fitRigid(pts.slice(0, 2), dst.slice(0, 2))) },
  line: (() => { const s = [[0, 0, 0], [1, 1, 1], [2, 2, 2], [3, 3, 3]]; return { src: s, dst: s, r: run(() => R.fitRigid(s, s)) }; })(),
  plane: (() => { const s = [[0, 0, 0], [4, 0, 0], [0, 3, 0], [4, 3, 0], [2, 1, 0]], d = s.map((p) => R.apply4(M, p)); return { src: s, dst: d, r: run(() => R.fitRigid(s, d)) }; })(),
  mismatch: { src: pts, dst: dst.slice(0, 5), r: run(() => R.fitRigid(pts, dst.slice(0, 5))) },
};
// a point set: a bumpy plane and a sphere cap, and its moved copy
const cloud = [];
for (let i = 0; i < 500; i++) { const x = rnd() * 20, y = rnd() * 20; cloud.push(x, y, Math.sin(x / 3) * Math.cos(y / 4) * 1.5); }
for (let i = 0; i < 300; i++) { const a = rnd() * Math.PI * 2, b = rnd() * 1.2; cloud.push(10 + 4 * Math.sin(b) * Math.cos(a), 10 + 4 * Math.sin(b) * Math.sin(a), 3 + 4 * Math.cos(b)); }
const small = R.rotation4([0.2, 0.3, 0.93], 0.02, [10, 10, 2]); small[3] += 0.15; small[7] -= 0.1; small[11] += 0.05;
const moved = R.transformPts(Float64Array.from(cloud), R.inv4(small));
out.cloud = { fixed: cloud, moved: Array.from(moved) };
const g = new R.Grid(Float64Array.from(cloud));
out.grid = { n: g.n, lo: g.lo, hi: g.hi, diag: g.diag, cell: g.cell, dims: g.dims,
  nearest: [[1, 1, 0.5, 5], [10, 10, 6, 3], [-5, -5, -5, 2], [-5, -5, -5, 100], [19, 3, 0, 0.5], [10, 10, 3, 1e9]].map(([x, y, z, r]) => { const o = {}; const i = g.nearest(x, y, z, r, o); return { q: [x, y, z, r], i, d: o.d }; }),
  knn: [[1, 1, 0.5, 5], [10, 10, 6, 12], [-5, -5, -5, 3], [5, 5, 0, 900]].map(([x, y, z, k]) => ({ q: [x, y, z, k], r: g.knn(x, y, z, k) })) };
const nr = R.estimateNormals(g, 10);
const f32 = Array.from(nr.normals);
out.normals = { n: g.n, ok: { count: nr.ok.reduce((s, v) => s + v, 0), first: Array.from(nr.ok.slice(0, 40)), sum: f32.reduce((s, v) => s + v, 0), sample: [0, 1, 2, 100, 499, 500, 799].map((i) => f32.slice(i * 3, i * 3 + 3)) } };
const part = R.estimateNormals(g, 6, null, 10, 20);
out.normals.part = { sample: Array.from(part.normals.slice(30, 60)), ok: Array.from(part.ok.slice(0, 25)) };
const empty = new R.Grid(new Float64Array(0)); const eo = {};
out.grid.empty = { n: empty.n, nearest: empty.nearest(1, 1, 1, 5, eo), d: eo.d, knn: empty.knn(0, 0, 0, 3) };
out.decimate = [[1, 3, 3], [20, 7, 8], [800, 100], [800, 1000], [800, 799]].map(([n, m]) => null).filter(Boolean);
const flat = Float64Array.from(cloud);
out.decimate = [100, 1000, 799, 1.5].map((mx) => { const d = R.decimate(flat, mx); return { max: mx, n: d.length / 3, sum: Array.from(d).reduce((s, v) => s + v, 0), first: Array.from(d.slice(0, 6)), last: Array.from(d.slice(-6)) }; });
out.transformPts = Array.from(R.transformPts(Float64Array.from([1, 2, 3, -4, 5.5, 6]), M));
// ICP
const icp = async (mode, o = {}) => runA(async () => { const its = []; const r = await R.icpRun(moved, Float64Array.from(cloud), R.I4(), { mode, ...o, onIteration: (x) => its.push(x.n) }); return { ...r, cb: its.length }; });
out.icp = { cloud: 'out.cloud', both: await icp('both'), p2p: await icp('p2p'), plane: await icp('plane'), few: await icp('both', { p2pIterations: 3, planeIterations: 3 }),
  tight: await icp('p2p', { maxDistance: 0.001 }), dec: await icp('both', { movingPoints: 300, fixedPoints: 400 }), tol: await icp('p2p', { tolerance: 0.5 }),
  tooFew: await runA(() => R.icpRun(new Float64Array(6), Float64Array.from(cloud), R.I4())), noP: await runA(() => R.icpRun(moved, Float64Array.from(cloud), R.I4(), { p2pIterations: 0, planeIterations: 0 })),
  aborted: await runA(() => R.icpRun(moved, Float64Array.from(cloud), R.I4(), { signal: { aborted: true } })), abortedP2p: await runA(() => R.icpRun(moved, Float64Array.from(cloud), R.I4(), { mode: 'p2p', signal: { aborted: true } })) };
// a session
const mk = (pos, origin) => ({ n: pos.length / 3, pos: Float32Array.from(pos), origin });
const f32c = Array.from(Float32Array.from(cloud)), f32m = Array.from(Float32Array.from(moved));
const NOW = '2026-12-30T10:00:00.000Z';
const sess = new R.Session({ workPoints: 400 });
const log = [];
const step = (name, f) => log.push({ name, ...run(f) });
step('addA', () => sess.addScan({ name: 'a.e57', size: 1000, head: 'aa', cloud: mk(f32c, [1000.4, 2000.6, 30]) }));
step('addB', () => sess.addScan({ name: 'b.e57', size: 2000, head: 'bb', cloud: mk(f32m, [1000.4, 2000.6, 30]) }));
step('origin', () => sess.origin);
step('workA', () => { const w = sess.scans[0].work; return { n: w.length / 3, sum: Array.from(w).reduce((s, v) => s + v, 0), first: Array.from(w.slice(0, 6)) }; });
step('workB', () => { const w = sess.scans[1].work; return { n: w.length / 3, sum: Array.from(w).reduce((s, v) => s + v, 0), first: Array.from(w.slice(0, 6)) }; });
step('setMatrixBad', () => sess.setMatrix(1, [1, 2, 3]));
step('setMatrix', () => { sess.setMatrix(1, rotz, 'try'); return sess.matrix(1); });
step('local', () => sess.local(1));
step('undo', () => [sess.undo(1), sess.undo(1), sess.matrix(1)]);
step('reset', () => { sess.reset(1); return [sess.matrix(1), sess.scans[1].hist.length]; });
step('addPair1', () => sess.addPair(1, [1010, 2010, 31], [1010.1, 2010, 31]));
step('addPair2', () => sess.addPair(1, [1020, 2005, 32], [1020, 2005.2, 32.1]));
step('addPair3', () => sess.addPair(1, [1005, 2020, 30.5], [1005, 2020.1, 30.4]));
step('addPair4', () => sess.addPair(1, [1015, 2015, 33], null));
step('addPair5', () => sess.addPair(1, [1002, 2002, 30], [1002, 2002, 30.3]));
step('pairs', () => sess.pairs(1));
step('residualsBefore', () => sess.pairResiduals(1));
step('setTarget', () => { sess.setTarget(1, 3, [1015, 2015.1, 33]); return sess.pairs(1)[3]; });
step('solve', () => { const r = sess.solvePairs(1); return { ...r, log: sess.log.length }; });
step('residualsAfter', () => sess.pairResiduals(1));
step('removePair', () => { sess.removePair(1, 0); return sess.pairs(1).length; });
step('worldAbs', () => sess.worldAbs(1, [1, 2, 3]));
step('worldN', () => { const w = sess.world(0, 50); return { n: w.length / 3, first: Array.from(w.slice(0, 6)) }; });
await (async () => { const r = await runA(() => sess.icp(0, [])); log.push({ name: 'noRef', ...r }); })();
await (async () => { const r = await runA(() => sess.icp(1, [1])); log.push({ name: 'selfRef', ...r }); })();
const its = [];
await (async () => { const r = await runA(async () => { const x = await sess.icp(1, [0], { mode: 'both', onIteration: (z) => its.push(z.M) }); return { M: x.M, converged: x.converged, stopped: x.stopped, rms: x.rms, planeRms: x.planeRms, n: x.iterations.length, cb: its.length, lastCb: its.at(-1), hist: sess.scans[1].hist.length }; }); log.push({ name: 'icp', ...r }); })();
await (async () => { const r = await runA(() => sess.icp(1, [0], { signal: { aborted: true } })); log.push({ name: 'icpAborted', ...r }); })();
step('log', () => sess.log.map((l) => ({ ...l, when: '@now' })));
const proj = sess.toProject(); proj.created = NOW; proj.log = proj.log.map((l) => ({ ...l, when: '@now' }));
out.session = { steps: log, mkParams: { workPoints: 400, originA: [1000.4, 2000.6, 30] }, project: proj };
// project check and apply
const P0 = clean(proj);
const mut = (f) => { const p = JSON.parse(JSON.stringify(P0)); f(p); return p; };
const cases = {
  ok: P0, formatBad: mut((p) => { p.format = 'x'; }), version2: mut((p) => { p.version = 2; }), noScans: mut((p) => { p.scans = []; }), notArray: mut((p) => { p.scans = 5; }),
  noName: mut((p) => { p.scans[0].file.name = ''; }), longName: mut((p) => { p.scans[0].file.name = 'n'.repeat(261); }), negSize: mut((p) => { p.scans[0].file.size = -1; }),
  badMatrix: mut((p) => { p.scans[0].matrix[0] = 2; }), looseMatrix: mut((p) => { p.scans[0].matrix[0] = 1 + 5e-6; p.scans[0].matrix[5] = 1 + 5e-6; }), shortMatrix: mut((p) => { p.scans[0].matrix = [1]; }),
  noPairs: mut((p) => { delete p.scans[0].pairs; }), badPairs: mut((p) => { p.scans[1].pairs = [{ p: [1, 2], target: null }, { p: [1, 2, 3], target: [1, 2] }, { p: [1, 2, 3], target: null }, { p: [4, 5, 6] }, { p: [7, 8, 9], target: [1, 1, 1] }]; }),
  manyPairs: mut((p) => { p.scans[0].pairs = Array.from({ length: 2001 }, () => ({ p: [0, 0, 0], target: null })); }), headLong: mut((p) => { p.scans[0].file.head = 'h'.repeat(100); p.created = 'c'.repeat(100); }),
  nul: null, str: 'x',
};
out.project = {};
for (const [k, v] of Object.entries(cases)) out.project[k] = { in: v, r: run(() => R.Session.checkProject(v)) };
const s2 = new R.Session({ workPoints: 400 });
s2.addScan({ name: 'b.e57', size: 2000, head: 'bb', cloud: mk(f32m, [1000.4, 2000.6, 30]) }); s2.addScan({ name: 'zzz.e57', size: 5, cloud: mk(f32c.slice(0, 30), [0, 0, 0]) }); s2.addScan({ name: 'a.e57', size: 999, head: 'aa', cloud: mk(f32c, [0, 0, 0]) });
const checked = R.Session.checkProject(P0);
out.apply = { r: run(() => { const r = s2.applyProject(checked); return { ...r, m: s2.scans.map((s) => s.M), pairs: s2.scans.map((s) => s.pairs.length) }; }),
  loose: run(() => s2.applyProject(R.Session.checkProject(cases.looseMatrix))), scans: [['b.e57', 2000, 'bb', f32m.length / 3], ['zzz.e57', 5, '', 10], ['a.e57', 999, 'aa', f32c.length / 3]] };
out.session.registered = clean(sess.registered().map((r) => ({ name: r.name, n: r.cloud.n, M: r.M })));
console.log(JSON.stringify(out));
