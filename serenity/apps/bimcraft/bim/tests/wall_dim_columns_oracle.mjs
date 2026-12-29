// The Node oracle for the COLUMN paths of wall-dimensions.js / wall-dim-holds.js (BimCraft 0.17.0): dimensions and locks that name a column, and a column moved by setPairValue (readColumns / remakeColumn of model-columns.js). Same step format as wall_tools_oracle.mjs; the base models are those of data/wall_write_bases_oracle.json (written by wall_write_bases.mjs).
// Each scenario runs its steps in ONE change. Each scenario runs its steps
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
const COL = await bare('model-columns.js'), WT = await bare('wall-tools.js'), DH = await bare('wall-dim-holds.js'), GR = await bare('model-grids.js'), { val } = await imp('ifc-util.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const bases = Object.fromEntries(Object.entries(JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info).map(([k, v]) => [k, v.text]));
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
  const refs = (rs) => rs.map((r) => ({ ...r, ...(r.wall !== undefined ? { wall: g(r.wall) } : {}), ...(r.opening !== undefined ? { opening: g(r.opening) } : {}), ...(r.column !== undefined ? { column: g(r.column) } : {}) }));
  const walls = () => MW.readWalls(w);
  switch (s.fn) {
    case 'saveDim': { const r = DIM.saveWallDimensionIn(w, { ...s.input, refs: refs(s.input.refs), level: lv(s.input.level), ...(s.input.guid !== undefined ? { guid: g(s.input.guid) } : {}) }); return { id: r.id, guid: r.guid }; }
    case 'readDims': return DIM.readWallDimensions(w).map(dimRow);
    case 'sync': DIM.syncWallDimensions(w); return null;
    case 'placeCols': { const r = COL.placeColumns({ ...s.spec, storey: lv(s.storey), points: s.points })(w); return { n: r.ids.length, guids: [...r.made.keys()] }; }
    case 'cols': return COL.readColumns(w, s.storey === undefined ? null : w.byGuid(lv(s.storey))).map((c) => ({ guid: c.guid, at: c.at, shape: c.shape, width: c.width, depth: c.depth, angle: c.angle, height: c.height, baseOffset: c.baseOffset, topOffset: c.topOffset, topLevel: c.topLevel, material: c.material, section: c.section }));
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
let group = 'cols';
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
const RD = { fn: 'readDims' }, RH = { fn: 'readHolds' }, SY = { fn: 'sync' }, CS = { fn: 'cols' }, W = { fn: 'walls' };
const PC = (points, spec = {}, storey = 0) => ({ fn: 'placeCols', storey, points, spec });
const C = (k, i = 0) => ({ column: { from: k, path: ['guids', i] } });
// a column ref is { column: guid }: the step's result gives the guid
await sc('col-dim', 'open', [PC([[2000, 1500], [4500, 2500]], { shape: 'rect', width: 300, depth: 300 }), SD([C(0, 0), R(1)], { axis: 'aligned' }), SD([C(0, 0), C(0, 1)], { axis: 'x' }), RD, SY, RD, CS]);
await sc('col-dim-follows', 'open', [PC([[2000, 1500]], {}), SD([C(0, 0), R(4)], { axis: 'aligned' }), SY, mv(4, [3500, 0], [3500, 3000]), SY, RD]);
await sc('col-set-value', 'open', [PC([[2000, 1500]], { width: 400, depth: 200, angle: 30 }), SD([C(0, 0), R(4)], { axis: 'aligned' }), { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 1200 }, CS, W, RD]);
await sc('col-set-value-y', 'open', [PC([[2000, 1500]], { shape: 'round', width: 350, depth: 350, height: 2800, baseOffset: 100 }), SD([C(0, 0), R(1)], { axis: 'y' }), { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 900 }, CS, RD]);
await sc('col-lock', 'open', [PC([[2000, 1500]], {}), SD([C(0, 0), R(4)], { axis: 'aligned' }), HD(1), RH, mv(4, [3300, 0], [3300, 3000]), { fn: 'keepDimHolds' }, CS, W, RH]);
await sc('col-lock-two', 'open', [PC([[2000, 1500], [3000, 1500]], {}), SD([C(0, 0), C(0, 1)], { axis: 'x' }), HD(1), RH, { fn: 'keepDimHolds' }, CS, { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 1700 }, CS, { fn: 'keepDimHolds' }, CS, RH]);
await sc('col-pinned-missing', 'open', [PC([[2000, 1500]], {}), SD([C(0, 0), R(4)], { axis: 'aligned' }), { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 500 }, { fn: 'setPairValue', dim: { from: 1, path: ['guid'] }, value: 500 }, CS]);
await sc('col-level-2', 'open', [PC([[1000, 1000], [2500, 1000]], { shape: 'rect', width: 250, depth: 250 }, 1), SD([C(0, 0), C(0, 1)], { axis: 'x', level: 1, view: 'plan:Level 2' }), SY, RD, { fn: 'cols', storey: 1 }, { fn: 'cols', storey: 0 }]);
await sc('col-eq', 'open', [PC([[1000, 1500], [2500, 1500], [4200, 1500]], {}), SD([C(0, 0), C(0, 1)], { axis: 'x' }), SD([C(0, 1), C(0, 2)], { axis: 'x' }), { fn: 'makeEqual', dims: [{ from: 1, path: ['guid'] }, { from: 2, path: ['guid'] }] }, RH, { fn: 'keepDimHolds' }, CS, mv(1, [5200, 0], [5200, 4000]), { fn: 'keepDimHolds' }, CS, RH]);
const info2 = { open: { walls: info.open.walls, levels: info.open.levels } };
fs.writeFileSync(path.join(out, 'wall_dim_columns_oracle.json'), JSON.stringify({ info: info2, scenarios }));
console.log('scenarios', scenarios.length);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))));
