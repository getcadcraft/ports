// Node oracle for scaleSizesIn with walls (scale-extra.js, BimCraft 0.17.0): walls take a type k times as thick (made once), a tapered wall keeps both
// thicknesses scaled; on the base model (tests/data/fp21b3_base.ifc); steps run in ONE change each with the model-ops `op` replaced by "run the body here".
//   node tests/fp21b5_scale_walls_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder> > tests/data/fp21b5_scale_walls_oracle.json
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8');
const SX = await modWith(B, SCR, 'scale-extra.js', [], true);
const MW = await modWith(B, SCR, 'model-walls.js', [], true);
const COL = await B.imp('model-columns.js'), BM = await B.imp('model-beams.js');
const out = { ops: [] };
const run = (w, s) => {
  const walls = MW.readWalls(w);
  switch (s.fn) {
    case 'taper': { const r = MW.updateWall(w, walls[s.wall].guid, { taper: { ts: s.ts, te: s.te, fix: s.fix } }, { carryJoined: false }); return { n: r?.length ?? null }; }
    case 'type': { MW.updateWall(w, walls[s.wall].guid, { typeKey: s.key }, { carryJoined: false }); return {}; }
    case 'scale': {
      const rep = {}, g = [...walls.map((x) => x.guid), ...COL.readColumns(w).map((c) => c.guid), ...BM.readBeams(w).map((b) => b.guid)];
      const t = s.only ? s.only.map((i) => walls[i].guid) : g;
      SX.scaleSizesIn(w, t, s.k, rep); return { kept: rep.kept ?? 0 };
    }
    case 'walls': return { walls: walls.map((x) => ({ guid: x.guid, typeKey: x.typeKey, t: x.t, ts: x.ts ?? null, te: x.te ?? null, fix: x.fix ?? null, height: x.height })) };
    default: throw new Error(s.fn);
  }
};
const sc = async (name, steps) => out.ops.push(await scenario(B, name, text, steps, run));
await sc('scale all', [{ fn: 'scale', k: 1.5 }, { fn: 'walls' }]);
await sc('scale half', [{ fn: 'scale', k: 0.5 }, { fn: 'walls' }]);
await sc('scale two walls twice', [{ fn: 'scale', k: 2, only: [0, 1] }, { fn: 'scale', k: 2, only: [2, 3] }, { fn: 'walls' }]);
await sc('scale 1.0004', [{ fn: 'scale', k: 1.0004 }, { fn: 'walls' }]);
await sc('scale 1.25 only 0', [{ fn: 'scale', k: 1.25, only: [0] }, { fn: 'walls' }]);
await sc('tapered', [{ fn: 'taper', wall: 0, ts: 120, te: 200, fix: 'interior' }, { fn: 'walls' }, { fn: 'scale', k: 2, only: [0, 1] }, { fn: 'walls' }]);
await sc('tapered then type', [{ fn: 'taper', wall: 1, ts: 100, te: 160 }, { fn: 'type', wall: 2, key: 'int-2x4' }, { fn: 'scale', k: 0.75 }, { fn: 'walls' }]);
await sc('scale 3 then 3', [{ fn: 'scale', k: 3, only: [0] }, { fn: 'scale', k: 3, only: [1] }, { fn: 'scale', k: 3, only: [2] }, { fn: 'walls' }]);
process.stdout.write(JSON.stringify(out));
