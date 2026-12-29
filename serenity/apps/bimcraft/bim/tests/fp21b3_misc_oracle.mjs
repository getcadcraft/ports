// Node oracle for lowerColumnsOnto / columnsOntoFootings (model-footings.js), memberUsers (sweeps-model.js) and the columns and beams half of
// scaleSizesIn (scale-extra.js), BimCraft 0.17.0, on the base model; steps run in ONE change each with the model-ops `op` replaced by "run the body here".
//   node tests/fp21b3_misc_oracle.mjs <out-dir> <scratch-dir> <release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8'), info = JSON.parse(fs.readFileSync(path.join(OUT, 'fp21b3_base_info.json'), 'utf8'));
const FT = await modWith(B, SCR, 'model-footings.js', [], true);
const SW = await modWith(B, SCR, 'sweeps-model.js', [], true);
const SX = await modWith(B, SCR, 'scale-extra.js', [], true);
const ML = await modWith(B, SCR, 'mass-link.js', ['slabThickness'], true);
const EE = await B.imp('elev-edit.js');
const COL = await B.imp('model-columns.js'), BM = await B.imp('model-beams.js');
const out = { info, ops: [] };
const C = (w) => COL.readColumns(w);
const run = (w, s) => {
  switch (s.fn) {
    case 'foot': { const c = C(w)[s.col]; const r = FT.placeFootings({ storey: info.levels[s.lv].guid, points: [s.shift ? [c.at[0] + s.shift, c.at[1]] : c.at], lowerColumns: s.lower, top: s.top, width: 1500, length: 1500 })(w); return { id: r.id, ids: r.ids, n: r.made.size }; }
    case 'pile': { const c = C(w)[s.col]; const r = FT.placePiles({ storey: info.levels[s.lv].guid, points: [c.at], top: s.top, diameter: 300 })(w); return { ids: r.ids }; }
    case 'onto': { const r = FT.columnsOntoFootings(info.levels[s.lv].guid)(w); return { id: r.id, ids: r.ids, n: r.n }; }
    case 'bases': return { bases: C(w).map((c) => c.baseOffset) };
    case 'users': return { users: SW.memberUsers(w).map((m) => ({ ...m, guid: m.guid })) };
    case 'scale': { const rep = {}; const t = [...C(w).map((c) => c.guid), ...BM.readBeams(w).map((b) => b.guid)]; SX.scaleSizesIn(w, s.all ? t : t.slice(0, s.n), s.k, rep); return { kept: rep.kept ?? 0 }; }
    case 'slabT': return { t: ML.slabThickness(w, s.key) };
    case 'kinds': { const k = EE.readKinds(w); return { beams: k.beams.map((b) => [b.guid, b.width, b.depth]), columns: k.columns.map((c) => [c.guid, c.width, c.depth]), stairs: k.stairs.map((x) => x.guid) }; }
    case 'beams': return { b: BM.readBeams(w).map((b) => [b.width, b.depth, b.endRise, b.blockouts]) };
    default: throw new Error('step ' + s.fn);
  }
};
const sc = async (name, steps) => { out.ops.push(await scenario(B, name, text, steps, run)); };
await sc('place lower', [{ fn: 'bases' }, { fn: 'foot', lv: 0, col: 0, lower: true, top: -600 }, { fn: 'bases' }]);
await sc('place no lower', [{ fn: 'foot', lv: 0, col: 0, lower: false, top: -600 }, { fn: 'bases' }]);
await sc('place lower near', [{ fn: 'foot', lv: 0, col: 1, lower: true, top: -300, shift: 600 }, { fn: 'foot', lv: 0, col: 1, lower: true, top: -300, shift: 900 }, { fn: 'bases' }]);
await sc('onto', [{ fn: 'foot', lv: 0, col: 0, lower: false, top: -450 }, { fn: 'foot', lv: 0, col: 2, lower: false, top: -450 }, { fn: 'onto', lv: 0 }, { fn: 'bases' }, { fn: 'onto', lv: 0 }]);
await sc('onto none', [{ fn: 'onto', lv: 0 }]); await sc('onto none lv1', [{ fn: 'onto', lv: 1 }]);
await sc('onto pile', [{ fn: 'pile', lv: 0, col: 0, top: -700 }, { fn: 'onto', lv: 0 }, { fn: 'bases' }]);
await sc('onto nolevel', [{ fn: 'onto', lv: 5 }].map((s) => ({ ...s, lv: 0 })));
await sc('users', [{ fn: 'users' }]);
await sc('scale all', [{ fn: 'scale', all: true, k: 1.5 }, { fn: 'bases' }, { fn: 'beams' }]);
await sc('scale some', [{ fn: 'scale', n: 3, k: 0.5 }, { fn: 'beams' }]);
await sc('scale one', [{ fn: 'scale', n: 0, k: 2 }, { fn: 'scale', n: 0, k: 1 }]);
for (const key of [null, '', 'floor-timber-joist', 'floor-generic', 'floor-concrete-screed', 'nope']) await sc('slabThickness ' + key, [{ fn: 'slabT', key }]);
await sc('kinds', [{ fn: 'kinds' }]);
fs.writeFileSync(path.join(OUT, 'fp21b3_misc_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out).length, out.ops.filter((o) => o.threw).length, 'threw of', out.ops.length);
