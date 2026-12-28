// The Node oracle for the writing part of wall-adopt.js 0.17 (BimCraft 0.17.0): adoptWallsIn (writeWall, writeType, syncJoins on the level) and
// adoptedThickness (thicker + saveWallAssembly), on the files of data/wall_adopt_more_oracle.json (whole or as edits). Each scenario is ONE change on
// a copy of the file: what it returned or threw, the ids it made and every line that changed. adoptedThickness is run as its inner steps (the body of
// saveWallAssembly without the follow-ups op() runs after it: not ported), as wall_ops_oracle.mjs does.
//   node tests/wall_adopt_more_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>   (the files)
//   node tests/wall_adopt_run_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, apply } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter, fixtures } = B;
const { GUID } = fixtures;
const A = await imp('wall-adopt.js'), MW = await imp('model-walls.js'), WA = await imp('wall-assemblies.js'), PM = await imp('project-materials.js'), OPN = await imp('model-openings.js');
const { val } = await imp('ifc-util.js'), OPS = await imp('model-ops.js');
for (const [name, file] of [['_ops17.mjs', 'model-ops.js'], ['_adopt_priv17.mjs', 'wall-adopt.js']]) {
  const exp = name === '_ops17.mjs' ? '\nexport { settle, afterOpenings, rejoinAssemblyCorners };\n' : '\nexport { writeType, typePlan, joinCheck, thicker };\n';
  const src = fs.readFileSync(path.join(B.APP, file), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + exp;
  fs.writeFileSync(path.join(process.argv[3], name), src);
}
const O = await import(pathToFileURL(path.resolve(process.argv[3], '_ops17.mjs')).href);
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_adopt_priv17.mjs')).href);
const data = JSON.parse(fs.readFileSync(path.join(process.argv[2], 'wall_adopt_more_oracle.json'), 'utf8'));
const texts = {};
for (const [k, v] of Object.entries(data.texts)) if (typeof v === 'string') texts[k] = v;
for (const [k, v] of Object.entries(data.texts)) if (typeof v === 'object') texts[k] = apply(texts[v.from], v.edits);
const scenarios = [];
const sc = async (name, text, steps) => {
  const o = await B.runOp(name, texts[text], (w) => {
    const results = [];
    for (const s of steps) {
      try {
        if (s.fn === 'adopt') { const r = A.adoptWallsIn(w, s.guids.map((g) => (typeof g === 'number' ? GUID(g) : g)), { allowNone: !!s.allowNone }); results.push({ ok: { id: r.id ?? null, ids: r.ids, converted: r.converted, refused: r.refused.map((x) => ({ guid: x.guid, name: x.name, reason: x.reason })) } }); }
        else if (s.fn === 'thick') {
          const guid = GUID(s.wall), recipe = P.thicker(w, guid, s.mm), r = recipe;
          const recipeV = WA.validateAssembly(r); WA.assertAssembliesEditable(w); PM.readMaterials(w);
          const before = MW.readWalls(w), openings = OPN.readOpenings(w, null, before), typeGuid = val(w.guid());
          const result = WA.writeAssembly(w, recipeV, typeGuid);
          const affected = before.filter((x) => x.typeKey === recipeV.key || [guid].includes(x.guid));
          for (const wall of affected) MW.updateWall(w, wall.guid, { typeKey: recipeV.key, refreshType: true }, { carryJoined: false, previousType: wall.assembly });
          const guids = O.rejoinAssemblyCorners(w, before, affected.map((x) => x.guid));
          OPS.afterWallMove(w, before, openings, guids, true);
          O.settle(w, affected.map((x) => x.storey));
          results.push({ ok: { id: affected[0]?.id ?? null, ids: affected.map((x) => x.id), typeId: result.id, key: recipeV.key } });
        }
      } catch (e) { results.push({ threw: String(e.message) }); }
    }
    return { results };
  });
  scenarios.push({ name, text, steps, op: o });
};
const names = ['base', 'butt', 'tops', 'baseTypeless', 'baseNeg', 'baseAnonExt', 'baseSharedPl', 'topsTypePset', 'topsTypeless'];
for (const n of names) {
  await sc('adopt-ab-' + n, n, [{ fn: 'adopt', guids: [1, 2], allowNone: true }]);
  await sc('adopt-a-' + n, n, [{ fn: 'adopt', guids: [1], allowNone: true }]);
}
await sc('adopt-tops-all', 'tops', [{ fn: 'adopt', guids: [21, 22, 23, 24, 25], allowNone: true }]);
await sc('adopt-tops-g', 'tops', [{ fn: 'adopt', guids: [21, 22, 23], allowNone: true }]);
await sc('adopt-tops-st', 'tops', [{ fn: 'adopt', guids: [24, 25], allowNone: true }]);
await sc('adopt-none', 'base', [{ fn: 'adopt', guids: [], allowNone: false }, { fn: 'adopt', guids: ['nope'], allowNone: true }]);
await sc('adopt-twice', 'base', [{ fn: 'adopt', guids: [1, 2] }, { fn: 'adopt', guids: [1, 2], allowNone: true }]);
await sc('adopt-thin', 'baseABthin', [{ fn: 'adopt', guids: [1, 2], allowNone: true }]);
await sc('thick-ab', 'baseAB', [{ fn: 'thick', wall: 1, mm: 250 }]);
await sc('thick-bad', 'baseAB', [{ fn: 'thick', wall: 1, mm: 5 }, { fn: 'thick', wall: 1, mm: 9000 }, { fn: 'thick', wall: 99, mm: 250 }]);
await sc('thick-twice', 'baseAB', [{ fn: 'thick', wall: 1, mm: 250 }, { fn: 'thick', wall: 1, mm: 250 }, { fn: 'thick', wall: 2, mm: 261.5 }]);
const out = process.argv[2];
fs.writeFileSync(path.join(out, 'wall_adopt_run_oracle.json'), JSON.stringify({ scenarios }));
console.log('bytes', fs.statSync(path.join(out, 'wall_adopt_run_oracle.json')).size, 'scenarios', scenarios.length, 'threw', scenarios.filter((n) => n.op.threw).map((n) => n.name + ':' + n.op.threw).join(' | '));
