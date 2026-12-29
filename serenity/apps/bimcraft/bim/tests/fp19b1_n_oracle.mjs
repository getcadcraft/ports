// Node oracle for the writing half of model-footings.js (BimCraft 0.17.0): placeFootings, placeStrips, placePiles, changeFooting, changePile,
// removeFootings, removePiles, run through the real `op` on data/fp19f4_ops_base.ifc; footings, piles, their types, materials, sets and
// quantities read back after every step. Footings and piles are named in the steps by their place in the list read, not by GlobalId.
//   node tests/fp19b1_n_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const s = await session(REL, fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8'));
await s.imp('res-foundation.js');
const F = await s.imp('model-footings.js'), ML = await s.imp('model-levels.js'), OPS = await s.imp('model-ops.js'), U = await s.imp('ifc-util.js'), J = await s.imp('joins-model.js');
let lv; s.writer().run((w) => { lv = ML.readLevels(w)[0]; return null; });
const val = U.val;
const state = () => {
  const o = {};
  s.writer().run((w) => {
    const strip = (r) => r.map(({ id, guid, storey, ...x }) => x);
    o.footings = clean(strip(F.readFootings(w))); o.piles = clean(strip(F.readPiles(w)));
    const extra = (cls) => U.ids(w.api, w.mid, cls).map((id) => {
      const l = w.api.GetLine(w.mid, id, false), q = [];
      for (const [, set] of [[0, 'Qto_FootingBaseQuantities'], [0, 'Qto_PileBaseQuantities']]) { const d = w.defNamed(id, set); for (const h of d?.line.Quantities || []) { const x = w.api.GetLine(w.mid, h.value, false); q.push([val(x.Name), Number(val(x.VolumeValue ?? x.AreaValue ?? x.LengthValue))]); } }
      const sets = {}; for (const n of ['Pset_FootingCommon', 'Pset_PileCommon']) { const p = w.readPset(id, n); if (p) sets[n] = p; }
      return { name: val(l.Name), predefined: val(l.PredefinedType), cons: l.ConstructionType ? val(l.ConstructionType) : null, material: J.materialKey(w, id), q, sets, placed: !!l.ObjectPlacement };
    });
    o.footingLines = clean(extra('IFCFOOTING')); o.pileLines = clean(extra('IFCPILE'));
    o.types = clean([...U.ids(w.api, w.mid, 'IFCFOOTINGTYPE'), ...U.ids(w.api, w.mid, 'IFCPILETYPE')].map((id) => val(w.api.GetLine(w.mid, id, false).Name)));
    const typed = {}; for (const rid of U.ids(w.api, w.mid, 'IFCRELDEFINESBYTYPE')) { const r = w.api.GetLine(w.mid, rid, false); const t = val(w.api.GetLine(w.mid, r.RelatingType.value, false).Name); typed[t] = (typed[t] || 0) + r.RelatedObjects.length; }
    o.typed = clean(typed);
    o.materials = clean(U.ids(w.api, w.mid, 'IFCMATERIAL').map((id) => val(w.api.GetLine(w.mid, id, false).Name)));
    const solids = U.ids(w.api, w.mid, 'IFCEXTRUDEDAREASOLID').map((id) => Number(val(w.api.GetLine(w.mid, id, false).Depth)));
    o.solids = clean(solids);
    return null;
  });
  return o;
};
const steps = [];
const list = (kind) => { let r; s.writer().run((w) => { r = (kind === 'pile' ? F.readPiles(w) : F.readFootings(w)).map((x) => x.guid); return null; }); return r; };
const step = (fn, args, make) => { const r = attempt(() => make(...args)(s.ctx)); const o = r.out; if (o) { delete o.id; delete o.ids; delete o.made; } steps.push({ fn, args: clean(args), ...r, state: state() }); return r; };
const idx = (kind, ix) => ix.map((i) => list(kind)[i]);
const S = lv.guid;
step('placeFootings', [{ storey: S, points: [[1000, 1000], [5000, 1000]], width: 1500, length: 1200 }], (a) => F.placeFootings(a));
step('placeFootings', [{ storey: S, points: [[1000, 4000]], kind: 'pilecap', piles: 4, width: 2400, length: 2400, thickness: 700, angle: 30, pileKind: 'driven' }], (a) => F.placeFootings(a));
step('placeFootings', [{ storey: S, points: [[5000, 4000]], kind: 'pilecap', piles: 7, width: 2400, length: 2400 }], (a) => F.placeFootings(a));
step('placeFootings', [{ storey: S, points: [[0, 0]], width: 50 }], (a) => F.placeFootings(a));
step('placeFootings', [{ storey: 'nope', points: [[0, 0]] }], (a) => F.placeFootings(a));
step('placeStrips', [{ storey: S, segs: [{ a: [0, 0], b: [6000, 0] }, { a: [6000, 0], b: [6000, 4000] }, { a: [3000, 0], b: [3000, 2500] }] }], (a) => F.placeStrips(a));
step('placeStrips', [{ storey: S, segs: [{ a: [0, 0], b: [100, 0] }] }], (a) => F.placeStrips(a));
step('placeStrips', [{ storey: S, segs: [{ a: [0, 8000], b: [0, 12000] }], width: 400, thickness: 250, top: -500 }], (a) => F.placeStrips(a));
step('placePiles', [{ storey: S, points: [[8000, 0], [9000, 0]], diameter: 600, length: 12000, kind: 'driven' }], (a) => F.placePiles(a));
step('placePiles', [{ storey: S, points: [[8000, 1000]], diameter: 10 }], (a) => F.placePiles(a));
// changes: by place in the lists read
const byIdx = (fn, kind, i, ch, make) => { const g = list(kind)[i]; const r = attempt(() => make(g, ch)(s.ctx)); const o = r.out; if (o) { delete o.id; delete o.ids; } steps.push({ fn, args: [i, clean(ch)], ...r, state: state() }); };
byIdx('changeFooting', 'footing', 0, { width: 2000, thickness: 500, top: -400 }, F.changeFooting);
byIdx('changeFooting', 'footing', 0, { kind: 'pilecap', piles: 2 }, F.changeFooting);
byIdx('changeFooting', 'footing', 1, { piles: 2 }, F.changeFooting);
byIdx('changeFooting', 'footing', 1, { piles: 6, pileDia: 300 }, F.changeFooting);
byIdx('changeFooting', 'footing', 2, { piles: 0 }, F.changeFooting);
byIdx('changeFooting', 'footing', 3, { width: 10 }, F.changeFooting);
byIdx('changeFooting', 'footing', 4, { b: [6000, 1000] }, F.changeFooting);
byIdx('changeFooting', 'footing', 5, { width: 800 }, F.changeFooting);
byIdx('changeFooting', 'footing', 9, { width: 800 }, F.changeFooting);
{ const r = attempt(() => F.changeFooting('nothere', {})(s.ctx)); steps.push({ fn: 'changeFooting', args: ['none', {}], ...r, state: state() }); }
byIdx('changePile', 'pile', 0, { diameter: 750, top: -200 }, F.changePile);
byIdx('changePile', 'pile', 0, { length: 100 }, F.changePile);
{ const r = attempt(() => F.changePile('nothere', {})(s.ctx)); steps.push({ fn: 'changePile', args: ['none', {}], ...r, state: state() }); }
const rem = (fn, kind, ixs, make) => { const gs = ixs.map((i) => list(kind)[i]); const r = attempt(() => make(gs)(s.ctx)); const o = r.out; if (o) { delete o.id; delete o.ids; } steps.push({ fn, args: [ixs], ...r, state: state() }); };
rem('removePiles', 'pile', [0], F.removePiles);
rem('removeFootings', 'footing', [1], F.removeFootings);
rem('removeFootings', 'footing', [3, 4], F.removeFootings);
rem('removeFootings', 'footing', [], F.removeFootings);
fs.writeFileSync(path.join(OUT, 'fp19b1_n_oracle.json'), JSON.stringify({ steps }));
console.log('steps', steps.length, steps.map((x, i) => i + ':' + (x.throws || 'ok')).join(' '));
