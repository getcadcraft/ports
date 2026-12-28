// The Node oracle for the 0.17 write side of model-walls.js (BimCraft 0.17.0): addWall, updateWall (every kind of change, hostile values, pins),
// deleteWalls, regenWalls, setJoinStyleRecord, moveAdoptedOpenings, storedShape, and the pure rows (wallType, typeAt, typeName, locationOffset,
// wallSpan, wallLevelsPassed, wallsThrough, topLevelChoices, boundingWalls, taper plans through updateWall). Each scenario runs its
// steps in ONE change on a copy of a base model and records what the steps returned or threw and every line that changed; the Rust test runs the
// same steps. Writes tests/data/wall_write_bases_oracle.json (the base models), wall_write_oracle.json and wall_update_oracle.json.
//   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>
//   node tests/wall_write_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet, R, D, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter } = B;
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js');
if (!MW.wallShapeHooks()) throw new Error('the Shape hooks are not installed (ifc-edit.js loads wall-shape.js, as the app does)');
const bases = JSON.parse(fs.readFileSync(path.join(process.argv[3], 'wall_write_bases.json'), 'utf8'));
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const info = {};
for (const [k, text] of Object.entries(bases)) {
  const ed = await load(text), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  info[k] = { text, walls: MW.readWalls(w).map((x) => x.guid), levels: LV.readLevels(w).map((l) => ({ id: l.id, guid: l.guid })), wallIds: MW.readWalls(w).map((x) => x.id) };
}
const pin = (text, id) => text.replace(END, `#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#${id}),#90001);\n` + END);
const rnd = (k) => k;
// steps: the call by name, with arguments as plain JSON (null where the JavaScript gets NaN or an absent number)
const num = (v) => (v === null ? NaN : v);
const decodeChanges = (c) => { const o = { ...c }; for (const k of ['baseOffset', 'topOffset', 'height', 'bulge']) if (k in o) o[k] = num(o[k]); if (o.taper && typeof o.taper === 'object') o.taper = { ...o.taper }; if (o.a && Array.isArray(o.a)) o.a = o.a.map(num); if (o.b && Array.isArray(o.b)) o.b = o.b.map(num); return o; };
const run = (w, base, s, guids, levels) => {
  const g = (i) => (typeof i === 'number' ? guids[i] : i);
  switch (s.fn) {
    case 'addWall': { const sp = { ...s.spec }; if (sp.storey !== undefined) sp.storey = levels[sp.storey].id; for (const k of ['a', 'b']) if (Array.isArray(sp[k])) sp[k] = sp[k].map(num); for (const k of ['bulge', 'height', 'baseOffset', 'topOffset']) if (k in sp) sp[k] = num(sp[k]); if (s.badStorey) sp.storey = s.badStorey; return MW.addWall(w, sp); }
    case 'updateWall': return MW.updateWall(w, g(s.wall), decodeChanges(s.changes || {}), s.opts || {});
    case 'deleteWalls': return MW.deleteWalls(w, s.walls.map(g));
    case 'regenWalls': return MW.regenWalls(w, s.storey === null || s.storey === undefined ? null : levels[s.storey].id, s.force ? s.force.map(g) : null);
    case 'regenAttached': return MW.regenAttached(w);
    case 'storedShape': return MW.storedShape(w, w.byGuid(g(s.wall)));
    case 'setJoinStyleRecord': { const recs = MW.readJoinRecords(w); const key = s.key !== undefined ? s.key : recs[s.rec]?.key; const r = MW.setJoinStyleRecord(w, key, s.args || {}); return { key: r.key, kind: r.kind, a: r.a, b: r.b, relId: r.relId }; }
    case 'readJoinRecords': return MW.readJoinRecords(w).map((r) => ({ key: r.key, kind: r.kind, style: r.style, through: r.through }));
    case 'moveAdoptedOpenings': { const wall = MW.readWalls(w).find((x) => x.guid === g(s.wall)); return MW.moveAdoptedOpenings(w, wall, s.shift) ?? null; }
    case 'staleWallStoreys': return MW.staleWallStoreys(w);
    case 'takeLineFallbacks': return MW.takeLineFallbacks();
    case 'readWalls': return MW.readWalls(w).map((x) => ({ guid: x.guid, a: x.a, b: x.b, len: x.len, t: x.t, height: x.height, typeKey: x.typeKey, extSide: x.extSide, justification: x.justification, bulge: x.bulge, ts: x.ts ?? null, te: x.te ?? null, fix: x.fix ?? null, baseOffset: x.baseOffset, topLevel: x.topLevel, topOffset: x.topOffset, joinOff: x.joinOff, showOn: x.showOn ?? null, showAs: x.showAs ?? null }));
    default: throw new Error('unknown step ' + s.fn);
  }
};
const scenarios = [];
const sc = async (name, base, steps, { edit = null } = {}) => {
  const i = info[base]; let text = i.text;
  if (edit) text = edit(text, i);
  const o = await B.runOp(name, text, (w) => {
    const results = [];
    for (const s of steps) {
      try { const r = run(w, base, s, i.walls, i.levels); results.push({ ok: clean(r) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); if (s.stop) throw e; }
    }
    return { results };
  });
  scenarios.push({ name, base, edit: edit ? edit.name : null, steps, ...(edit ? { text } : {}), op: o });
};
const upd = (wall, changes, opts) => ({ fn: 'updateWall', wall, changes, ...(opts ? { opts } : {}) });
const add = (spec, extra) => ({ fn: 'addWall', spec, ...(extra || {}) });
const regen = (storey, force) => ({ fn: 'regenWalls', storey, ...(force ? { force } : {}) });
const GU = (n) => '0WallWrite' + String(n).padStart(12, '0');
// ----- addWall
const L0 = 0;
await sc('add-plain', 'room', [add({ storey: L0, a: [1000, 500], b: [2500, 500], guid: GU(1) })]);
await sc('add-types', 'room', ['ext-2x4', 'brick-2x4', 'int-2x6', 'cmu-8', 'concrete-200', 'ext-300', 'int-100', 'generic-200', 'generic-100', 'ext-2x6@200', 'ext-2x6@5', 'nope'].map((k, i) => add({ storey: L0, a: [1000, 500 + 100 * i], b: [2500, 500 + 100 * i], typeKey: k, guid: GU(10 + i) })));
await sc('add-right-height', 'room', [add({ storey: L0, a: [1000, 500], b: [2500, 800], extSide: 'right', baseOffset: 150, topLevel: '', topOffset: -50, height: 2700, guid: GU(2) }), add({ storey: 1, a: [0, 0], b: [0, 3000], topLevel: 'x', guid: GU(3) })]);
await sc('add-curved', 'room', [add({ storey: L0, a: [1000, 500], b: [3500, 500], bulge: 0.4, guid: GU(4) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], bulge: -2, guid: GU(5) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], bulge: 5000, guid: GU(6) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], bulge: null, guid: GU(7) })]);
await sc('add-justify', 'room', ['center', 'exterior', 'interior', 'coreExterior', 'left', 'right', 'bogus', 'layer2', ''].map((j, i) => add({ storey: L0, a: [1000, 500 + 100 * i], b: [2500, 500 + 100 * i], justification: j, guid: GU(20 + i) })));
await sc('add-joinoff-show', 'room', [add({ storey: L0, a: [1000, 500], b: [2500, 500], joinOff: { a: true, b: false }, guid: GU(30) }), add({ storey: L0, a: [1000, 600], b: [2500, 600], joinOff: { a: true, b: true }, showOn: ['plan', 'x'], showAs: 'dashed', guid: GU(31) }), add({ storey: L0, a: [1000, 700], b: [2500, 700], joinOff: { a: false, b: false }, showOn: 'all', showAs: 'zzz', guid: GU(32) }), add({ storey: L0, a: [1000, 800], b: [2500, 800], showOn: [], showAs: '', guid: GU(33) })]);
await sc('add-taper', 'room', [add({ storey: L0, a: [1000, 500], b: [3500, 500], taper: { ts: 300, te: 200 }, guid: GU(40) }), add({ storey: L0, a: [1000, 600], b: [3500, 600], taper: { ts: 200, te: 300, fix: 'right' }, justification: 'right', guid: GU(41) }), add({ storey: L0, a: [1000, 700], b: [3500, 700], taper: { ts: 250, te: 250 }, guid: GU(42) }), add({ storey: L0, a: [1000, 800], b: [3500, 800], taper: { ts: 5, te: 200 }, guid: GU(43) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], taper: { ts: 'x', te: 200 }, guid: GU(44) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], taper: { ts: 300, te: 200 }, bulge: 0.2, guid: GU(45) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], taper: { ts: 300, te: 200 }, typeKey: 'ext-2x6@220', guid: GU(46) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], taper: { ts: null, te: null }, guid: GU(47) }), add({ storey: L0, a: [1000, 900], b: [3500, 900], taper: { ts: 400 }, guid: GU(48) })]);
await sc('add-errors', 'room', [add({ storey: L0, a: [0, 0], b: [0.5, 0] }), add({ storey: L0, a: [0, 0], b: [null, 5] }), add({ storey: L0, a: [0, 0], b: [100, 5], height: null }), add({ storey: L0, a: [0, 0], b: [100, 5] }, { badStorey: 99999 }), add({ storey: L0, a: [0, 0], b: [100, 5] }, { badStorey: info.room.wallIds[0] }), add({ storey: L0, a: [0, 0], b: [100, 0], typeKey: '' , guid: GU(50)}), add({ storey: L0, a: [0, 0], b: [100, 0], typeKey: 'brick-2x4@500', guid: GU(51) })]);
await sc('add-ab', 'ab', [add({ storey: L0, a: [0, 9000], b: [3000, 9000], guid: GU(60) })]);
// ----- updateWall
await sc('upd-end-b-along', 'room', [upd(0, { b: [7000, 0] })]);
await sc('upd-end-b-along-shorter', 'room', [upd(0, { b: [5000, 0] })]);
await sc('upd-end-a-along', 'room', [upd(0, { a: [-500, 0] })]);
await sc('upd-end-a-off', 'room', [upd(0, { a: [-500, 300] })]);
await sc('upd-both', 'room', [upd(0, { a: [100, 100], b: [6100, 100] })]);
await sc('upd-both-nocarry', 'room', [upd(0, { a: [100, 100], b: [6100, 100] }, { carryJoined: false })]);
await sc('upd-partition-end', 'room', [upd(4, { a: [3000, 500] })]);
await sc('upd-partition-b', 'room', [upd(4, { b: [3000, 3000] })]);
await sc('upd-curved-end', 'room', [upd(5, { b: [4500, 100] })]);
await sc('upd-other-storey', 'room', [upd(6, { a: [4000, 500] })]);
await sc('upd-type', 'room', [upd(0, { typeKey: 'int-2x4' })]);
await sc('upd-type-twice', 'room', [upd(0, { typeKey: 'int-2x4' }), upd(1, { typeKey: 'int-2x4' }), upd(2, { typeKey: 'ext-2x6@200' })]);
await sc('upd-type-same', 'room', [upd(0, { typeKey: 'ext-2x6' }), upd(0, { typeKey: 'ext-2x6', refreshType: true })]);
await sc('upd-type-bad', 'room', [upd(0, { typeKey: 'nope' }), upd(0, { typeKey: 'ext-2x6@5' })]);
for (const j of ['exterior', 'interior', 'left', 'right', 'coreCenter', 'coreExterior', 'coreInterior', 'center', 'bogus']) await sc('upd-just-' + j, 'room', [upd(0, { justification: j }), { fn: 'takeLineFallbacks' }]);
await sc('upd-just-keep-type', 'room', [upd(0, { justification: 'exterior' }), upd(0, { typeKey: 'ext-300' }), upd(1, { justification: 'interior' }), upd(1, { typeKey: 'int-100' }), upd(2, { justification: 'left' }), upd(2, { typeKey: 'concrete-200', extSide: 'right' })]);
await sc('upd-just-keep-nocarry', 'room', [upd(0, { justification: 'right' }), upd(0, { typeKey: 'ext-300' }, { carryJoined: false }), upd(3, { justification: 'coreExterior' }), upd(3, { typeKey: 'ext-300' }, { carryJoined: false })]);
await sc('upd-just-keep-extside', 'room', [upd(0, { justification: 'exterior' }), upd(0, { extSide: 'right' }), upd(4, { justification: 'interior' }), upd(4, { extSide: 'right' }), { fn: 'takeLineFallbacks' }]);
await sc('upd-just-keep-core', 'room', [upd(0, { justification: 'coreExterior' }), upd(0, { typeKey: 'ext-2x4' }), upd(1, { justification: 'coreInterior' }), upd(1, { typeKey: 'brick-2x4' }), upd(2, { justification: 'coreCenter' }), upd(2, { typeKey: 'ext-2x6@250' })]);
await sc('upd-just-keep-curved', 'room', [upd(5, { justification: 'exterior' }), upd(5, { typeKey: 'cmu-8@300' }), upd(5, { extSide: 'right' })]);
await sc('upd-just-keep-taper', 'room', [upd(0, { justification: 'exterior' }), upd(0, { taper: { ts: 300, te: 200 } }), upd(0, { taper: null })]);
await sc('upd-just-nocarry', 'room', [upd(0, { justification: 'exterior' }, { carryJoined: false })]);
await sc('upd-just-then-type', 'room', [upd(0, { justification: 'left', typeKey: 'ext-300' })]);
await sc('upd-just-curved', 'room', [upd(5, { justification: 'exterior' })]);
await sc('upd-extside', 'room', [upd(0, { extSide: 'right' }), upd(1, { extSide: 'left' }), upd(2, { extSide: 'bogus' })]);
await sc('upd-extside-just', 'room', [upd(0, { extSide: 'right', justification: 'exterior' }), upd(2, { extSide: 'right', justification: 'exterior' }, { carryJoined: false })]);
await sc('upd-heights', 'room', [upd(0, { baseOffset: 100 }), upd(1, { topOffset: -100 }), upd(2, { height: 3000 }), upd(3, { topLevel: info.room.levels[1].guid }), upd(4, { topLevel: null }), upd(0, { height: -5 }), upd(0, { topLevel: '' })]);
await sc('upd-heights-bad', 'room', [upd(0, { baseOffset: null }), upd(0, { height: null }), upd(0, { topOffset: null }), upd(0, { bulge: null }), upd(0, { a: [1] }), upd(0, { b: [1, 2, 3] }), upd(0, { a: [1, null] }), upd(0, { a: 5 })]);
await sc('upd-bulge', 'room', [upd(0, { bulge: 0.2 }), upd(5, { bulge: 0 }), upd(1, { bulge: 5000 }), upd(2, { bulge: -0.5, a: [6000, 4000], b: [0, 4000] })]);
await sc('upd-bulge-straight-again', 'room', [upd(5, { bulge: 0 }), upd(5, { bulge: 0.3 })]);
await sc('upd-joinallowed', 'room', [upd(0, { joinAllowed: { a: false } }), upd(1, { joinAllowed: { b: true } }), upd(2, { joinAllowed: { a: false, b: false } }), upd(3, { joinAllowed: {} }), upd(3, { joinAllowed: 5 })]);
await sc('upd-show', 'room', [upd(0, { showOn: ['plan'] }), upd(1, { showOn: '' }), upd(2, { showAs: 'dashed' }), upd(3, { showAs: '' }), upd(4, { showOn: 'q', showAs: 'zz' })]);
await sc('upd-short', 'room', [upd(0, { b: [0.4, 0] }), upd(0, { a: [6000, 0] }), upd(4, { a: [3000, 3999.5] })]);
await sc('upd-unknown', 'room', [upd('nope', { b: [7000, 0] }), upd(0, {})]);
await sc('upd-empty', 'room', [upd(0, {}), upd(0, { a: [0, 0], b: [6000, 0] })]);
await sc('upd-ab', 'ab', [upd(0, { b: [5000, 0] }), upd(1, { typeKey: 'int-2x4' }), regen(0)]);
// taper
await sc('upd-taper-set', 'room', [upd(0, { taper: { ts: 300, te: 200 } }), upd(4, { taper: { ts: 120, te: 80, fix: 'right' } })]);
await sc('upd-taper-set-then', 'room', [upd(0, { taper: { ts: 300, te: 200 } }), upd(0, { taperFlip: true }), upd(0, { typeKey: 'ext-2x6' }), upd(0, { typeKey: 'ext-2x4' }), upd(0, { typeKey: 'cmu-8' }), upd(0, { taper: null })]);
await sc('upd-taper-equal', 'room', [upd(0, { taper: { ts: 250, te: 250 } }), upd(1, { taper: { ts: 200, te: 200 } }), upd(2, { taper: { ts: 1, te: 1 } })]);
await sc('upd-taper-clear-noop', 'room', [upd(0, { taper: null })]);
await sc('upd-taper-bad', 'room', [upd(0, { taper: { ts: 5, te: 200 } }), upd(0, { taper: { ts: 'x', te: 1 } }), upd(0, { taper: { ts: 300 } }), upd(5, { taper: { ts: 300, te: 200 } }), upd(0, { taper: { ts: 300, te: 200 }, bulge: 0.2 }), upd(0, { taper: { ts: 3000, te: 200 } }), upd(0, { taper: { ts: null, te: null } }), upd(0, { taper: {} })]);
await sc('upd-taper-just', 'room', [upd(0, { taper: { ts: 300, te: 200 }, justification: 'exterior' }), upd(1, { taper: { ts: 200, te: 300 }, extSide: 'right' }, { carryJoined: false })]);
await sc('upd-taper-on-tapered', 'room', [upd(0, { taper: { ts: 300, te: 200 } }), upd(0, { taper: { ts: 150, te: 250 } }), upd(0, { taper: { ts: 200, te: 200 } })]);
// pins
const pinWall = (n) => (text, i) => pin(text, i.wallIds[n]);
for (const [nm, steps] of [['move', [upd(1, { a: [6000, 100] })]], ['type', [upd(1, { typeKey: 'int-2x4' })]], ['heights', [upd(1, { baseOffset: 50 }), upd(1, { topOffset: 5 }), upd(1, { height: 2000 }), upd(1, { topLevel: info.room.levels[1].guid })]], ['same-heights', [upd(1, { baseOffset: 0, topLevel: '', height: 2438.4 })]], ['neighbour', [upd(0, { b: [6500, 0] })]], ['neighbour-square', [upd(0, { justification: 'exterior' })]]]) await sc('pin-' + nm, 'room', steps, { edit: pinWall(1) });
await sc('pin-delete', 'room', [{ fn: 'deleteWalls', walls: [1] }], { edit: pinWall(1) });
// ----- delete / regen
await sc('del-one', 'room', [{ fn: 'deleteWalls', walls: [4] }]);
await sc('del-many', 'room', [{ fn: 'deleteWalls', walls: [0, 1, 'nope', 5] }]);
await sc('del-ab', 'ab', [{ fn: 'deleteWalls', walls: [0] }]);
await sc('regen-room', 'room', [regen(0), regen(1), regen(0)]);
await sc('regen-after-move', 'room', [upd(0, { b: [7000, 0] }), regen(0), regen(0), { fn: 'readJoinRecords' }]);
await sc('regen-force', 'room', [regen(0, [0, 1]), regen(0, [0]), regen(1, [5, 6])]);
await sc('regen-all', 'room', [regen(null)]);
await sc('regen-ab', 'ab', [regen(0), regen(0, [0, 1, 2])]);
await sc('regen-ab-thicker', 'ab', [upd(0, { typeKey: 'concrete-200@300' }), regen(0), regen(0, [0]), { fn: 'storedShape', wall: 0 }]);
await sc('regen-curved', 'room', [upd(5, { bulge: -0.4 }), regen(1, [5]), { fn: 'storedShape', wall: 5 }, { fn: 'storedShape', wall: 6 }]);
await sc('regen-taper', 'room', [upd(0, { taper: { ts: 300, te: 200 } }), regen(0), { fn: 'storedShape', wall: 0 }]);
await sc('regen-attached', 'room', [{ fn: 'regenAttached' }]);
await sc('stale', 'room', [{ fn: 'staleWallStoreys' }, regen(0), { fn: 'staleWallStoreys' }, upd(0, { b: [7000, 0] }), { fn: 'staleWallStoreys' }]);
await sc('stored-shape', 'room', [{ fn: 'storedShape', wall: 0 }, { fn: 'storedShape', wall: 5 }, { fn: 'storedShape', wall: 'nope' }]);
await sc('join-style', 'room', [regen(0), { fn: 'readJoinRecords' }, { fn: 'setJoinStyleRecord', rec: 0, args: { style: 'butt', through: null } }, { fn: 'setJoinStyleRecord', rec: 1, args: { style: 'square', through: 'x' } }, { fn: 'setJoinStyleRecord', rec: 0, args: { style: 'mitre' } }, { fn: 'setJoinStyleRecord', key: 'zzz', args: {} }, { fn: 'readJoinRecords' }]);
await sc('adopted-move', 'ab', [{ fn: 'moveAdoptedOpenings', wall: 0, shift: 100 }, { fn: 'moveAdoptedOpenings', wall: 0, shift: 0 }]);
await sc('adopted-move-nofit', 'ab', [{ fn: 'moveAdoptedOpenings', wall: 0, shift: 3000 }, { fn: 'moveAdoptedOpenings', wall: 0, shift: -3000 }, { fn: 'moveAdoptedOpenings', wall: 1, shift: 5 }]);
await sc('read-walls', 'room', [{ fn: 'readWalls' }, upd(0, { justification: 'exterior', taper: { ts: 300, te: 200 } }), { fn: 'readWalls' }]);
// ----- the pure rows
const pure = [];
const T = (key, src) => { try { return clean(MW.wallType(key, src)); } catch (e) { return { threw: String(e.message) }; } };
const roomW = await (async () => { const ed = await load(info.room.text); return new ModelWriter(B.WebIFC, ed.api, ed.mid); })();
const keys = ['ext-2x6', 'ext-2x4', 'brick-2x4', 'int-2x4', 'int-2x6', 'cmu-8', 'concrete-200', 'ext-300', 'int-100', 'generic-200', 'generic-100', 'ext-2x6@200', 'ext-2x6@139.7', 'ext-2x6@300.55', 'ext-2x6@2000', 'ext-2x6@2001', 'ext-2x6@x', 'cmu-8@100', 'cmu-8@200', 'brick-2x4@150', 'nope', '', 'ext-2x6@', 'generic-100@0'];
for (const k of keys) pure.push({ kind: 'wallType', key: k, out: T(k, roomW) });
for (const [k, mm] of [['ext-2x6', 200], ['ext-2x6', 190.5], ['ext-2x6', 5], ['cmu-8', 300], ['cmu-8@250', 193.7], ['generic-200', 120.04], ['nope', 100], ['ext-2x4@300', 150], ['ext-2x6', NaN]]) pure.push({ kind: 'typeAt', key: k, mm: num(mm), out: clean(MW.typeAt(k, mm)) });
for (const k of keys) { const t = MW.wallType(k, roomW); if (t) pure.push({ kind: 'typeName', key: k, out: MW.typeName(t), thickness: MW.typeThickness(t) }); }
pure.push({ kind: 'typeThickness', out: [MW.typeThickness(null), MW.typeThickness(undefined), MW.typeThickness({}), MW.typeThickness({ layers: [{ t: 1 }, { t: 2.5 }] })] });
const asm = (layers) => ({ layers: layers.map((t, i) => ({ t, core: i === 1 })) });
const lay = [asm([10, 100, 20]), asm([10, 100, 20, 5]), { layers: [{ t: 10, core: false }, { t: 20, core: true }, { t: 30, core: true }, { t: 40, core: false }] }, { layers: [{ t: 10 }] }, { layers: [] }, null, {}];
for (const j of ['center', 'exterior', 'interior', 'left', 'right', 'coreCenter', 'coreExterior', 'coreInterior', 'layer1', 'layer2', 'layer3', 'layer9', 'layer10', 'layer12', 'layer0', 'layer', 'layers1', 'bogus', ''])
  for (const es of ['left', 'right']) for (const a of lay) pure.push({ kind: 'locationOffset', just: j, t: 140, extSide: es, assembly: a, out: clean(MW.locationOffset(j, 140, es, a)) });
