// Oracle for cam-copy.js (PartCraft 0.17.0), run unchanged under node. New ids (random in the JS) are renamed N1, N2 ... / T1 ...
// in the saved results so they compare.
//   node tests/cam_copy_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_copy_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, finish } = await start(import.meta, process.argv);
const K = await imp('cam-copy.js'); const C = await imp('cam.js'); const T = await imp('cam-tools.js'); const PB = await imp('cam-posts-builtin.js');
const copy = (v) => JSON.parse(JSON.stringify(v));
const remap = (v, m) => (typeof v === 'string' ? (m.has(v) ? m.get(v) : v) : Array.isArray(v) ? v.map((x) => remap(x, m)) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, remap(x, m)])) : v);
const mkStudy = () => {
  const s = C.newStudy();
  s.tools = [T.newTool('flat', { id: 'ta', number: 1, d: 6 }), T.newTool('drill', { id: 'tb', number: 2, d: 5 }), T.newTool('ball', { id: 'tc', number: 3, d: 4 })];
  const face = { name: 'f1.top', at: [1, 2, 3] };
  s.ops = [
    C.newOp('pocket', { id: 'p1', name: 'Pocket 1', tool: 'ta', geo: { faces: [face], edges: [] }, params: { tabAt: [[1, 2]], startAt: [1, 1] } }),
    C.newOp('contour', { id: 'c1', name: 'Contour 1', tool: 'ta', side: 'b', geo: { faces: [face], edges: [] } }),
    C.newOp('contour', { id: 'c2', name: 'Contour 1 (2)', tool: 'tc', restOf: 'c1', geo: { faces: [], edges: [] } }),
    C.newOp('drill', { id: 'd1', name: 'Drill 1', tool: 'tb', geo: { faces: [], edges: [] } }),
    C.newOp('face', { id: 'f1', name: 'Face 1', tool: 'ta' }),
    C.newOp('manual', { id: 'm1', name: 'Manual', lines: ['M0', 'G4 P1'] }),
  ];
  return s;
};
const fresh = () => { const s = C.newStudy(); s.tools = [T.newTool('flat', { id: 'ta', number: 1, d: 6 }), T.newTool('flat', { id: 'tz', number: 9, d: 3 })]; s.ops = [C.newOp('face', { id: 'x1', name: 'Pocket 1', tool: 'ta' }), C.newOp('face', { id: 'x2', name: 'X2', tool: 'tz' })]; return s; };
const study = mkStudy();
run('study', {}, () => study);
// copyOps / copySetup
const sel = { one: ['p1'], detailOnly: ['c2'], both: ['c1', 'c2'], several: ['p1', 'd1', 'f1', 'm1'], none: [], unknown: ['zz'] };
for (const [k, ids] of Object.entries(sel)) { run('copyOps', { k }, () => K.copyOps(study, ids, 'My part ' + 'x'.repeat(100), [0, 0, 0, 1, 1, 1])); run('copyOpsNoBox', { k }, () => K.copyOps(study, ids)); }
const withSetup = () => { const s = mkStudy(); s.setup.sides = { about: 'x', pinTool: 'tc', pins: [[1, 2]] }; s.setup.machine.post = 'custom:mine'; s.posts = [{ id: 'mine', text: PB.blankPost('mine', 'Mine') }]; return s; };
run('copySetup', {}, () => K.copySetup(withSetup(), 'whole', null));
run('copySetupPlain', {}, () => K.copySetup(study, 'whole', [1, 2, 3, 4, 5, 6]));
// readPacket
const pk = K.copyOps(study, ['p1', 'c1', 'c2', 'd1'], 'src', [0, 0, 0, 1, 1, 1]);
const pkSetup = K.copySetup(withSetup(), 'whole', null);
const rp = (name, src) => run('readPacket', { name, src }, () => K.readPacket(typeof src === 'function' ? src() : src));
rp('ok', pk); rp('okText', JSON.stringify(pk)); rp('setup', pkSetup); rp('setupText', JSON.stringify(pkSetup));
rp('notJson', '{{'); rp('empty', ''); rp('null', 'null'); rp('number', '5'); rp('array', '[]'); rp('kind', { ...pk, kind: 'other' }); rp('version', { ...pk, version: 2 }); rp('version0', { ...pk, version: '1' });
run('readPacketBig', {}, () => K.readPacket('x'.repeat(2 * 1024 * 1024 + 1)));
rp('setupNull', { ...pk, setup: null }); rp('setupStr', { ...pk, setup: 'a' }); rp('boxBad', { ...pk, box: [1, 2, 3] }); rp('boxNaN', { ...pk, box: [1, 2, 3, 4, 5, 'x'] });
rp('fromCtrl', { ...pk, from: 'a\u0001b\u007fc' + 'z'.repeat(100) }); rp('fromNum', { ...pk, from: 12 }); rp('noFrom', { ...pk, from: undefined });
rp('noTools', { ...pk, tools: undefined }); rp('badOp', { ...pk, ops: [{ id: 'q', type: 'nope' }] }); run('readPacketMany', {}, () => K.readPacket({ ...pk, ops: Array.from({ length: 501 }, (_, i) => ({ ...pk.ops[0], id: 'o' + i })) }));
rp('postMissing', { ...pkSetup, posts: [] });
// packetText
run('packetText', {}, () => K.packetText(pk)); run('packetTextBig', {}, () => K.packetText({ x: 'y'.repeat(2 * 1024 * 1024) }));
// freeName
for (const [names, name] of [[[], 'A'], [['A'], 'A'], [['A', 'A (2)'], 'A'], [['A (2)', 'A'], 'A (2)'], [['A (12345)', 'A (12345) (2)'], 'A (12345)'], [[' (3)', ' (3) (2)'], ' (3)'], [['x'.repeat(80), 'x'.repeat(72) + ' (2)'], 'x'.repeat(80)], [['A ()', 'A () (2)'], 'A ()']]) run('freeName', { names, name }, () => K.freeName(new Set(names), name));
// pasteOps
const otherPost = () => { const s = mkStudy(); s.posts = [{ id: 'mine', text: PB.blankPost('mine', 'Different') }]; return s; };
const studies = { same: mkStudy, fresh, setupStudy: withSetup, otherPost, toolsCap: () => { const s = fresh(); s.tools = Array.from({ length: 200 }, (_, i) => T.newTool('flat', { id: 'q' + i, number: i + 10, d: 2 + i / 10 })); return s; }, opsCap: () => { const s = fresh(); s.ops = Array.from({ length: 498 }, (_, i) => C.newOp('face', { id: 'w' + i, name: 'W' + i })); return s; }, postCap: () => { const s = mkStudy(); s.posts = Array.from({ length: 20 }, (_, i) => ({ id: 'p' + i, text: PB.blankPost('p' + i, 'P') })); return s; } };
const packets = { ops: pk, setup: pkSetup, text: JSON.stringify(pk), detailAlone: K.copyOps(study, ['c2'], 'x'), bad: { kind: 'x' } };
const big = new Set(['toolsCap', 'opsCap', 'postCap']);
run('fixtures', {}, () => ({ studies: Object.fromEntries(Object.entries(studies).filter(([k]) => !big.has(k)).map(([k, f]) => [k, f()])), packets, tools: study.tools.concat([T.newTool('chamfer', { id: 'td', number: 4 })]) }));
const paste = (name, sn, pn, after, opts) => run('pasteOps', { name, sn, pn, after, opts }, () => {
  const s = studies[sn](); const before = copy(s);
  const oldTools = new Set(s.tools.map((x) => x.id));
  let r; try { r = K.pasteOps(s, copy(packets[pn]), after, opts); } catch (e) { if (JSON.stringify(s) !== JSON.stringify(before)) throw new Error('changed on error'); throw e; }
  const m = new Map();
  r.ids.forEach((id, i) => m.set(id, 'N' + (i + 1)));
  s.tools.filter((x) => !oldTools.has(x.id)).forEach((x, i) => m.set(x.id, 'T' + (i + 1)));
  const sum = { ops: s.ops.map((o) => ({ id: o.id, name: o.name, tool: o.tool, restOf: o.restOf, side: o.side, geo: o.geo, tabAt: o.params.tabAt, startAt: o.params.startAt, nparams: Object.keys(o.params).length })), tools: s.tools.map((x) => [x.id, x.number, x.name, x.d]), setup: { sides: s.setup.sides, post: s.setup.machine.post, program: s.setup.program, material: s.setup.material }, posts: (s.posts || []).map((q) => [q.id, q.text.length]) };
  return remap({ r, study: sum }, m);
});
for (const pn of ['ops', 'setup']) for (const sn of ['same', 'fresh', 'setupStudy']) for (const after of [null, 'p1', 'c1', 'd1', 'zz']) for (const opts of [{}, { samePart: false }, { withSetup: true }, { samePart: false, withSetup: true }]) paste(pn + '/' + sn, sn, pn, after, opts);
paste('text', 'same', 'text', 'f1', {});
paste('detailAlone', 'fresh', 'detailAlone', null, {});
paste('toolsCap', 'toolsCap', 'ops', null, {}); paste('opsCap', 'opsCap', 'ops', null, {});
paste('badPacket', 'same', 'bad', null, {});
paste('postCollide', 'otherPost', 'setup', null, { withSetup: true });
paste('postSame', 'setupStudy', 'setup', null, { withSetup: true });
paste('postCap', 'postCap', 'setup', null, { withSetup: true });
// copySettings
const toolsAll = study.tools.concat([T.newTool('chamfer', { id: 'td', number: 4 })]);
const op = (type, params, extra = {}) => { const o = C.newOp(type, { id: 'x', tool: 'ta', ...extra }); Object.assign(o.params, params); return o; };
const cs = (name, a, b, suits) => run('copySettings', { name, a, b, suits }, () => { const to = copy(b); const took = K.copySettings(a, to, { suits: suits === 'no' ? () => false : () => true, tools: toolsAll }); return { took, to }; });
for (const [n, a, b] of [
  ['pocketToPocket', op('pocket', { stepdown: 2, stepover: 0.4, tabShape: 'round', feed: 500 }, { tool: 'tc' }), op('pocket', {})],
  ['pocketToContour', op('pocket', { stepdown: 2.5, stepover: 0.4, climb: false }), op('contour', {})],
  ['contourToPocket', op('contour', { finish: 0.2, finishFeed: 100, leadIn: 'arc', tabShape: 'tri' }), op('pocket', {})],
  ['contourToContour', op('contour', { finish: 0.2, leadInLen: 3, side: 'inside' }), op('contour', { leadOutLen: 9, finishFeed: 4 })],
  ['drillToDrill', op('drill', { dwell: 1, peckReduce: 0.5, diaMin: 2, pitch: 1.5, order: 'x' }, { tool: 'tb' }), op('drill', { dwell: 3, tapDepth: 1 })],
  ['faceToFace', op('face', { oneWay: true, stepover: 0.5 }), op('face', { oneWay: false })],
  ['manual', op('manual', {}), op('pocket', {})], ['toManual', op('pocket', {}), op('manual', {})],
  ['lathe', op('turnface', {}), op('pocket', {})], ['lathe2', op('turnface', {}), op('turnrough', {})],
  ['rough3d', op('rough3d', { clearing: 'x', evenWidth: true }), op('rough3d', {})],
  ['adaptive', op('adaptive', { entry: 'ramp' }), op('adaptive', {})], ['bore', op('bore', { diaMin: 1 }), op('bore', {})],
  ['thread', op('threadmill', { pitch: 1.5 }), op('drill', {})], ['thread2', op('drill', { pitch: 1.5 }), op('threadmill', {})],
]) { cs(n, a, b, 'yes'); cs(n + '/suits', a, b, 'no'); }
cs('toolMissing', op('pocket', {}, { tool: 'nope' }), op('pocket', {}), 'no');
cs('noTool', op('pocket', {}, { tool: null }), op('pocket', {}), 'yes');
for (const ty of Object.keys(C.OP_PARAMS)) { const bad = C.newOp(ty, { id: 'x', tool: 'ta' }); for (const k of Object.keys(bad.params)) bad.params[k] = typeof bad.params[k] === 'number' ? 1e9 : bad.params[k]; cs('range/' + ty, bad, C.newOp(ty, { id: 'y' }), 'yes'); }
// needsGeometry / hasGeo
for (const o of [study.ops[0], study.ops[1], study.ops[2], study.ops[3], study.ops[4], { type: 'pocket', geo: { faces: [], edges: [], sketch: { loops: [[1]] } } }, { type: 'probe', geo: { faces: [], edges: [] } }, { type: 'pocket' }, { type: 'blend', geo: { edges: [{}] } }]) run('needsGeometry', { o }, () => [K.needsGeometry(o)]);
finish();
