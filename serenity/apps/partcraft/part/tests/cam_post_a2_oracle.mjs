// Oracle for cam-post.js (PartCraft 0.17.0), run unchanged under node: post, postSides, postLegacy, resolvePost (errors), toolpathCsv,
// toolpathJson on small programs, with every built-in post and a custom one.
//   node tests/cam_post_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_post_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, finish } = await start(import.meta, process.argv);
const P = await imp('cam-post.js'); const B = await imp('cam-posts-builtin.js');
const flat = { id: 't1', number: 1, kind: 'flat', d: 6, flutes: 3, fluteLen: 20, name: '' };
const ball = { id: 't2', number: 7, kind: 'ball', d: 4, flutes: 2, fluteLen: 12, name: '' };
const drill = { id: 't3', number: 12, kind: 'drill', d: 5, flutes: 2, fluteLen: 40, angle: 118, name: '' };
const hole = (x, y, z = -12, r = 2, q = 4, ret = 'r') => ({ at: [x, y], top: 0, z, r, q, ret });
const mkProgram = (extra = {}) => ({
  setup: { program: 7, coolant: 'flood', axis: '+y', origin: 'stock-top-min', ...(extra.setup || {}) },
  model: { stock: extra.stock || { kind: 'box', min: [0, 0, -15], max: [60.5, 40, 0], c: null, r: null } },
  tools: [flat, ball, drill],
  paths: extra.paths || [
    { op: { id: 'a', name: 'Pocket 1', type: 'pocket' }, tool: flat, speeds: { rpm: 12000, feed: 900 }, moves: [
      { k: 'rapid', p: [10, 10, 10] }, { k: 'feed', p: [10, 10, -3], f: 300 }, { k: 'feed', p: [40, 10, -3], f: 900 },
      { k: 'arc', p: [50, 20, -3], c: [40, 20], sw: Math.PI / 2, f: 900 }, { k: 'arc', p: [40, 30, -3.5], c: [40, 20], sw: -Math.PI / 2, f: 900 }, { k: 'rapid', p: [50, 20, 10] }] },
    { op: { id: 'b', name: 'Contour (2) ⌀', type: 'contour' }, tool: ball, speeds: { rpm: 12000 }, moves: [
      { k: 'rapid', p: [0, 0, 10] }, { k: 'feed', p: [0, 0, -1.0004], f: 300.0004 }, { k: 'feed', p: [20, 0, -1.0004], f: 300.0004 }, { k: 'rapid', p: [20, 0, 10] }] },
    { op: { id: 'c', name: 'Drill 1', type: 'drill' }, tool: drill, speeds: { rpm: 3000 }, moves: [
      { k: 'rapid', p: [15, 30, 10] }, { k: 'cycle', kind: 'peck', init: 10, f: 120, holes: [hole(15, 30), hole(30, 30), hole(30, 35, -10, 3, 3, 'init')] },
      { k: 'cycle', kind: 'drill', init: 10, f: 120, holes: [hole(5, 5), hole(10, 5, -12, 2.5)] }, { k: 'cycle', kind: 'chipbreak', init: 10, f: 120, holes: [hole(5, 8)] }] },
  ],
});
const programs = {
  plain: mkProgram(),
  mist: mkProgram({ setup: { coolant: 'mist' } }),
  off: mkProgram({ setup: { coolant: 'off', program: 12345 } }),
  cyl: mkProgram({ stock: { kind: 'cylinder', min: [-10, -10, -20], max: [10, 10, 0], c: [0, 0], r: 10 }, setup: { origin: 'model-origin', axis: '-z' } }),
  oneTool: mkProgram({ paths: [{ op: { id: 'a', name: 'Face', type: 'face' }, tool: flat, speeds: { rpm: 8000 }, moves: [{ k: 'rapid', p: [0, 0, 5] }, { k: 'feed', p: [0, 0, 0], f: 100 }, { k: 'feed', p: [30, 0, 0], f: 100 }] }, { op: { id: 'b', name: 'Face 2', type: '' }, tool: flat, speeds: { rpm: 9000 }, moves: [{ k: 'rapid', p: [0, 5, 5] }, { k: 'feed', p: [0, 5, -1], f: 100 }] }] }),
  empty: mkProgram({ paths: [{ op: { id: 'a', name: 'None', type: 'face' }, tool: flat, speeds: { rpm: 1 }, moves: [] }] }),
  noPaths: mkProgram({ paths: [] }),
  tilt: mkProgram({ paths: [{ op: { id: 'a', name: 'Slot', type: 'contour' }, tool: flat, speeds: { rpm: 8000 }, moves: [{ k: 'rapid', p: [0, 0, 5] }, { k: 'feed', p: [0, 0, 0], f: 100 }, { k: 'arc', p: [10, 0, -2], c: [5, 0], sw: Math.PI, f: 50 }] }] }),
};
run('programs', {}, () => programs);
const sides = mkProgram({ setup: { sides: { about: 'x', split: null, overlap: 0.5 } }, paths: [
  { op: { id: 'a', name: 'A side', type: 'pocket' }, tool: flat, speeds: { rpm: 8000 }, moves: [{ k: 'rapid', p: [0, 0, 5] }, { k: 'feed', p: [0, 0, -1], f: 100 }] },
  { op: { id: 'b', name: 'B side', type: 'pocket', side: 'b' }, tool: ball, speeds: { rpm: 8000 }, moves: [{ k: 'rapid', p: [1, 1, 5] }, { k: 'feed', p: [1, 1, -1], f: 100 }] }] });