for (const a of lay) pure.push({ kind: 'locationOffset-default', out: clean(MW.locationOffset('coreCenter', 100, 'left', a)) });
pure.push({ kind: 'locationOffset-noassembly', out: [clean(MW.locationOffset('coreCenter', 100, 'left')), clean(MW.locationOffset('layer1', 100, 'left')), clean(MW.locationOffset('exterior', 100, 'right'))] });
{
  const lv = [{ id: 1, guid: 'a', elevation: 0, height: 3000 }, { id: 2, guid: 'b', elevation: 3000, height: 3000 }, { id: 3, guid: 'c', elevation: 6000, height: 3000 }, { id: 4, guid: 'd', elevation: 6000.5, height: 3000 }];
  const wl = (storey, baseOffset, height, more = {}) => ({ guid: 'w', storey, baseOffset, height, a: [0, 0], b: [1000, 0], ...more });
  const walls = [wl(1, 0, 3000), wl(1, 0, 7000), wl(1, 500, 2500), wl(2, -200, 4000), wl(9, 0, 3000), wl(1, 0, 3001), wl(1, 0, 3000.5), wl(3, 0, 100), wl(1, 0, 6000), wl(1, 0, 6001)];
  for (const x of walls) { pure.push({ kind: 'wallSpan', wall: x, out: clean(MW.wallSpan(x, lv)) }); pure.push({ kind: 'wallLevelsPassed', wall: x, out: MW.wallLevelsPassed(x, lv).map((l) => l.id) }); }
  for (const lid of [1, 2, 3, 4, 9]) for (const cz of [0, 1200, 3000, 5000, -10]) pure.push({ kind: 'wallsThrough', level: lid, cut: cz, out: MW.wallsThrough(walls, lv, lid, cz).map((x) => walls.indexOf(x)) });
  for (const sid of [1, 2, 3, 4, 9]) pure.push({ kind: 'topLevelChoices', storey: sid, out: MW.topLevelChoices(lv, sid).map((l) => l.id) });
  const bw = [{ g: 1 }, { g: 2, half: { bounds: true } }, { g: 3, half: { bounds: false } }, { g: 4, half: null }];
  pure.push({ kind: 'boundingWalls', out: MW.boundingWalls(bw).map((x) => x.g) });
  pure.push({ kind: 'levels', levels: lv, walls, boundingIn: bw });
}
const isUpd = (n) => n.name.startsWith('upd-') || n.name.startsWith('pin-');
const files = { wall_write_bases_oracle: { info }, wall_write_oracle: { scenarios: scenarios.filter((n) => !isUpd(n)), pure }, wall_update_oracle: { scenarios: scenarios.filter(isUpd) } };
for (const [f, v] of Object.entries(files)) { fs.writeFileSync(path.join(out, f + '.json'), JSON.stringify(v)); console.log(f, fs.statSync(path.join(out, f + '.json')).size); }
console.log('scenarios', scenarios.length, 'pure', pure.length, 'threw', scenarios.reduce((n, s) => n + (s.op.threw ? 1 : 0), 0));
