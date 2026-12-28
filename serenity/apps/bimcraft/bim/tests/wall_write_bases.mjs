// The base models of the wall write oracle (BimCraft 0.17.0), made by the release's own tools: `ab` = the adopt fixture's two walls adopted (a
// door and a window hung on W-A), `room` = a new two-level building with four walls drawn on level 1 (one curved) and a second storey wall, as the
// Draw tool leaves them. Written to <scratch>/wall_write_bases.json for wall_write_oracle.mjs.
//   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[3]);
const { imp, load, ModelWriter, fixtures } = B;
const A = await imp('wall-adopt.js'), OPS = await imp('model-ops.js'), N = await imp('new-model.js');
const { adoptFixture, GUID } = fixtures;
const text = new TextDecoder();
const ab = await (async () => {
  const ed = await load(adoptFixture()), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  quiet(() => w.run((w) => A.adoptWallsIn(w, [GUID(1), GUID(2)], { allowNone: true })));
  return text.decode(ed.save());
})();
const room = await (async () => {
  const src = N.newBuilding({ name: 'Room', levels: N.stackLevels(3, 3000, (i) => 'Level ' + (i + 1)), fileName: 'r.ifc', now: new Date('2026-12-13T12:00:00Z') });
  const ed = await load(src);
  const w0 = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const levels = (await imp('model-levels.js')).readLevels(w0);
  const st = levels[0].guid, st2 = levels[1].guid;
  quiet(() => ed.modelChange(OPS.drawWalls({ storey: st, segs: [{ a: [0, 0], b: [6000, 0] }, { a: [6000, 0], b: [6000, 4000] }, { a: [6000, 4000], b: [0, 4000] }, { a: [0, 4000], b: [0, 0] }, { a: [3000, 0], b: [3000, 4000], typeKey: 'int-2x4' }], typeKey: 'ext-2x6' }), { label: 'walls', verb: 'draw' }));
  quiet(() => ed.modelChange(OPS.drawWalls({ storey: st2, segs: [{ a: [0, 0], b: [4000, 0], bulge: 0.3 }, { a: [4000, 0], b: [4000, 3000] }], typeKey: 'cmu-8', height: 2800 }), { label: 'walls', verb: 'draw' }));
  return text.decode(ed.save());
})();
// `open` = no closed loop anywhere (so no room is made): a chain of three walls with a T, a lone curved wall, and a short chain on level 2
const open = await (async () => {
  const src = N.newBuilding({ name: 'Open', levels: N.stackLevels(3, 3000, (i) => 'Level ' + (i + 1)), fileName: 'o.ifc', now: new Date('2026-12-13T12:00:00Z') });
  const ed = await load(src);
  const w0 = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const levels = (await imp('model-levels.js')).readLevels(w0);
  quiet(() => ed.modelChange(OPS.drawWalls({ storey: levels[0].guid, segs: [{ a: [0, 0], b: [6000, 0] }, { a: [6000, 0], b: [6000, 4000] }, { a: [6000, 4000], b: [2000, 4000] }, { a: [2000, 4000], b: [2000, 1000] }, { a: [3000, 0], b: [3000, 3000], typeKey: 'int-2x4' }], typeKey: 'ext-2x6' }), { label: 'walls', verb: 'draw' }));
  quiet(() => ed.modelChange(OPS.drawWalls({ storey: levels[1].guid, segs: [{ a: [0, 0], b: [4000, 0], bulge: 0.3 }, { a: [4000, 0], b: [4000, 3000] }], typeKey: 'cmu-8', height: 2800 }), { label: 'walls', verb: 'draw' }));
  return text.decode(ed.save());
})();
fs.writeFileSync(path.join(process.argv[2], 'wall_write_bases.json'), JSON.stringify({ ab, room, open }));
console.log('ab', ab.length, 'room', room.length, 'walls ab', (ab.match(/IFCWALL\(/g) || []).length, 'room', (room.match(/IFCWALL\(/g) || []).length);