programs.sides = sides; run('sidesProgram', {}, () => sides);
const custom = [{ id: 'mine', text: B.blankPost('mine', 'Mine') }];
const kinds = [...Object.keys(B.BUILTIN_POSTS), 'custom:mine', 'custom:none', 'nope', 'custom:', undefined];
for (const [pn, prog] of Object.entries(programs)) for (const kind of kinds) {
  run('post', { pn, kind }, () => P.post(prog, { post: kind, posts: custom, name: 'My part ⌀ (x)', note: pn === 'plain' ? 'Check the clamps' : null }));
  run('postDefault', { pn, kind }, () => P.post(prog, kind === undefined ? {} : { post: kind, posts: custom }));
  run('postSides', { pn, kind }, () => P.postSides(prog, { post: kind, posts: custom }));
}
for (const [pn, prog] of Object.entries(programs)) for (const kind of ['fanuc', 'grbl', 'linuxcnc', 'heidenhain', 'nope', undefined]) for (const name of [undefined, 'Name (a) ⌀ with a long name that goes past thirty characters']) run('postLegacy', { pn, kind, name }, () => P.postLegacy(prog, { ...(kind ? { post: kind } : {}), ...(name ? { name } : {}) }));
for (const [pn, prog] of Object.entries(programs)) { run('toolpathCsv', { pn }, () => P.toolpathCsv(prog)); run('toolpathJson', { pn }, () => P.toolpathJson(prog)); }
// hole-finishing cycles (MW.1751) in the text posts
const finishing = (kind, extra = {}) => mkProgram({ paths: [{ op: { id: 'c', name: 'Finish holes', type: 'drill' }, tool: drill, speeds: { rpm: 800 }, moves: [{ k: 'rapid', p: [15, 30, 10] }, { k: 'cycle', kind, init: 10, f: 120, holes: [hole(15, 30), hole(30, 30)], ...extra }] },
  { op: { id: 'd', name: 'After', type: 'face' }, tool: drill, speeds: { rpm: 800 }, moves: [{ k: 'rapid', p: [0, 0, 5] }, { k: 'feed', p: [0, 0, 0], f: 100 }] }] });
const fin = { tap: finishing('tap', { pitch: 1.5 }), tapLeft: finishing('tap', { pitch: 1.25, left: true }), tapDwell: finishing('tap', { pitch: 1.5, dwell: 0.5 }), ream: finishing('ream'), reamDwell: finishing('ream', { dwell: 1 }), bore: finishing('bore'), boreDwell: finishing('bore', { dwell: 0.5 }), boreStop: finishing('bore', { out: 'stop' }), boreStopDwell: finishing('bore', { out: 'stop', dwell: 1 }) };
run('finishPrograms', {}, () => fin);
for (const [pn, prog] of Object.entries(fin)) for (const kind of ['fanuc', 'grbl', 'linuxcnc', 'heidenhain', 'custom:mine']) run('postFinish', { pn, kind }, () => P.post(prog, { post: kind, posts: custom }));
finish();
