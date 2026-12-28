// Oracle for cam-machcheck.js and cam-machview.js (PartCraft 0.17.0), run unchanged under node: machinePlace, travelCheck, machineShapes.
//   node tests/cam_machcheck_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_machcheck_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, copy, rnd, finish } = await start(import.meta, process.argv);
const M = await copy('cam-machcheck.js', 'kindOfPath, fixOf'); const V = await imp('cam-machview.js'); const ML = await imp('cam-machlib.js');
const tool = (n, d = 6) => ({ id: 't' + n, number: n, kind: 'flat', d, flutes: 3, fluteLen: 20, feed: null });
const def = (extra = {}) => ({ name: 'Test', kind: 'mill', travel: [300, 200, 150], rotary: { a: [-30, 120], b: null, c: null }, pockets: 3, feedMax: 1500, ...extra });
const setup = (mc = {}) => ({ machine: { post: 'grbl', kin: 'none', rotaryIn: 'table', def: def(), ...mc } });
const op = (id, extra = {}) => ({ id, name: 'Op ' + id, type: 'pocket', ...extra });
const path = (id, moves, extra = {}) => ({ op: op(id), tool: tool(1), speeds: { rpm: 10000, feed: 800 }, moves, ...extra });
const R = (x, y, z) => ({ k: 'rapid', p: [x, y, z] }), F = (x, y, z, f = 500) => ({ k: 'feed', p: [x, y, z], f });
const inside = [R(0, 0, 10), F(0, 0, -2), F(50, 0, -2)];
const stock = { min: [0, 0, -10], max: [100, 60, 0] };
const progs = {
  inside: [path('a', inside)],
  overX: [path('a', [R(0, 0, 10), F(400, 0, -2)])],
  underX: [path('a', [R(-200, 0, 10), F(0, 0, -2)])],
  overAll: [path('a', [R(0, 0, 10), F(400, 300, -2), F(-300, -300, -400)])],
  two: [path('a', [R(0, 0, 10), F(400, 0, -2)]), path('b', [R(0, 0, 10), F(450, 0, -2), F(500, 0, -2)])],
  arc: [path('a', [R(0, 0, 10), { k: 'arc', p: [100, 100, -2], c: [100, 0], sw: Math.PI / 2, f: 500 }, { k: 'arc', p: [-100, 0, -2], c: [0, 0], sw: Math.PI, f: 500 }])],
  pockets: [path('a', inside, { tool: tool(5) }), path('b', inside, { tool: tool(7) }), { ...path('c', inside, { tool: tool(9) }), copy: true }, path('a', inside, { tool: tool(5) })],
  rpm: [path('a', inside, { speeds: { rpm: 24000, clamped: 'max', feed: 100 } })],
  feed: [path('a', inside, { speeds: { rpm: 100, feed: 2000 } }), path('b', inside, { speeds: { rpm: 100, feed: 1500.0000001 } })],
  framed: [path('a', inside, { frame: { Q: [[1, 0, 0], [0, 0, -1], [0, 1, 0]], o: [0, 0, 0] } }), path('b', inside, { frame: { o: [500, 0, 0] } })],
  tilted: [path('a', [R(0, 0, 10), { k: 'feed', p: [0, 0, 0], f: 100, a: [0, Math.sin(2.5), Math.cos(2.5)] }, { k: 'feed', p: [5, 0, 0], f: 100, a: [0, Math.sin(2.5), Math.cos(2.5)] }, { k: 'feed', p: [6, 0, 0], f: 100, a: [0, 0.5, 0.8660254037844386] }, { k: 'feed', p: [7, 0, 0], f: 100, a: [0.2, 0, 0.9797958971132712] }, { k: 'feed', p: [8, 0, 0], f: 100, a: [0.3, 0.3, -0.9] }])],
  lathe: [path('a', [R(0, 0, 10), F(900, 0, -2)], { kind: 'lathe' }), path('b', [R(0, 0, 10), F(900, 0, -2)])],
  empty: [path('a', []), { ...path('b', inside), moves: undefined }],
  cycle: [path('a', [R(5, 5, 10), { k: 'cycle', kind: 'drill', init: 10, f: 100, holes: [{ at: [5, 5], top: 0, z: -5, r: 2, q: 0, ret: 'r' }, { at: [500, 5], top: 0, z: -5, r: 2, q: 0, ret: 'r' }] }])],
};
run('progs', {}, () => progs);
const mcs = {
  none: { def: undefined }, plain: {}, ac: { kin: 'ac' }, a: { kin: 'a', def: def({ rotary: { a: [-30, 90], b: null, c: null } }) }, b: { kin: 'b', def: def({ rotary: { a: null, b: [-20, 20], c: null } }) }, head: { kin: 'ac', rotaryIn: 'head' },
  at: { at: [10, 20, 30] }, atPartial: { at: [10, null, null] }, atZ: { at: [null, null, 100] }, small: { def: def({ travel: [50, 50, 20] }) },
  lathe: { def: def({ kind: 'lathe' }) }, noFeed: { def: def({ feedMax: 0, pockets: 0 }) }, noRot: { kin: 'ac', def: def({ rotary: {} }) },
};
run('mcs', {}, () => mcs);
const fixt = [{ name: 'Vise', min: [-20, 10, -30], max: [50, 50, -10] }, { min: [250, 0, -5], max: [320, 40, 0] }, { name: 'Bad', min: [1, 2], max: [3, 4] }];
for (const [pn, paths] of Object.entries(progs)) for (const [mn, mc] of Object.entries(mcs)) {
  for (const stk of [stock, null]) {
    run('machinePlace', { pn, mn, stk: !!stk }, () => M.machinePlace(paths, setup(mc), stk));
    run('travelCheck', { pn, mn, stk: !!stk, fx: false }, () => M.travelCheck(paths, setup(mc), stk, []));
  }
  run('travelCheck', { pn, mn, stk: true, fx: true }, () => M.travelCheck(paths, setup(mc), stock, fixt));
}
run('noSetup', {}, () => [M.machinePlace([], null), M.machinePlace([], {}), M.travelCheck([], null), M.travelCheck(progs.inside, {})]);
run('fixOf', {}, () => [M.fixOf(null), M.fixOf(undefined), M.fixOf({ kind: 'x' }), M.fixOf(0), M.fixOf('s')]);
run('kindOfPath', {}, () => [M.kindOfPath(progs.lathe, 'a'), M.kindOfPath(progs.lathe, 'zz'), M.kindOfPath([], 'a'), M.kindOfPath(progs.inside, 'a')]);
// machineShapes
const ms = (name, d, place, o) => run('machineShapes', { name, d, place, o }, () => V.machineShapes(d, place, o));
ms('plain', def(), [10, 20, 30], { stock, fixtures: fixt }); ms('noStock', def(), [10, 20, 30], {}); ms('noOpts', def(), [10, 20, 30], undefined);
ms('lathe', def({ kind: 'lathe' }), [0, 0, 0], {}); ms('nodef', null, [0, 0, 0], {}); ms('badplace', def(), [NaN, 0, 0], {}); ms('shortplace', def(), [0, 0], {}); ms('badtravel', def({ travel: [1, 2] }), [0, 0, 0], {});
ms('overhang', def({ travel: [50, 50, 20] }), [0, 0, 0], { stock, fixtures: fixt }); ms('nullFx', def(), [1, 2, 3], { stock: { min: [0, 0], max: [1, 1] }, fixtures: [null, { name: 'x', min: [0, 0, 0], max: [5, 5, 5] }] });
ms('bigtravel', def({ travel: [5000, 100, 100] }), [0, 0, 0], { stock });
finish();
