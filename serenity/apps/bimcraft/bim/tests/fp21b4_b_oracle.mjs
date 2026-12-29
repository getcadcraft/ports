// Node oracle for draw-advice.js and ground-followers.js (BimCraft 0.17.0). Writes data/fp21b4_b_oracle.json:
//   node tests/fp21b4_b_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const A = await imp('draw-advice.js'), G = await imp('ground-followers.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn, args, f) => { let out; try { out = clean(f(...args)); } catch (e) { out = { throws: String(e.key ?? e.message) }; } cases.push({ fn, args: clean(args), out }); };
const num = [600, 1200, 499.5, 5001, 0, -3, 'NaN', null, '800', 'x', 'Infinity'];
for (const width of num) for (const riserMax of [175, 99.6, 300.4, 120]) for (const tread of [280, 149, 601, null]) run('stairAdvice', [{ width, riserMax, tread }], A.stairAdvice);
run('stairAdvice', [{}], A.stairAdvice);
for (const [shape, width, depth] of [['round', 300, 20], ['round', 49.9, 500], ['rect', 300, 30], ['rect', 300, 300], ['rect', undefined, 300], ['rect', 100, null], ['round', 'x', 5]]) for (const h of [2400, 299, NaN, null, undefined, 300, 'x', Infinity]) run('columnAdvice', [{ shape, width, depth }, h], A.columnAdvice);
for (const r of [{ width: 1000, shape: 'straight' }, { width: 200 }, { width: 1200, shape: 'curved', slope: 8, innerSlope: 5.55 }, { width: 1200, shape: 'curved', slope: 12, innerSlope: 0 }, { width: 1200, shape: 'curved', slope: 11.999999999, innerSlope: 11.95 }, { width: 1200, shape: 'curved' }, { width: 1200, shape: 'curved', slope: null, innerSlope: 3.04 }, { width: 'NaN', shape: 'curved', slope: 1, innerSlope: 1 }]) run('rampAdvice', [r], A.rampAdvice);
for (const o of [{ width: 900, height: 2100 }, { width: 99, height: 2100 }, { width: 900, height: 50.4 }, {}, { width: '100', height: 100 }]) run('openingAdvice', [o], A.openingAdvice);
for (const l of [0, 99.4, 100, 1000, 'NaN', null, 'x']) { run('gridAdvice', [l], A.gridAdvice); run('wallAdvice', [l], A.wallAdvice); }
for (const h of [0, -5, 500, 999.9, 1000, 2700, 100000, 100001, 1e7, NaN, null, '3000', Infinity]) run('levelAdvice', [h], A.levelAdvice);
for (const d of [{ width: 1200, height: 900, overhang: 200, wall: 100 }, { width: 500, height: 900, overhang: 200, wall: 100 }, { width: 1200, height: 5000, overhang: 200, wall: 100 }, { width: 1200, height: 900, overhang: -1, wall: 100 }, { width: 1200, height: 900, overhang: 200, wall: 49 }, { width: 1200, height: 900, overhang: 200 }, {}]) run('dormerAdvice', [d], A.dormerAdvice);
for (const s of [{ post: 100, tread: 200 }, { post: 30, tread: 99 }, { post: 500, tread: 100 }, { post: 40, tread: 100 }, {}]) run('spiralAdvice', [s], A.spiralAdvice);
for (const p of [{ slope: 3 }, { slope: 0.5 }, { slope: 10.004 }, { slope: 0.666666 }, { slope: 99 }, {}, { slope: null }]) run('padAdvice', [p], A.padAdvice);
const model = {
  stairs: [{ guid: 'S1', width: 400, riserMax: 320, tread: 250 }, { guid: 'S2', kind: 'spiral', riserMax: 400, post: 10, tread: 50, width: 100 }, { guid: 'S3', width: 1000, riserMax: 170, tread: 280, groundFoot: true, footState: 'noground' }, { guid: 'S4', width: 1000, riserMax: 170, tread: 280, groundFoot: true, footState: 'buried' }, { guid: 'S5', width: 1000, riserMax: 170, tread: 280, groundFoot: true, footState: 'ok' }, { width: 100, riserMax: 170, tread: 280 }],
  floors: [{ guid: 'F1', ground: { state: 'noground' } }, { guid: 'F2', ground: { state: 'ok' } }, { guid: 'F3' }],
  columns: [{ guid: 'C1', shape: 'round', width: 40, h: 250 }, { guid: 'C2', shape: 'rect', width: 300, depth: 300, h: 2400 }, { guid: 'C3', shape: 'rect', width: 30, depth: 30 }],
  ramps: [{ guid: 'R1', width: 100, shape: 'curved', slope: 5, innerSlope: 3 }],
  openings: [{ guid: 'O1', kind: 'window', width: 50, height: 50 }, { guid: 'O2', kind: 'door', width: 60, height: 2000 }, { guid: 'O3', kind: 'door', width: 900, height: 2000 }],
  grids: [{ guid: 'G1', axes: [{ tag: 'A', a: [0, 0], b: [50, 0] }, { tag: '1', a: [0, 0], b: [0, 5000] }, { a: [0, 0], b: [3, 4] }] }],
  walls: [{ guid: 'W1', len: 20 }, { guid: 'W2', len: 3000 }, { len: 1 }],
  levels: [{ guid: 'L1', name: 'Ground', height: 500 }, { guid: 'L2', height: 200000 }, { guid: 'L3', name: 'Top', height: 3000 }],
  dormers: [{ guid: 'D1', width: 100, height: 100, overhang: 0, wall: 0 }],
  pads: [{ guid: 'P1', slope: 0.5 }, { guid: 'P2', slope: 50 }],
};
run('modelAdvice', [model], (m) => A.modelAdvice(m));
run('modelAdvice', [model, 2], A.modelAdvice);
run('modelAdvice', [model, 0], A.modelAdvice);
run('modelAdvice', [{}], A.modelAdvice);
const many = { walls: Array.from({ length: 50 }, (_, i) => ({ guid: 'W' + i, len: i })) };
run('modelAdvice', [many], (m) => { const r = A.modelAdvice(m); return { n: r.length, first: r[0], last: r[r.length - 1] }; });
// the log: a script of steps; the state is read after each
{
  const heard = []; let off;
  const steps = [];
  const snap = (what, extra = {}) => steps.push({ what, advice: clean(A.advice()), heard: heard.length, ...extra });
  A.clearAdvice(); snap('start');
  off = A.onAdvice((l) => heard.push(l.length));
  steps.push({ what: 'advise1', made: clean(A.advise('stair', [['width', { is: 400, lo: 500, hi: 5000 }], ['riser', { is: 320 }]], { id: 'S1', label: 'Stair' })) }); snap('after1');
  A.advise('stair', [['width', { is: 400, lo: 500, hi: 5000 }]], { id: 'S1', label: 'Stair' }); snap('same again');
  A.advise('column', [['across', { is: 40 }]]); snap('no about');
  A.advise('column', [], null); snap('empty');
  A.advise('wall', null); snap('null items');
  A.advise('wall', [['short', { is: 1 }]], { id: 7 }); snap('numeric id');
  A.advise('wall', [['short', { is: 1 }]], { id: 0, label: 'z' }); snap('zero id');
  for (let i = 0; i < 70; i++) A.advise('grid', [['short', { is: i }]], { id: 'G' + i }); snap('many');
  off(); A.advise('pad', [['slope', { is: 0.1 }]]); snap('after off');
  A.clearAdvice(); snap('cleared'); A.clearAdvice(); snap('cleared twice');
  A.advise('pad', [['slope', { is: 0.2 }]]); steps.push({ what: 'problems', out: clean(A.adviceProblems(A.advice(), (k, v) => k + '/' + JSON.stringify(v))), dflt: clean(A.adviceProblems(A.advice())), none: clean(A.adviceProblems(null)) });
  cases.push({ fn: 'log', args: [], out: clean(steps) });
}
// followers
{
  const log = [];
  const f1 = () => { log.push('f1'); return 2; }, f2 = () => { log.push('f2'); return '3'; }, f3 = () => { log.push('f3'); return NaN; }, f4 = () => { log.push('f4'); return undefined; }, f5 = () => { log.push('f5'); return true; };
  G.addGroundFollower(f1); G.addGroundFollower(f2); G.addGroundFollower(f1); G.addGroundFollower(f3); G.addGroundFollower(f4); G.addGroundFollower(f5);
  const r1 = G.runGroundFollowers({}); const l1 = log.splice(0);
  const r2 = G.runLevelFollowers({}); const l2 = log.splice(0);
  G.addLevelFollower(f2); G.addLevelFollower(f2); const r3 = G.runLevelFollowers({}); const l3 = log.splice(0);
  cases.push({ fn: 'followers', args: [], out: clean({ r1, l1, r2, l2, r3, l3 }) });
}
fs.writeFileSync(path.join(OUT, 'fp21b4_b_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_b_oracle.json')).size);
