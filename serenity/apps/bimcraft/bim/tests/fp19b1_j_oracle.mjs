// Node oracle for materialKey, frameOfElement, anyJoin, hasCutters, takeQuantities and restoreQuantities of joins-model.js (BimCraft 0.17.0):
// the private ones are run from their own source lines (the same text, evaluated here). Writes data/fp19b1_j_oracle.json and
// data/fp19b1_j_base.ifc.   node tests/fp19b1_j_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt, extendModel } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const base0 = fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8');
const T = (v) => `'${v}'`;
const text = extendModel(base0, ({ E, pset, guid, q }) => {
  const place = (x, y) => { const pt = E(`IFCCARTESIANPOINT((${x}.,${y}.,0.))`); const ax = E(`IFCAXIS2PLACEMENT3D(#${pt},$,$)`); return E(`IFCLOCALPLACEMENT(#25,#${ax})`); };
  const mat = (n) => E(`IFCMATERIAL(${q(n)},$,$)`);
  const layers = (names) => { const ls = names.map((n) => E(`IFCMATERIALLAYER(#${mat(n)},100.,$,$,$,$,$)`)); return E(`IFCMATERIALLAYERSET((${ls.map((l) => '#' + l).join(',')}),'Set',$)`); };
  const assoc = (el, def) => E(`IFCRELASSOCIATESMATERIAL('${guid()}',#5,$,$,(#${el}),#${def})`);
  const wall = (name, x) => E(`IFCWALL('${guid()}',#5,${q(name)},$,$,#${place(x, 0)},$,$,$)`);
  const qto = (el, name, vol, area, areaName) => {
    const a = [E(`IFCQUANTITYVOLUME('NetVolume',$,$,${vol}.,$)`)];
    if (areaName) a.push(E(`IFCQUANTITYAREA('${areaName}',$,$,${area}.,$)`));
    const s = E(`IFCELEMENTQUANTITY('${guid()}',#5,'${name}',$,$,(${a.map((i) => '#' + i).join(',')}))`);
    E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#5,$,$,(#${el}),#${s})`);
  };
  const w1 = wall('One material', 0); assoc(w1, E(`IFCMATERIALLAYERSETUSAGE(#${layers(['Brick', ' BRICK '])},.AXIS2.,.POSITIVE.,0.,$)`));
  const w2 = wall('Two materials', 1000); assoc(w2, layers(['Brick', 'Plaster']));
  const w3 = wall('Plain material', 2000); assoc(w3, mat('Concrete'));
  const w4 = wall('Typed', 3000); const tp = E(`IFCWALLTYPE('${guid()}',#5,'T',$,$,$,$,$,$,.STANDARD.)`); E(`IFCRELDEFINESBYTYPE('${guid()}',#5,$,$,(#${w4}),#${tp})`); assoc(tp, mat('Timber'));
  wall('No material', 4000);
  const w6 = wall('Qty wall', 5000); pset(w6, 'CadCraft_CutPriority', [['Priority', 'IFCINTEGER', '700']]); qto(w6, 'Qto_WallBaseQuantities', 10, 8, 'NetSideArea');
  const w7 = wall('Qty wall 2', 6000); qto(w7, 'Qto_WallBaseQuantities', 4, 3, 'NetSideArea');
  const w8 = wall('Qty wall no area', 7000); qto(w8, 'Qto_WallBaseQuantities', 4, 0, null);
  const w9 = wall('Qty wall touched', 8000); qto(w9, 'Qto_WallBaseQuantities', 6, 5, 'NetSideArea');
  const sl = E(`IFCSLAB('${guid()}',#5,'Slab',$,$,#${place(9000, 0)},$,$,.FLOOR.)`); pset(sl, 'CadCraft_CutPriority', [['Priority', 'IFCINTEGER', '100']]); qto(sl, 'Qto_SlabBaseQuantities', 20, 9, 'NetArea');
  const col = E(`IFCCOLUMN('${guid()}',#5,'Column',$,$,#${place(9500, 0)},$,$,$)`); qto(col, 'Qto_ColumnBaseQuantities', 2, 0, null);
});
fs.writeFileSync(path.join(OUT, 'fp19b1_j_base.ifc'), text);
const s = await session(REL, text);
const J = await s.imp('joins-model.js'), U = await s.imp('ifc-util.js'), { round } = await s.imp('model-write.js');
const src = fs.readFileSync(path.join(REL, 'app', 'joins-model.js'), 'utf8');
const part = src.slice(src.indexOf('const quantity = (w, id, set, name)'), src.indexOf('// ----------------------------------------------------------------------------------------------------------------', src.indexOf('function takeQuantities')));
const { val } = U;
const lines = src.split('\n').slice(37, 41).join('\n');
const grab = (name) => { const i = src.indexOf('function ' + name + '('); const a = src.lastIndexOf('\nconst ' + name, src.length); let d = 0; for (let k = src.indexOf('{', i); k < src.length; k++) { if (src[k] === '{') d++; if (src[k] === '}' && --d === 0) return src.slice(i, k + 1); } return ''; };
const anyJoinSrc = src.slice(src.indexOf('const anyJoin = '), src.indexOf('/** Before a step is followed'));
const P = new Function('ids', 'val', 'round', 'JOIN_PSET', 'JOIN_DEDUCT_PSET', 'QTOS', 'AREA_OF', lines + '\n' + part + '\n' + grab('frameOfElement') + '\n' + anyJoinSrc + '\nreturn { quantity, restoreQuantities, takeQuantities, frameOfElement, anyJoin, hasCutters };')(U.ids, val, round, J.JOIN_PSET, J.JOIN_DEDUCT_PSET, { wall: 'Qto_WallBaseQuantities', floor: 'Qto_SlabBaseQuantities', column: 'Qto_ColumnBaseQuantities', beam: 'Qto_BeamBaseQuantities' }, { wall: 'NetSideArea', floor: 'NetArea' });
const out = { material: [], frame: [], steps: [], flags: [] };
const names = (w, cls) => U.ids(w.api, w.mid, cls).map((id) => ({ id, name: val(w.api.GetLine(w.mid, id, false).Name), guid: val(w.api.GetLine(w.mid, id, false).GlobalId) }));
const kindOf = { 'Qty wall': 'wall', 'Qty wall 2': 'wall', 'Qty wall no area': 'wall', 'Qty wall touched': 'wall', Slab: 'floor', Column: 'column' };
s.writer().run((w) => {
  const walls = names(w, 'IFCWALL');
  for (const e of walls) { out.material.push([e.name, J.materialKey(w, e.id)]); out.frame.push([e.name, clean(P.frameOfElement(w, e.id))]); }
  out.flags.push({ anyJoin: P.anyJoin(w), hasCutters: P.hasCutters(w) });
  return null;
});
// quantities: take, restore, take again, restore on elements of every kind
const els = (w) => [...names(w, 'IFCWALL'), ...names(w, 'IFCSLAB'), ...names(w, 'IFCCOLUMN')].filter((e) => kindOf[e.name]).map((e) => ({ ...e, kind: kindOf[e.name] }));
const state = (w) => els(w).map((e) => ({ name: e.name, vol: P.quantity(w, e.id, { wall: 'Qto_WallBaseQuantities', floor: 'Qto_SlabBaseQuantities', column: 'Qto_ColumnBaseQuantities' }[e.kind], 'NetVolume'),
  area: e.kind === 'column' ? null : P.quantity(w, e.id, { wall: 'Qto_WallBaseQuantities', floor: 'Qto_SlabBaseQuantities' }[e.kind], e.kind === 'wall' ? 'NetSideArea' : 'NetArea'), deduct: clean(w.readPset(e.id, 'CadCraft_JoinDeduct')) }));
