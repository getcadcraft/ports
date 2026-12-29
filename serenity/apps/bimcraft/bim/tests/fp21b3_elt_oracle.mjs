// Node oracle for element-types.js and quantity-method.js (BimCraft 0.17.0) on the base model tests/data/fp21b3_base.ifc:
//   node tests/fp21b3_elt_oracle.mjs <out-dir> <release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, scenario, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], B = await boot(process.argv[3]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8'), info = JSON.parse(fs.readFileSync(path.join(OUT, 'fp21b3_base_info.json'), 'utf8'));
const ET = await B.imp('element-types.js'), QM = await B.imp('quantity-method.js'), MM = await B.imp('quantities/methods.js');
const ed0 = await B.load(text), { ModelWriter } = B;
const w0 = new ModelWriter(B.WebIFC, ed0.api, ed0.mid);
const out = { pure: {}, ops: [] };
const t = (f) => { try { return clean(f()); } catch (e) { return { threw: thrown(e) }; } };
out.pure.starters = clean(ET.ELEMENT_KINDS.map((k) => [k, ET.ELEMENT_STARTERS[k].map((s) => ET.starterRecipe(k, s.key))]));
out.pure.recipes = ['floor-generic', 'roof-timber', 'ceiling-suspended', 'floor-nope', 'wall-x', ''].map((k) => [k, t(() => ET.starterRecipe(k.split('-')[0], k))]);
out.pure.totals = [{ layers: [{ t: 10 }, { t: 2.5 }] }, { layers: [] }, {}, null].map((x) => ET.typeTotal(x));
out.pure.ifc = ['floor', 'roof', 'ceiling', 'wall', 'x'].map((k) => [k, t(() => ET.typeIfc(k))]);
out.pure.elementType = [['floor', 'floor-generic'], ['floor', 'roof-timber'], ['roof', 'roof-timber'], ['wall', 'wall-x'], ['ceiling', 'ceiling-gypsum'], ['floor', 'floor-timber-joist']].map(([k, key]) => [k, key, t(() => ET.elementType(k, key, w0))]);
out.pure.elementTypes = ET.ELEMENT_KINDS.map((k) => [k, t(() => ET.elementTypes(w0, k).map((x) => x.key))]);
// ---- quantity method
const ids = MM.builtinMethods().map((m) => m.id);
out.pure.methodIds = ids;
out.pure.setting0 = t(() => { const s = QM.readMethodSetting(w0); return { id: s.id, own: s.own, missing: s.missing, name: s.method.name }; });
out.pure.rule0 = ['wall.side', 'floor', 'finish.wall', 'finish.ceiling'].map((q) => t(() => QM.ruleOf(w0, q)));
out.pure.nullW = t(() => QM.readMethodSetting(null).id);
const own = { ...clean(MM.cleanMethod(JSON.parse(JSON.stringify(MM.builtinMethods().find((m) => m.id !== 'cadcraft-default')))).method), id: 'office-x', name: 'Office X' };
const ownClean = MM.cleanMethod(own).method;
out.own = clean(ownClean);
const run = (w, s) => {
  switch (s.fn) {
    case 'ensure': return t(() => { const r = ET.ensureTypeLine(w, s.kind, s.key); return { id: r.id, set: r.set, key: r.type.key, name: r.type.name, layers: r.type.layers.length, lod: r.type.lod }; });
    case 'assign': return t(() => { const r = ET.assignType(w, s.id ?? info.floors[s.fl].id, s.kind, s.key); return { key: r.key, name: r.name }; });
    case 'release': ET.releaseType(w, info.floors[s.fl].id); return {};
    case 'write': { const o = s.own ? ownClean : null; const m = QM.writeMethodSetting(w, s.id, o); return { name: m.name }; }
    case 'read': { const r = QM.readMethodSetting(w); return { id: r.id, missing: r.missing, own: r.own ? r.own.id : null, rules: ['wall.side', 'floor', 'finish.wall', 'finish.ceiling'].map((q) => clean(QM.ruleOf(w, q))) }; }
    default: throw new Error(s.fn);
  }
};
const sc = async (name, steps) => out.ops.push(await scenario(B, name, text, steps, run));
await sc('ensure', [['floor', 'floor-generic'], ['floor', 'floor-generic'], ['roof', 'roof-timber'], ['ceiling', 'ceiling-suspended'], ['floor', 'roof-x'], ['floor', 'floor-nope'], ['wall', 'wall-x']].map(([kind, key]) => ({ fn: 'ensure', kind, key })));
await sc('assign', [{ fn: 'assign', fl: 0, kind: 'floor', key: 'floor-timber-joist' }, { fn: 'assign', fl: 0, kind: 'floor', key: 'floor-timber-joist' }, { fn: 'assign', fl: 0, kind: 'floor', key: 'floor-concrete-screed' }, { fn: 'assign', fl: 1, kind: 'floor', key: 'floor-concrete-screed' }, { fn: 'assign', fl: 1, kind: 'floor', key: 'floor-generic' }, { fn: 'assign', fl: 4, kind: 'floor', key: 'floor-timber-joist' }]);
await sc('assign.err', [{ fn: 'assign', fl: 0, kind: 'roof', key: 'floor-generic' }]);
await sc('release', [{ fn: 'assign', fl: 0, kind: 'floor', key: 'floor-generic' }, { fn: 'assign', fl: 1, kind: 'floor', key: 'floor-generic' }, { fn: 'release', fl: 0 }, { fn: 'release', fl: 1 }, { fn: 'release', fl: 2 }]);
await sc('release.typed', [{ fn: 'release', fl: 4 }]);
await sc('method', [{ fn: 'read' }, { fn: 'write', id: 'cadcraft-default' }, { fn: 'read' }, ...ids.filter((i) => i !== 'cadcraft-default').flatMap((id) => [{ fn: 'write', id }, { fn: 'read' }]), { fn: 'write', id: 'office-x', own: true }, { fn: 'read' }, { fn: 'write', id: 'cadcraft-default' }, { fn: 'read' }]);
await sc('method.err', [{ fn: 'write', id: 'nope' }]);
fs.writeFileSync(path.join(OUT, 'fp21b3_elt_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out).length, out.ops.map((o) => o.threw || 'ok').join(','));
