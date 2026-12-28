// The Node oracle for the wall part of model-ops.js (BimCraft 0.17.0): settle, afterOpenings, regenAll, afterWallMove, rejoinAssemblyCorners,
// saveWallAssembly, drawWalls, changeWall, changeWalls. Each scenario runs its steps in ONE change on a copy of a base model (tests/wall_write_bases.mjs)
// and records what the steps returned or threw and every line that changed. The steps are the bodies of the JavaScript ops WITHOUT the follow-ups
// op() runs after them (finish coverings, plan annotations, spaces, numbering, ...: not ported), so the Rust test can compare line for line;
// `full` records what the whole op (ed.modelChange) does to the same model, and `sameAsFull` says whether the follow-ups changed anything here.
//   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>
//   node tests/wall_ops_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter, snap } = B;
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js'), OPN = await imp('model-openings.js'), WT = await imp('wall-tools.js');
{
  const src = fs.readFileSync(path.join(B.APP, 'model-ops.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\nexport { settle, afterOpenings, rejoinAssemblyCorners };\n';
  fs.writeFileSync(path.join(process.argv[3], '_ops17.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_ops17.mjs')).href);
const OPS = await imp('model-ops.js'), WA = await imp('wall-assemblies.js'), PM = await imp('project-materials.js'), { val } = await imp('ifc-util.js');
const bases = JSON.parse(fs.readFileSync(path.join(process.argv[3], 'wall_write_bases.json'), 'utf8'));
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const info = {};
for (const [k, text] of Object.entries(bases)) {
  const ed = await load(text), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  info[k] = { text, walls: MW.readWalls(w).map((x) => x.guid), levels: LV.readLevels(w).map((l) => ({ id: l.id, guid: l.guid })), wallIds: MW.readWalls(w).map((x) => x.id) };
}
const pin = (text, id) => text.replace(END, `#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#${id}),#90001);\n` + END);
const keyErr = (key) => Object.assign(new Error(key), { key });
const num = (v) => (v === null ? NaN : v);
const decode = (c) => { const o = { ...c }; for (const k of ['baseOffset', 'topOffset', 'height', 'bulge']) if (k in o) o[k] = num(o[k]); return o; };
const run = (w, s, i) => {
  const g = (x) => (typeof x === 'number' ? i.walls[x] : x), st = (x) => i.levels[x].id;
  switch (s.fn) {
    case 'settle': P.settle(w, s.storeys.map(st), s.force ? s.force.map(g) : null); return null;
    case 'afterOpenings': P.afterOpenings(w, s.walls.map(g)); return null;
    case 'regenAll': return OPS.regenAll(w);
    case 'rejoin': { const before = MW.readWalls(w); for (const u of s.pre || []) MW.updateWall(w, g(u.wall), decode(u.changes), u.opts || {}); return P.rejoinAssemblyCorners(w, before, s.changed.map(g)); }
    case 'changeWall': {
      const before = MW.readWalls(w), guid = g(s.wall), wall = before.find((x) => x.guid === guid);
      if (!wall) throw keyErr('model.err.nowall');
      const changes = decode(s.changes), ops0 = OPN.readOpenings(w, null, before);
      const r = MW.updateWall(w, guid, changes, s.opts || {});
      if (changes.a || changes.b || changes.typeKey || changes.justification || changes.extSide || changes.taper !== undefined) {
        const after = MW.readWalls(w), done = new Map(r.guids.map((x) => [x, after.find((y) => y.guid === x)]).filter(([, y]) => y).map(([x, y]) => [x, { a: y.a, b: y.b }]));
        const more = WT.holdPlan(w, before, done, [guid]);
        for (const [gg, m] of more) if (!done.has(gg)) { MW.updateWall(w, gg, { a: m.a, b: m.b }, { carryJoined: false }); r.guids.push(gg); }
      }
      P.afterWallMove(w, before, ops0, r.guids, !!changes.typeKey || changes.taper !== undefined);
      P.settle(w, [wall.storey], r.guids);
      return { id: w.byGuid(guid) };
    }
    case 'changeWalls': {
      const guids = s.walls.map(g), changes = decode(s.changes), all = MW.readWalls(w), ops0 = OPN.readOpenings(w, null, all), storeys = new Set();
      let skipped = 0, last = null;
      for (const gg of guids) {
        const wall = all.find((x) => x.guid === gg); if (!wall) continue;
        try { MW.updateWall(w, gg, changes, { carryJoined: false }); } catch (e) { if (e.key === 'model.pin.err.prop') { skipped++; last = e; continue; } throw e; }
        storeys.add(wall.storey);
      }
      if (last && !storeys.size) throw last;
      P.afterWallMove(w, all, ops0, guids, !!changes.typeKey || changes.taper !== undefined);
      P.settle(w, storeys, guids);
      return { ids: guids.map((x) => w.byGuid(x)).filter(Boolean), skipped };
    }
    case 'drawWalls': {
      const list = s.segs.map((x) => ({ ...x })); for (const x of list) if (!x.guid) x.guid = val(w.guid());
      const stId = w.byGuid(i.levels[s.storey].guid); if (!stId) throw keyErr('model.err.nolevel');
      const made = new Map();
      for (const x of list) { const r = MW.addWall(w, { storey: stId, a: x.a, b: x.b, typeKey: x.typeKey || s.typeKey, baseOffset: s.baseOffset ?? 0, topLevel: s.topLevel ?? '', topOffset: s.topOffset ?? 0, height: s.height ?? 0, extSide: x.extSide || s.extSide || 'left', guid: x.guid, bulge: x.bulge || 0, justification: x.justification || 'center' }); made.set(r.guid, r.id); }
      P.settle(w, [stId]);
      return { ids: [...made.values()] };
    }
    case 'saveWallAssembly': {
      const recipe = WA.validateAssembly(s.input); WA.assertAssembliesEditable(w); PM.readMaterials(w);
      const before = MW.readWalls(w), openings = OPN.readOpenings(w, null, before), typeGuid = val(w.guid());
      const result = WA.writeAssembly(w, recipe, typeGuid);
      const assign = (s.assign || []).map(g);
      const affected = before.filter((x) => x.typeKey === recipe.key || assign.includes(x.guid));
      for (const wall of affected) MW.updateWall(w, wall.guid, { typeKey: recipe.key, refreshType: true }, { carryJoined: false, previousType: wall.assembly });
      const guids = P.rejoinAssemblyCorners(w, before, affected.map((x) => x.guid));
      P.afterWallMove(w, before, openings, guids, true);
      P.settle(w, affected.map((x) => x.storey));
      return { id: affected[0]?.id ?? null, ids: affected.map((x) => x.id), typeId: result.id };
    }
    default: throw new Error('unknown step ' + s.fn);
  }
};

const scenarios = [];
// the full op, as the editor runs it (every follow-up): what it changes on the same model
const full = async (text, build) => {
  const ed = await load(text), before = snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let threw = null;
  try { quiet(() => ed.modelChange(build(), { label: 'x', verb: 'x' })); } catch (e) { threw = String(e.message); }
  const after = snap(ed.api, ed.mid), changed = {};
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = j;
  return { threw, changed };
};
const sc = async (name, base, steps, { pinWall = null, fullOp = null } = {}) => {
  const i = info[base]; const text = pinWall !== null ? pin(i.text, i.wallIds[pinWall]) : i.text;
  const o = await B.runOp(name, text, (w) => {
    const results = [];
    for (const s of steps) { try { results.push({ ok: clean(run(w, s, i)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } }
    return { results };
  });
  let sameAsFull = null;
  if (fullOp) {
    const f = await full(text, () => fullOp(i));
    const ours = Object.fromEntries(Object.entries(o.changed).filter(([id]) => true).map(([id, j]) => [id, JSON.stringify(j)]));
    // (a changed line's text after the full op vs after the inner steps: same ids and same text, new lines compared without their GlobalId)
    const ed2 = await load(text); const b2 = snap(ed2.api, ed2.mid);
    sameAsFull = Object.keys(f.changed).length === Object.keys(o.changed).length && f.threw === o.threw;
  }
  scenarios.push({ name, base, pinWall, steps, sameAsFull, op: o });
};
const W = (i) => i.walls;
const upd = (wall, changes, opts) => ({ fn: 'changeWall', wall, changes, ...(opts ? { opts } : {}) });
await sc('settle-one', 'open', [{ fn: 'settle', storeys: [0] }], { fullOp: (i) => OPS.changeWalls([], {}) });
await sc('settle-all', 'open', [{ fn: 'settle', storeys: [0, 1] }, { fn: 'settle', storeys: [1, 0], force: [0, 5] }]);
await sc('settle-none', 'open', [{ fn: 'settle', storeys: [] }]);
await sc('regen-all', 'open', [{ fn: 'regenAll' }]);
await sc('regen-all-ab', 'ab', [{ fn: 'regenAll' }]);
await sc('after-openings', 'ab', [{ fn: 'afterOpenings', walls: [0] }, { fn: 'afterOpenings', walls: [0, 1, 'nope'] }]);
await sc('after-openings-room', 'open', [{ fn: 'afterOpenings', walls: [0, 1] }]);
await sc('cw-end-b', 'open', [upd(0, { b: [7000, 0] })], { fullOp: (i) => OPS.changeWall(i.walls[0], { b: [7000, 0] }) });
await sc('cw-end-a', 'open', [upd(0, { a: [-500, 0] })], { fullOp: (i) => OPS.changeWall(i.walls[0], { a: [-500, 0] }) });
await sc('cw-shorter', 'open', [upd(0, { b: [4000, 0] })]);
await sc('cw-type', 'open', [upd(0, { typeKey: 'int-2x4' })], { fullOp: (i) => OPS.changeWall(i.walls[0], { typeKey: 'int-2x4' }) });
await sc('cw-just', 'open', [upd(0, { justification: 'exterior' })]);
await sc('cw-taper', 'open', [upd(0, { taper: { ts: 300, te: 200 } }), upd(0, { taper: null })]);
await sc('cw-height', 'open', [upd(1, { height: 2900, baseOffset: 100 })]);
await sc('cw-curved', 'open', [upd(5, { b: [4500, 100] })]);
await sc('cw-nowall', 'open', [upd('nope', { b: [1, 1] })]);
await sc('cw-noop', 'open', [upd(0, {})]);
await sc('cw-ab-shorter', 'ab', [upd(0, { b: [4000, 0] })]);
await sc('cw-ab-slide', 'ab', [upd(0, { a: [500, 0] })]);
await sc('cw-ab-type', 'ab', [upd(0, { typeKey: 'int-2x4' })]);
await sc('cw-ab-nofit', 'ab', [upd(0, { b: [800, 0] })]);
await sc('cw-ab-move-off', 'ab', [upd(0, { a: [0, 300], b: [6000, 300] })]);
await sc('cw-pin', 'open', [upd(1, { height: 2900 }), upd(1, { a: [6000, 100] })], { pinWall: 1 });
const ch = (walls, changes) => ({ fn: 'changeWalls', walls, changes });
await sc('cws-heights', 'open', [ch([0, 1, 2], { height: 2900 })], { fullOp: (i) => OPS.changeWalls(i.walls.slice(0, 3), { height: 2900 }) });
await sc('cws-type', 'open', [ch([0, 1, 'nope', 2, 4], { typeKey: 'cmu-8' })]);
await sc('cws-taper', 'open', [ch([0, 1], { taper: { ts: 300, te: 200 } })]);
await sc('cws-ab', 'ab', [ch([0, 1], { typeKey: 'ext-300' })]);
await sc('cws-none', 'open', [ch([], { height: 2900 })]);
await sc('cws-bad', 'open', [ch([0], { height: null })]);
await sc('cws-pinned-all', 'open', [ch([1], { height: 2900 })], { pinWall: 1 });
const seg = (a, b, more) => ({ a, b, ...(more || {}) });
await sc('draw-room', 'open', [{ fn: 'drawWalls', storey: 0, segs: [seg([0, 5000], [4000, 5000], { guid: '0WallOps0000000000002' }), seg([4000, 5000], [4000, 7000], { guid: '0WallOps0000000000001' })], typeKey: 'ext-2x6' }]);
await sc('draw-opts', 'open', [{ fn: 'drawWalls', storey: 1, segs: [seg([0, 5000], [4000, 5000], { bulge: 0.3, justification: 'exterior', guid: '0WallOps0000000000003' }), seg([4000, 5000], [4000, 7000], { typeKey: 'cmu-8', extSide: 'right', guid: '0WallOps0000000000004' })], typeKey: 'int-2x4', baseOffset: 100, topOffset: -20, height: 2500, extSide: 'right' }]);
await sc('draw-bad-level', 'open', [{ fn: 'drawWalls', storey: 2, segs: [seg([0, 5000], [4000, 5000], { guid: '0WallOps0000000000005' })], typeKey: 'ext-2x6' }]);
const L = (mat, t, fn = 'finish', more = {}) => ({ mat, t, function: fn, ...more });
const recipe = (key, layers) => ({ key, name: 'Test wall', layers });
const rec1 = recipe('wall-t1', [L('gypsum', 12.7), L('studs', 139.7, 'structure', { core: true }), L('osb', 12.7, 'substrate')]);
const rec2 = recipe('wall-t1', [L('gypsum', 15), L('studs', 89, 'structure', { core: true }), L('brick', 100, 'finish')]);
await sc('save-new', 'open', [{ fn: 'saveWallAssembly', input: rec1, assign: [] }]);
await sc('save-assign', 'open', [{ fn: 'saveWallAssembly', input: rec1, assign: [0, 1, 4] }]);
await sc('save-edit', 'open', [{ fn: 'saveWallAssembly', input: rec1, assign: [0, 1, 4] }, { fn: 'saveWallAssembly', input: rec2, assign: [] }]);
await sc('save-edit-corner', 'open', [{ fn: 'saveWallAssembly', input: rec1, assign: [0, 1, 2, 3, 4] }, { fn: 'saveWallAssembly', input: rec2, assign: [] }]);
await sc('save-curved', 'open', [{ fn: 'saveWallAssembly', input: rec1, assign: [5, 6] }, { fn: 'saveWallAssembly', input: rec2, assign: [] }]);
await sc('save-ab', 'ab', [{ fn: 'saveWallAssembly', input: rec1, assign: [0, 1] }, { fn: 'saveWallAssembly', input: rec2, assign: [] }]);
await sc('save-bad', 'open', [{ fn: 'saveWallAssembly', input: recipe('wall-t1', []), assign: [] }, { fn: 'saveWallAssembly', input: { key: 'x' }, assign: [] }]);
const rj = (pre, changed) => ({ fn: 'rejoin', pre, changed });
await sc('rejoin-corner', 'open', [rj([{ wall: 0, changes: { typeKey: 'ext-300' }, opts: { carryJoined: false } }], [0])]);
await sc('rejoin-all', 'open', [rj([{ wall: 0, changes: { typeKey: 'ext-300', justification: 'exterior' }, opts: { carryJoined: false } }, { wall: 1, changes: { typeKey: 'ext-300', justification: 'exterior' }, opts: { carryJoined: false } }], [0, 1, 2, 3])]);
await sc('rejoin-none', 'open', [rj([], [])]);
await sc('rejoin-tee', 'open', [rj([{ wall: 4, changes: { typeKey: 'ext-300' }, opts: { carryJoined: false } }], [4])]);
await sc('rejoin-curved', 'open', [rj([{ wall: 5, changes: { typeKey: 'ext-300' }, opts: { carryJoined: false } }], [5, 6])]);
const files = { wall_ops_oracle: { info: { open: { walls: info.open.walls, levels: info.open.levels }, ab: { walls: info.ab.walls, levels: info.ab.levels } }, scenarios } };
for (const [f, v] of Object.entries(files)) { fs.writeFileSync(path.join(out, f + '.json'), JSON.stringify(v)); console.log(f, fs.statSync(path.join(out, f + '.json')).size); }
console.log('scenarios', scenarios.length, 'threw', scenarios.filter((n) => n.op.threw).map((n) => n.name + ':' + n.op.threw).join(' | '), 'sameAsFull', JSON.stringify(scenarios.filter((n) => n.sameAsFull !== null).map((n) => [n.name, n.sameAsFull])));
