// Node oracle for readFootings and readPiles of model-footings.js (BimCraft 0.17.0) on footings written into a building text; writes
// Note: JavaScript readPiles/readFootings throw a TypeError for a footing or pile that is in no level (planAt reads the level of undefined); the Rust reader gives (0, 0) there, and this oracle keeps every element in a level.
// data/fp19b1_i_oracle.json and data/fp19b1_i_base.ifc (the text the Rust test reads).
//   node tests/fp19b1_i_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, extendModel } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const base0 = fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8');
const text = extendModel(base0, ({ E, pset, guid, q }) => {
  const T = (v) => `'${v}'`;
  const place = (x, y) => { const pt = E(`IFCCARTESIANPOINT((${x}.,${y}.,0.))`); const ax = E(`IFCAXIS2PLACEMENT3D(#${pt},$,$)`); return E(`IFCLOCALPLACEMENT(#25,#${ax})`); };
  const foot = (name, x, y, kind, props, ref) => {
    const f = E(`IFCFOOTING('${guid()}',#5,${q(name)},$,$,#${place(x, y)},$,$,.PAD_FOOTING.)`);
    pset(f, 'CadCraft_Footing', [['Kind', 'IFCLABEL', T(kind)], ...props]);
    if (ref) pset(f, 'Pset_FootingCommon', [['Reference', 'IFCIDENTIFIER', T(ref)]]);
    return f;
  };
  const R = (n, v) => [n, 'IFCLENGTHMEASURE', v];
  const fa = foot('Pad', 1000, 2000, 'pad', [R('Width', '1200.'), R('Length', '1500.'), R('Thickness', '400.'), ['Angle', 'IFCREAL', '30.'], R('Top', '-300.'), ['PileKind', 'IFCLABEL', T('driven')]], 'Pad footing 1200');
  const fb = foot('Cap', 5000, 2000, 'pilecap', [R('Width', '2400.'), R('Length', '2400.'), R('Thickness', '700.'), ['Piles', 'IFCINTEGER', '4'], R('PileDiameter', '450.'), R('PileLength', '9000.'), R('PileSpacing', '1350.'), R('Top', '-300.')], '');
  const fc = foot('Strip 1', 0, 0, 'strip', [R('AX', '0.'), R('AY', '0.'), R('BX', '6000.'), R('BY', '0.'), R('Width', '600.'), R('Thickness', '300.'), R('Top', '-600.')], 'Strip footing 600');
  const fd = foot('Strip 2', 0, 0, 'strip', [R('AX', '6000.'), R('AY', '0.'), R('BX', '6000.'), R('BY', '4000.'), R('Width', '600.'), R('Thickness', '300.'), R('Top', '-600.')], '');
  const fe = foot('Junk', 100, 100, 'weird', [R('Width', '-5.'), ['Piles', 'IFCINTEGER', '2'], ['PileKind', 'IFCLABEL', T('x')]], '');
  E(`IFCFOOTING('${guid()}',#5,'No set',$,$,#${place(0, 0)},$,$,.PAD_FOOTING.)`);
  const pile = (x, y, props, ref) => { const p = E(`IFCPILE('${guid()}',#5,'Pile',$,$,#${place(x, y)},$,$,.BORED.,.CAST_IN_PLACE.)`); pset(p, 'CadCraft_Pile', props); if (ref) pset(p, 'Pset_PileCommon', [['Reference', 'IFCIDENTIFIER', T(ref)]]); return p; };
  const p1 = pile(4300, 1300, [R('Diameter', '450.'), R('Length', '9000.'), R('Top', '-700.'), ['Kind', 'IFCLABEL', T('driven')], ['Cap', 'IFCLABEL', T('abc')], ['Index', 'IFCINTEGER', '2']], 'Driven pile D450');
  const p2 = pile(0, 0, [R('Diameter', '300.')], '');
  E(`IFCRELCONTAINEDINSPATIALSTRUCTURE('${guid()}',#5,$,$,(#${fa},#${fb},#${fc},#${fd},#${fe},#${p1},#${p2}),#26)`);
});
fs.writeFileSync(path.join(OUT, 'fp19b1_i_base.ifc'), text);
const s = await session(REL, text);
const F = await (async () => { await s.imp('res-foundation.js'); return s.imp('model-footings.js'); })();
const ML = await s.imp('model-levels.js');
const out = {};
s.writer().run((w) => {
  const st = ML.readLevels(w)[0].id;
  const strip = (r) => r.map(({ id, ...x }) => ({ ...x, storey: x.storey === undefined ? null : String(x.storey) }));
  out.footings = clean(strip(F.readFootings(w)));
  out.footingsStorey = clean(strip(F.readFootings(w, st)));
  out.footingsNone = clean(strip(F.readFootings(w, 999999)));
  out.piles = clean(strip(F.readPiles(w)));
  out.pilesStorey = clean(strip(F.readPiles(w, st)));
  out.storey = String(st);
  return null;
});
fs.writeFileSync(path.join(OUT, 'fp19b1_i_oracle.json'), JSON.stringify(out));
console.log('footings', out.footings.length, 'piles', out.piles.length);
