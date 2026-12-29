// The Node oracle for wall-tools.js, wall-dim-holds.js, wall-dimensions.js and wall-dim-refs.js (BimCraft 0.17.0). Each scenario runs its steps
// in ONE change on a copy of a base model (tests/wall_write_bases.mjs) and records what every step returned or threw and every line that changed.
// The steps are the BODIES of the JavaScript ops (a scratch copy of the module with `op` made the identity, so `addHold(spec)(w)` runs the
// body in the open writer) WITHOUT the follow-ups op() runs afterwards. GlobalIds come from a seeded stream (mulberry32, seed 1, reset at
// the start of the change) that the Rust side draws the same way.
//   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>
//   node tests/wall_tools_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, END } from './wall_e_common.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const { imp } = B;
const scratch = process.argv[3]; fs.mkdirSync(scratch, { recursive: true });
// a scratch copy of an app module whose `op` is the identity (its body runs in the writer the caller holds)
const bare = async (file) => {
  const src = fs.readFileSync(path.join(B.APP, file), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`)
    .replace(/import \{ op(, )?([^}]*)\} from '[^']*model-ops\.js';/, (m, c, rest) => (rest.trim() ? `import { ${rest}} from '${pathToFileURL(path.join(B.APP, 'model-ops.js')).href}';` : '') + '\nconst op = (f) => f;');
  const out = path.join(scratch, '_bare_' + file); fs.writeFileSync(out, src);
  return import(pathToFileURL(path.resolve(out)).href);
};
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js'), OPN = await imp('model-openings.js'), DIM = await imp('wall-dimensions.js');
const WT = await bare('wall-tools.js'), DH = await bare('wall-dim-holds.js'), GR = await bare('model-grids.js'), { val } = await imp('ifc-util.js');
const bases = JSON.parse(fs.readFileSync(path.join(scratch, 'wall_write_bases.json'), 'utf8'));
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const info = {};
for (const [k, text] of Object.entries(bases)) {
  const ed = await B.load(text), w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
  info[k] = { text, walls: MW.readWalls(w).map((x) => x.guid), levels: LV.readLevels(w).map((l) => ({ id: l.id, guid: l.guid })) };
}
const num = (v) => (v === null ? NaN : v);
const decode = (c) => { const o = { ...c }; for (const k of ['baseOffset', 'topOffset', 'height', 'bulge']) if (k in o) o[k] = num(o[k]); return o; };
const dimRow = (d) => ({ guid: d.guid, storey: d.storey, geometry: d.geometry ?? null, issue: d.issue ?? null, refs: d.refs ?? null, axis: d.axis ?? null, offset: d.offset ?? null, view: d.view ?? null, units: d.units ?? null });
const list = (m) => [...m.entries()].map(([g, v]) => [g, v.a, v.b]);
// a reference to a wall (index into the base's walls), a step's result, or text
const resolve = (x, i, res) => {
  if (typeof x === 'number') return i.walls[x];
  if (x && typeof x === 'object' && 'from' in x) { let v = res[x.from]?.ok; for (const k of x.path || []) v = v?.[k]; return v; }
  return x;
};
const run = (w, s, i, res) => {
  const g = (x) => resolve(x, i, res), lv = (x) => i.levels[x].guid;
  const refs = (rs) => rs.map((r) => ({ ...r, ...(r.wall !== undefined ? { wall: g(r.wall) } : {}), ...(r.opening !== undefined ? { opening: g(r.opening) } : {}) }));
  const walls = () => MW.readWalls(w);
  switch (s.fn) {
    case 'saveDim': { const r = DIM.saveWallDimensionIn(w, { ...s.input, refs: refs(s.input.refs), level: lv(s.input.level), ...(s.input.guid !== undefined ? { guid: g(s.input.guid) } : {}) }); return { id: r.id, guid: r.guid }; }
    case 'readDims': return DIM.readWallDimensions(w).map(dimRow);
    case 'sync': DIM.syncWallDimensions(w); return null;
    case 'addHold': { const spec = { ...s.spec }; if ('wall' in spec) spec.wall = g(spec.wall); if (spec.to && 'wall' in spec.to) spec.to = { ...spec.to, wall: g(spec.to.wall) }; if ('dim' in spec) spec.dim = g(spec.dim); const h = WT.addHold(spec)(w); return h.hold; }
    case 'makeEqual': { const h = WT.makeEqual(s.dims.map(g))(w); return h.hold; }
    case 'setEqShow': WT.setEqShow(g(s.hold), s.show)(w); return null;
    case 'removeHolds': WT.removeHolds(s.ids.map(g))(w); return null;
    case 'readHolds': return WT.readHolds(w);
    case 'holdPlan': { const before = walls(); const plan = new Map(s.moves.map((m) => [g(m.wall), { a: m.a, b: m.b }])); return list(WT.holdPlan(w, before, plan, s.driven.map(g))); }
    case 'updateWall': return MW.updateWall(w, g(s.wall), decode(s.changes), { carryJoined: s.carry ?? false }).guids;
    case 'placeGrid': { const r = GR.placeGrid({ storey: s.storey === null ? null : lv(s.storey), axes: s.axes })(w); return { id: r.id }; }
    case 'changeGridAxis': { const r = GR.changeGridAxisIn(w, s.tag, { ...s.c, ...(s.storey !== undefined ? { storey: lv(s.storey) } : {}) }); return { id: r.id }; }
    case 'afterGridRemove': WT.afterGridRemove(w, s.tags); return null;
    case 'keepDimHolds': DH.keepDimHolds(w); return null;
    case 'setPairValue': { const r = DH.setPairValue(g(s.dim), s.value)(w); return { id: r.id }; }
    case 'followOf': { const d = DIM.readWallDimensions(w).find((x) => x.guid === g(s.dim)); return DH.followOf(w, d); }
    case 'split': { const r = WT.splitWall(g(s.wall), { s: s.s ?? null, point: s.point ?? null, gap: s.gap ?? 0, free: !!s.free })(w); return { parts: r.parts }; }
    case 'deleteSeg': { const r = WT.deleteWallSegment(g(s.wall), s.s0, s.s1)(w); return { ids: r.ids }; }
    case 'rejoin': { const r = WT.rejoinWalls(g(s.a), g(s.b))(w); return { id: r.id }; }
    case 'drawPath': { const r = WT.drawPath({ ...s.input, storey: lv(s.input.storey) })(w); return { ids: r.ids, made: [...r.made.keys()] }; }
    case 'addOpening': { const r = OPN.addOpening(w, { ...s.spec, wall: g(s.spec.wall) }); return { guid: r.guid }; }
    case 'walls': return walls().map((x) => ({ guid: x.guid, a: x.a, b: x.b, bulge: x.bulge || 0, t: x.t, ts: x.ts ?? null, te: x.te ?? null, joinOff: x.joinOff }));
    case 'openings': return OPN.readOpenings(w, null, walls()).map((o) => ({ guid: o.guid, wall: o.wallGuid, offset: o.offset, width: o.width, face: o.face }));
    default: throw new Error('unknown step ' + s.fn);
  }
};
let group = 'tools';
const scenarios = [];
const sc = async (name, base, steps) => {
  const i = info[base];
  const o = await B.runOp(name, i.text, (w) => {
    st = 1;
    const results = [];
    for (const s of steps) { try { results.push({ ok: clean(run(w, s, i, results)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } }
    return { results };
  });
  scenarios.push({ name, group, base, steps, op: o });
};
const R = (wall, reference = 'center', station = 0.5, more) => ({ wall, reference, station, ...(more || {}) });
const SD = (refs, o = {}) => ({ fn: 'saveDim', input: { refs, axis: 'x', offset: 500, view: 'plan:Level 1', level: 0, ...o } });
const HD = (k, o) => ({ fn: 'addHold', spec: { kind: 'dim', dim: { from: k, path: ['guid'] }, ...(o || {}) } });
const mv = (wall, a, b) => ({ fn: 'updateWall', wall, changes: { a, b } });
const HP = (wall, a, b) => ({ fn: 'holdPlan', moves: [{ wall, a, b }], driven: [wall] });
const RD = { fn: 'readDims' }, RH = { fn: 'readHolds' }, SY = { fn: 'sync' };
// ---------------------------------------------------------------------------------------------------------- reference dimensions
await sc('dim-plain', 'open', [SD([R(4), R(1)]), RD, SY, RD, { fn: 'sync' }]);
await sc('dim-axes', 'open', [SD([R(4), R(1)], { axis: 'aligned' }), SD([R(4), R(1, 'exterior')], { axis: 'y' }), SD([R(0, 'exterior', 0.2), R(2, 'interior', 0.7)], { axis: 'aligned', units: 'mm' }), SD([R(3), R(1)], { offset: -200, units: 'bogus' }), SY, RD]);
await sc('dim-refused', 'open', [SD([R(4)]), SD([R(4), R(4)]), SD([R(4), R(1)], { view: 'sheet:x' }), SD([R(4), R(1)], { level: 1 }), SD([R(4), R(1)], { axis: 'z' }), SD([R(4), R(1)], { offset: 1e9 }), SD([R(4), R('nope')]), SD([R(4), R(1)], { guid: 'nope' }), SD([R(4, 'bogus'), R(1)]), SD([R(4), R(1, 'center', 1.5)]), RD]);
await sc('dim-one-wall', 'open', [SD([R(0, 'exterior'), R(0, 'interior')], { axis: 'aligned' }), SD([R(0, 'exterior'), R(0, 'interior', 0.2)], { axis: 'y' }), SD([R(0, 'exterior'), R(0, 'exterior')], { axis: 'y' }), SD([R(0, 'layer1'), R(0, 'coreExterior')], { axis: 'aligned' }), SY, RD]);
await sc('dim-update', 'open', [SD([R(4), R(1)]), { ...SD([R(4), R(3)], { guid: { from: 0, path: ['guid'] } }) }, SY, RD, { ...SD([R(4), R(3)], { guid: { from: 0, path: ['guid'] }, level: 1 }) }]);
await sc('dim-follows-walls', 'open', [SD([R(4), R(1)]), SY, mv(4, [3500, 0], [3500, 3000]), SY, RD, mv(1, [6000, 0], [6000, 0]), SY, RD]);
await sc('dim-ab', 'ab', [SD([R(0, 'exterior'), R(1, 'interior')], { axis: 'aligned' }), SY, RD]);
await sc('dim-curved', 'open', [SD([R(5), R(6)], { level: 1 }), SD([R(5, 'exterior'), R(6)], { level: 1, axis: 'x' }), SY, RD]);
// ----------------------------------------------------------------------------------------------------------------------- holds
const L1 = (wall, to, o) => ({ fn: 'addHold', spec: { kind: 'line', wall, ref: 'center', to: { wall: to, ref: 'center' }, ...(o || {}) } });
await sc('hold-line', 'open', [L1(4, 1), RH, HP(1, [6500, 0], [6500, 4000]), HP(4, [3500, 0], [3500, 3000]), HP(4, [3500, 0], [3600, 3000])]);
await sc('hold-line-refused', 'open', [L1(4, 0), L1(4, 4), L1(4, 'nope'), L1('nope', 1), L1(4, 1, { off: 100 }), RH, L1(4, 3)]);
await sc('hold-line-faces', 'open', [L1(4, 1, { ref: 'exterior', to: { wall: 1, ref: 'interior' } }), RH, HP(1, [6200, 0], [6200, 4000])]);
await sc('hold-twice', 'open', [L1(4, 1), L1(4, 1), L1(4, 3), RH]);
await sc('hold-dim', 'open', [SD([R(4), R(1)]), HD(0), RH, HP(4, [3500, 0], [3500, 3000]), HP(1, [6500, 0], [6500, 4000])]);
await sc('hold-dim-refused', 'open', [HD(9), SD([R(4), R(1)]), { fn: 'addHold', spec: { kind: 'dim', dim: 'nope' } }, SD([R(0, 'exterior', 0.5), R(0, 'interior', 0.5)], { axis: 'aligned' }), HD(3), RH]);
await sc('hold-eq', 'open', [SD([R(3), R(4)]), SD([R(4), R(1)]), { fn: 'makeEqual', dims: [{ from: 0, path: ['guid'] }, { from: 1, path: ['guid'] }] }, RH, { fn: 'walls' }, RD, { fn: 'setEqShow', hold: { from: 2, path: ['id'] }, show: 'value-eq' }, RH]);
await sc('hold-eq-refused', 'open', [SD([R(3), R(4)]), SD([R(4), R(1)]), SD([R(0, 'exterior', 0.1), R(2, 'exterior', 0.1)], { axis: 'y' }), { fn: 'makeEqual', dims: [{ from: 0, path: ['guid'] }, { from: 2, path: ['guid'] }] }, { fn: 'makeEqual', dims: [{ from: 0, path: ['guid'] }] }, { fn: 'makeEqual', dims: [{ from: 0, path: ['guid'] }, { from: 1, path: ['guid'] }] }, { fn: 'makeEqual', dims: [{ from: 0, path: ['guid'] }, { from: 1, path: ['guid'] }] }, RH]);
await sc('hold-eq-moves', 'open', [SD([R(3), R(4)]), SD([R(4), R(1)]), { fn: 'makeEqual', dims: [{ from: 0, path: ['guid'] }, { from: 1, path: ['guid'] }] }, HP(1, [7000, 0], [7000, 4000]), HP(4, [3300, 0], [3300, 3000])]);
await sc('hold-remove', 'open', [L1(4, 1), L1(3, 4, {}), RH, { fn: 'removeHolds', ids: [{ from: 0, path: ['id'] }] }, RH, { fn: 'removeHolds', ids: ['nope'] }, RH]);
await sc('hold-lost-wall', 'open', [L1(4, 1), L1(3, 1), RH, { fn: 'removeHolds', ids: [] }, RH]);
// ------------------------------------------------------------------------------------------------------------------------ grids
const GA = (tag, a, b) => ({ tag, a, b });
const placeG = { fn: 'placeGrid', storey: 0, axes: [GA('A', [2000, -1000], [2000, 5000]), GA('B', [5000, -1000], [5000, 5000]), GA('C', [-1000, 2000], [8000, 2000])] };
await sc('grid-line-hold', 'open', [placeG, L1(3, 4), { fn: 'addHold', spec: { kind: 'line', wall: 3, ref: 'center', to: { grid: 'A' } } }, { fn: 'addHold', spec: { kind: 'line', wall: 4, ref: 'center', to: { grid: 'B' } } }, RH, { fn: 'changeGridAxis', tag: 'A', c: { a: [2400, -1000], b: [2400, 5000] }, storey: 0 }, { fn: 'walls' }, { fn: 'changeGridAxis', tag: 'B', c: { a: [4500, -1000], b: [4500, 5000] }, storey: 0 }, { fn: 'walls' }]);
await sc('grid-end-hold', 'open', [placeG, { fn: 'addHold', spec: { kind: 'end', wall: 3, end: 'a', to: { grid: 'C' } } }, { fn: 'addHold', spec: { kind: 'end', wall: 1, end: 'b', to: { grid: 'C' } } }, { fn: 'addHold', spec: { kind: 'line', wall: 3, ref: 'center', to: { grid: 'C' } } }, RH, { fn: 'addHold', spec: { kind: 'end', wall: 3, end: 'b', to: { grid: 'C' } } }, { fn: 'addHold', spec: { kind: 'end', wall: 3, end: 'a', to: { grid: 'Z' } } }]);
await sc('grid-remove', 'open', [placeG, { fn: 'addHold', spec: { kind: 'line', wall: 3, ref: 'center', to: { grid: 'A' } } }, { fn: 'addHold', spec: { kind: 'line', wall: 4, ref: 'center', to: { grid: 'B' } } }, RH, { fn: 'afterGridRemove', tags: ['A'] }, RH, { fn: 'afterGridRemove', tags: ['nope'] }, RH]);
await sc('grid-rename', 'open', [placeG, { fn: 'addHold', spec: { kind: 'line', wall: 3, ref: 'center', to: { grid: 'A' } } }, RH, { fn: 'changeGridAxis', tag: 'A', c: { tag: 'Q' }, storey: 0 }, RH, { fn: 'changeGridAxis', tag: 'Q', c: { a: [2100, -1000], b: [2100, 5000] }, storey: 0 }, { fn: 'walls' }]);
// pair dimensions: a grid line, a wall end, a door
const GRf = (tag, near) => ({ grid: tag, near });
await sc('pair-dim', 'open', [placeG, SD([GRf('A', [2000, 1000]), R(4)]), SD([GRf('A', [2000, 1000]), GRf('B', [5000, 1000])]), SD([R(4), GRf('B', [5000, 1000])], { axis: 'aligned' }), RD, SY, RD, { fn: 'followOf', dim: { from: 1, path: ['guid'] } }]);
await sc('pair-lock', 'open', [placeG, SD([GRf('A', [2000, 1000]), R(4)], { axis: 'aligned' }), HD(1), RH, { fn: 'changeGridAxis', tag: 'A', c: { a: [1500, -1000], b: [1500, 5000] }, storey: 0 }, { fn: 'keepDimHolds' }, { fn: 'walls' }, RD]);
await sc('pair-lock-two-grids', 'open', [placeG, SD([GRf('A', [2000, 1000]), GRf('B', [5000, 1000])], { axis: 'aligned' }), HD(1), RH, { fn: 'changeGridAxis', tag: 'B', c: { a: [5400, -1000], b: [5400, 5000] }, storey: 0 }, { fn: 'keepDimHolds' }, RH, RD]);
await sc('pair-lock-wall', 'open', [placeG, SD([R(4), GRf('B', [5000, 1000])], { axis: 'aligned' }), HD(1), RH, { fn: 'keepDimHolds' }, { fn: 'changeGridAxis', tag: 'B', c: { a: [5200, -1000], b: [5200, 5000] }, storey: 0 }, { fn: 'keepDimHolds' }, { fn: 'walls' }, mv(4, [3200, 0], [3200, 3000]), { fn: 'keepDimHolds' }, { fn: 'walls' }]);
await sc('pair-set-value', 'open', [placeG, SD([GRf('A', [2000, 1000]), R(4)], { axis: 'aligned' }), { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 1500 }, { fn: 'walls' }, { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 1500 }, { fn: 'setPairValue', dim: 'nope', value: 10 }, RD]);
await sc('pair-eq-mixed', 'open', [placeG, SD([GRf('A', [2000, 1500]), R(4)], { axis: 'aligned' }), SD([R(4), R(1, 'center', 0.375)], { axis: 'aligned' }), { fn: 'makeEqual', dims: [{ from: 1, path: ['guid'] }, { from: 2, path: ['guid'] }] }, RH, { fn: 'walls' }, { fn: 'changeGridAxis', tag: 'A', c: { a: [1000, -1000], b: [1000, 5000] }, storey: 0 }, { fn: 'keepDimHolds' }, { fn: 'walls' }, RH, mv(1, [7000, 0], [7000, 4000]), { fn: 'keepDimHolds' }, { fn: 'walls' }]);
await sc('pair-eq-inner', 'open', [placeG, SD([GRf('A', [2000, 1000]), R(4)], { axis: 'aligned' }), SD([R(4), GRf('B', [5000, 1000])], { axis: 'aligned' }), { fn: 'makeEqual', dims: [{ from: 1, path: ['guid'] }, { from: 2, path: ['guid'] }] }, mv(4, [3000, 0], [3200, 3000]), { fn: 'keepDimHolds' }, RH]);
// ------------------------------------------------------------------------------------------------------------------------- cut
const SP = (wall, o) => ({ fn: 'split', wall, ...o });
const parts = (k, i) => ({ from: k, path: ['parts', i] });
const DR = (wall, offset, o) => ({ fn: 'addOpening', spec: { wall, typeKey: 'door-single', offset, width: 900, height: 2100, ...(o || {}) } });
const WN = (wall, offset, o) => ({ fn: 'addOpening', spec: { wall, typeKey: 'win-single-hung', offset, width: 1000, height: 1200, sill: 900, ...(o || {}) } });
const OP = { fn: 'openings' };
const ENDA = (wall, station = 0) => ({ wall, reference: 'center', station, end: true });
const OPR = (k, at) => ({ opening: { from: k, path: ['guid'] }, at });
await sc('pair-opening', 'open', [DR(0, 800), SD([ENDA(0, 0), OPR(0, 'a')], { axis: 'aligned' }), RD, HD(1), RH, mv(0, [-300, 0], [6000, 0]), { fn: 'keepDimHolds' }, OP, SY, RD, { fn: 'followOf', dim: { from: 1, path: ['guid'] } }]);
await sc('pair-opening-offwall', 'open', [DR(0, 800), SD([ENDA(0, 0), OPR(0, 'a')], { axis: 'aligned' }), HD(1), mv(0, [1500, 0], [6000, 0]), { fn: 'keepDimHolds' }, OP, { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 6500 }, OP]);
await sc('pair-eq-opening', 'open', [DR(0, 800), WN(0, 4000), SD([ENDA(0, 0), OPR(0, 'a')], { axis: 'aligned' }), SD([OPR(0, 'a'), OPR(1, 'a')], { axis: 'aligned' }), { fn: 'makeEqual', dims: [{ from: 2, path: ['guid'] }, { from: 3, path: ['guid'] }] }, RH, OP, mv(0, [-500, 0], [6000, 0]), { fn: 'keepDimHolds' }, OP, RH]);
group = 'cut';
await sc('split-door', 'open', [DR(0, 500), WN(0, 3000), OP, SP(0, { s: 2000 }), OP, { fn: 'walls' }, SP(0, { s: 700 }), SP(2, { s: 100 }), SP(0, { s: 3300, gap: 300 }), OP]);
await sc('split-door-gap', 'open', [DR(0, 500), WN(0, 3000), SP(0, { s: 2000, gap: 400 }), OP, { fn: 'walls' }]);
await sc('delete-seg-door', 'open', [DR(0, 500), WN(0, 3000), DR(0, 5000), OP, { fn: 'deleteSeg', wall: 0, s0: 2000, s1: 2600 }, OP, { fn: 'deleteSeg', wall: 0, s0: 100, s1: 600 }, OP, { fn: 'walls' }]);
await sc('delete-seg-door-in', 'open', [DR(0, 500), WN(0, 3000), OP, { fn: 'deleteSeg', wall: 0, s0: 2800, s1: 4200 }, OP, { fn: 'walls' }]);
await sc('rejoin-door', 'open', [DR(0, 500), WN(0, 3500), SP(0, { s: 2000 }), OP, { fn: 'rejoin', a: 0, b: parts(2, 1) }, OP, { fn: 'walls' }]);
group = 'cut2';
await sc('split-plain', 'open', [SP(0, { s: 2000 }), { fn: 'walls' }, SP(1, { point: [6000, 1000] }), SP(2, { s: 2000, gap: 600 }), SP(3, { s: 1500, free: true }), SP(4, { s: 10 }), SP(4, { s: 1500, gap: 100000 }), SP('nope', { s: 5 }), { fn: 'walls' }]);
await sc('split-curved', 'open', [SP(5, { s: 2000 }), SP(5, { s: 2000, gap: 400, free: true }), { fn: 'walls' }]);
await sc('split-dims', 'open', [SD([R(0, 'center', 0.2), R(2, 'center', 0.5)], { axis: 'aligned' }), SD([R(0, 'center', 0.8), R(2, 'center', 0.5)], { axis: 'aligned' }), SP(0, { s: 3000 }), RD, SY, RD]);
await sc('split-holds', 'open', [L1(4, 1), SP(4, { s: 1500 }), RH, SP(1, { s: 2000, gap: 200 }), RH, { fn: 'walls' }]);
await sc('split-tapered', 'open', [{ fn: 'updateWall', wall: 0, changes: { taper: { ts: 300, te: 200 } } }, SP(0, { s: 2500 }), { fn: 'walls' }, SP(0, { s: 1000, gap: 300 }), { fn: 'walls' }]);
await sc('delete-seg', 'open', [{ fn: 'deleteSeg', wall: 0, s0: 2000, s1: 3000 }, { fn: 'walls' }, { fn: 'deleteSeg', wall: 1, s0: 0, s1: 3000 }, { fn: 'deleteSeg', wall: 2, s0: 3000, s1: 100 }, { fn: 'deleteSeg', wall: 'nope', s0: 1, s1: 2 }, { fn: 'deleteSeg', wall: 4, s0: 1000, s1: 1020 }, { fn: 'walls' }]);
await sc('rejoin', 'open', [SP(0, { s: 2000 }), { fn: 'rejoin', a: 0, b: parts(0, 1) }, { fn: 'walls' }, SP(0, { s: 3000, gap: 400 }), { fn: 'rejoin', a: 0, b: parts(3, 1) }, { fn: 'walls' }]);
group = 'cut';
await sc('rejoin-refused', 'open', [{ fn: 'rejoin', a: 0, b: 1 }, { fn: 'rejoin', a: 0, b: 0 }, { fn: 'rejoin', a: 0, b: 'nope' }, { fn: 'rejoin', a: 0, b: 5 }, { fn: 'rejoin', a: 0, b: 4 }]);
await sc('rejoin-dims-holds', 'open', [SD([R(0, 'center', 0.2), R(2, 'center', 0.5)], { axis: 'aligned' }), L1(4, 1), SP(0, { s: 2000 }), RD, { fn: 'rejoin', a: 0, b: parts(2, 1) }, RD, RH]);
await sc('rejoin-curved', 'open', [SP(5, { s: 1500 }), { fn: 'walls' }, { fn: 'rejoin', a: 5, b: parts(0, 1) }, { fn: 'walls' }]);
// ------------------------------------------------------------------------------------------------------------------------ draw
group = 'draw';
const DP = (o) => ({ fn: 'drawPath', input: { storey: 0, typeKey: 'ext-2x6', ...o } });
const rect = [[0, 0], [3000, 0], [3000, 2000], [0, 2000]];
await sc('draw-rect', 'open', [DP({ path: { points: rect.map((p) => [p[0] + 10000, p[1]]), bulges: [0, 0, 0, 0], closed: true } }), { fn: 'walls' }]);
await sc('draw-faces', 'open', [DP({ path: { points: rect.map((p) => [p[0] + 10000, p[1]]), bulges: [0, 0, 0, 0], closed: true }, reference: 'exterior' }), DP({ path: { points: rect.map((p) => [p[0] + 20000, p[1]]), bulges: [0, 0, 0, 0], closed: true }, reference: 'inside' }), DP({ path: { points: [[0, 6000], [2000, 6000], [3000, 7000]], bulges: [0, 0.4, 0], closed: false }, reference: 'coreCenter', side: 'right' }), { fn: 'walls' }]);
await sc('draw-open', 'open', [DP({ path: { points: [[0, 9000], [2000, 9000], [2000, 11000]], bulges: [0, 0, 0], closed: false }, joinOff: true, typeKey: 'int-2x4', baseOffset: 100, topOffset: -50, height: 2500 }), { fn: 'walls' }]);
await sc('draw-smooth', 'open', [DP({ path: { points: [[0, 9000], [2000, 10000], [4000, 9000], [6000, 10000]], bulges: [0, 0, 0, 0], closed: false, smooth: true } }), DP({ path: { points: [[0, 9000], [100, 9010], [200, 9000]], bulges: [0, 0, 0], closed: false, smooth: true }, typeKey: 'cmu-8' }), { fn: 'walls' }]);
await sc('draw-bad', 'open', [DP({ storey: 2, path: { points: rect, bulges: [0, 0, 0, 0], closed: true } }), DP({ typeKey: 'nope', path: { points: rect, bulges: [0, 0, 0, 0], closed: true } }), DP({ path: { points: [[0, 0]], bulges: [0], closed: false } }), DP({ path: { points: [[0, 0], [0.5, 0]], bulges: [0, 0], closed: false } })]);
const info2 = { open: { walls: info.open.walls, levels: info.open.levels }, ab: { walls: info.ab.walls, levels: info.ab.levels } };
for (const [f, gname] of [['wall_tools_oracle', 'tools'], ['wall_cut_oracle', 'cut'], ['wall_cut2_oracle', 'cut2'], ['wall_draw_oracle', 'draw']]) { const v = { info: info2, scenarios: scenarios.filter((x) => x.group === gname) }; fs.writeFileSync(path.join(out, f + '.json'), JSON.stringify(v)); console.log(f, fs.statSync(path.join(out, f + '.json')).size); }
console.log('scenarios', scenarios.length);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))));