const run = (label, f) => { let st; const r = attempt(() => { s.writer().run((w) => { f(w); st = state(w); return {}; }); return null; }); out.steps.push({ label, ...r, state: st ?? null }); };
run('take wall', (w) => { const e = els(w); P.takeQuantities(w, e.find((x) => x.name === 'Qty wall'), 2.5, 3); });
run('take wall no area asked', (w) => { const e = els(w); P.takeQuantities(w, e.find((x) => x.name === 'Qty wall 2'), 1, 0); });
run('take wall without area quantity', (w) => { const e = els(w); P.takeQuantities(w, e.find((x) => x.name === 'Qty wall no area'), 1, 2); });
run('take floor beyond its volume', (w) => { const e = els(w); P.takeQuantities(w, e.find((x) => x.name === 'Slab'), 99, 99); });
run('take column', (w) => { const e = els(w); P.takeQuantities(w, e.find((x) => x.name === 'Column'), 0.5, 1); });
run('take element with no set', (w) => { const e = els(w); P.takeQuantities(w, { ...e[0], id: names(w, 'IFCWALL').find((x) => x.name === 'No material').id }, 1, 1); });
run('restore all', (w) => { P.restoreQuantities(w, els(w)); });
run('take wall again', (w) => { const e = els(w); P.takeQuantities(w, e.find((x) => x.name === 'Qty wall'), 1, 1); });
run('someone rewrote the volume, then restore', (w) => { const e = els(w).find((x) => x.name === 'Qty wall'); w.upsertQto(e.id, 'Qto_WallBaseQuantities', [['NetVolume', 'volume', 7e9]]); P.restoreQuantities(w, els(w)); });
s.writer().run((w) => {
  const all = els(w); out.winners = [];
  for (const x of all) for (const y of all) out.winners.push([x.name, y.name, J.defaultWinner(w, x, y).name]);
  return null;
});
fs.writeFileSync(path.join(OUT, 'fp19b1_j_oracle.json'), JSON.stringify(clean(out)));
console.log('steps', out.steps.length, out.steps.map((x) => x.throws || 'ok').join(' '));
