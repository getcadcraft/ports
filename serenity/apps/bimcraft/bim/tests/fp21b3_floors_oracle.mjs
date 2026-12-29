// Node oracle for model-floors.js (BimCraft 0.17.0), the half that writes: pure helpers, the reader, and writer steps on the base model
// (tests/data/fp21b3_base.ifc) run in ONE change each, with the model-ops `op` replaced by "run the body in this writer".
//   node tests/fp21b3_floors_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8'), info = JSON.parse(fs.readFileSync(path.join(OUT, 'fp21b3_base_info.json'), 'utf8'));
const FL = await modWith(B, SCR, 'model-floors.js', ['cutSpan', 'groundTop'], true);
const out = { info, pure: {}, read: null, ops: [] };
const ed0 = await B.load(text);
const w0 = new B.ModelWriter(B.WebIFC, ed0.api, ed0.mid);
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
// ---- pure
const gr = (x, y) => (x < 3000 ? 100 + x * 0.1 + y * 0.05 : null);
out.pure.samples = [sq(0, 0, 6000, 4000), sq(0, 0, 100, 100), sq(0, 0, 60000, 40000), [[0, 0], [3000, 0], [0, 3000]]].map((p) => clean(FL.groundSamples(p)));
out.pure.under = [];
for (const p of [sq(0, 0, 2000, 1000), sq(0, 0, 6000, 4000), sq(5000, 0, 1000, 1000), [[0, 0], [3000, 0], [0, 3000]]]) for (const m of ['high', 'low', 'mid', 'x']) out.pure.under.push({ p, m, r: clean(FL.groundUnder(p, m, gr)) });
out.pure.bands = [{ offset: 0, thickness: 200, fa: { hostTop: 100, hostBottom: -300 } }, { offset: 0, thickness: 200, fa: { hostTop: 0.2, hostBottom: -200.3 } }, { offset: 0, thickness: 200, fa: null }].map((f) => [f, clean(FL.edgeBands(f))]);
out.pure.span = [[{ offset: 0, thickness: 200 }, null], [{ offset: 100, thickness: 250 }, { zMin: -300, zMax: 400 }], [{ offset: 0, thickness: 200 }, { zMin: 50, zMax: 60 }]].map(([f, s]) => [f, s, clean(FL.cutSpan(f, s))]);
out.pure.uses = clean(FL.FLOOR_USES);
// ---- read
let known = new Set();
const gm = (g) => (known.has(g) ? g : '*');   // GlobalIds made in the run are random
const strip = (f) => ({ id: f.id, guid: gm(f.guid), storey: f.storey, points: f.points, kind: f.kind, use: f.use, thickness: f.thickness, offset: f.offset, area: f.area, typeKey: f.typeKey, openings: f.openings.map((o) => ({ ...o, guid: gm(o.guid) })), fa: f.fa, ground: f.ground ?? null, hadGround: !!f.hadGround, construction: f.frame ? f.frame.construction : null, shape: f.shape ?? null });
known = new Set(FL.readDrawnFloors(w0).flatMap((f) => [f.guid, ...f.openings.map((o) => o.guid)]));
out.read = clean(FL.readDrawnFloors(w0).map(strip));
// ---- writer steps
const F = (w) => FL.readDrawnFloors(w);
const sp = (s, lv = 0) => ({ ...s, storey: info.levels[lv].guid });
const run = (w, s) => {
  switch (s.fn) {
    case 'place': { const r = FL.placeDrawnFloor(sp(s.spec, s.lv ?? 1))(w); return { id: r.id, ids: r.ids, n: r.made.size }; }
    case 'change': { const r = FL.changeDrawnFloor(F(w)[s.fl].guid, s.c)(w); return { id: r.id, ids: r.ids }; }
    case 'addOpening': { const r = FL.addFloorOpening(F(w)[s.fl].guid, s.points)(w); return { id: r.id, ids: r.ids }; }
    case 'removeOpenings': { const f = F(w)[s.fl]; const r = FL.removeFloorOpenings(s.k.map((k) => (k === 'x' ? 'nope' : f.openings[k]?.guid ?? 'nope')))(w); return { id: r.id, ids: r.ids }; }
    case 'removeFloors': { const r = FL.removeDrawnFloors(s.fls.map((i) => (i < 0 ? 'nope' : F(w)[i].guid)))(w); return { id: r.id, ids: r.ids }; }
    case 'removeDrawn': { FL.removeDrawn(s.fls.map((i) => (i < 0 ? 'nope' : F(w)[i].guid)))(w); return {}; }
    case 'shift': { FL.shiftDrawnFloor(w, F(w)[s.fl], s.dx, s.dy); return {}; }
    case 'xform': { const t = s.kind === 'rot' ? ([x, y]) => [-y, x] : ([x, y]) => [x, -y]; FL.xformDrawnFloor(w, F(w)[s.fl], t); return {}; }
    case 'write': { FL.writeFloorShape(w, { ...F(w)[s.fl], ...s.over }); return {}; }
    case 'rebuild': return { n: FL.rebuildFloorsOnGround(w) };
    case 'gap': return { g: FL.gapUnderCorner(w, F(w)[s.fl]) };
    case 'top': return { t: FL.groundTop(w, F(w)[s.fl]) };
    case 'read': return { floors: F(w).map(strip) };
    default: throw new Error('step ' + s.fn);
  }
};
const sc = async (name, steps) => { const r = await scenario(B, name, text, steps, run); out.ops.push(r); };
const P1 = { points: sq(0, 0, 6000, 4000), kind: 'concrete', use: 'floor', thickness: 200, offset: 0 };
const FR = { construction: 'framed', spacing: 400, direction: 0, sheathing: 18, width: 38, joists3d: true };
const SH = { under: 'follow', least: 50, points: [{ p: [3000, 2000], h: 100 }], corners: [0, 50, null, -30], lines: [{ a: 'p0', b: 'c0' }] };
await sc('read', [{ fn: 'read' }]);
await sc('place plain', [{ fn: 'place', spec: P1 }, { fn: 'read' }]);
for (const use of ['floor', 'landing', 'roof', 'balcony', 'canopy', 'bogus']) await sc('place use ' + use, [{ fn: 'place', lv: 2, spec: { ...P1, use } }]);
for (const kind of ['wood', 'concrete', 'zzz']) await sc('place kind ' + kind, [{ fn: 'place', spec: { ...P1, kind, thickness: 0 } }]);
await sc('place offset', [{ fn: 'place', spec: { ...P1, offset: 150.5, thickness: 123.456 } }]);
await sc('place frame', [{ fn: 'place', spec: { ...P1, thickness: 255, frame: FR } }, { fn: 'place', spec: { ...P1, thickness: 255, frame: { ...FR, joists3d: false } } }, { fn: 'place', spec: { ...P1, frame: { construction: 'beamblock', direction: 0 } } }]);
await sc('place typed', [{ fn: 'place', spec: { ...P1, typeKey: 'floor-timber-joist' } }, { fn: 'place', spec: { ...P1, typeKey: 'floor-concrete-screed' } }]);
await sc('place typekey bad', [{ fn: 'place', spec: { ...P1, typeKey: 'no-such' } }]);
await sc('place guid', [{ fn: 'place', spec: { ...P1, guid: '1abcdefghijklmnopqrstu' } }]);
await sc('place shape', [{ fn: 'place', spec: { ...P1, shape: SH } }, { fn: 'read' }]);
await sc('place shape bad', [{ fn: 'place', spec: { ...P1, shape: { ...SH, points: [{ p: [9000, 9000], h: 1 }] } } }]);
await sc('place ground', [{ fn: 'place', spec: { ...P1, ground: { measure: 'high', above: 50, levelOffset: 0 } } }, { fn: 'read' }, { fn: 'rebuild' }]);
await sc('place thin', [{ fn: 'place', spec: { ...P1, thickness: 5 } }]);
await sc('place nolevel', [{ fn: 'place', spec: { ...P1, storey: 'zz' }, lv: 1 }].map((s) => ({ ...s, spec: { ...s.spec } })));
for (const [n, pts] of [['two', [[0, 0], [1, 1]]], ['cross', [[0, 0], [10, 10], [10, 0], [0, 10]]], ['dup', [[0, 0], [0, 0], [5, 5]]], ['cw', sq(0, 0, 5000, 3000).reverse()], ['tri', [[0, 0], [4000, 0], [0, 3000]]], ]) await sc('place pts ' + n, [{ fn: 'place', spec: { ...P1, points: pts ?? undefined } }]);
for (let i = 0; i < 5; i++) {
  for (const [n, c] of [['kind', { kind: 'wood' }], ['kind same', { kind: 'concrete' }], ['use roof', { use: 'roof' }], ['use balcony', { use: 'balcony' }], ['use bad', { use: 'zzz' }], ['thickness', { thickness: 333 }], ['thin', { thickness: 3 }], ['offset', { offset: 75 }],
    ['points', { points: sq(0, 0, 3000, 2000) }], ['type', { typeKey: 'floor-concrete-screed' }], ['untype', { typeKey: '' }], ['ground', { ground: { measure: 'low', above: 10 } }], ['ground off', { ground: null }], ['frame', { frame: FR }], ['unframe', { frame: null }],
    ['bad points', { points: [[0, 0], [1, 1]] }], ['shape', { shape: SH }], ['unshape', { shape: null }], ['empty', {}]]) await sc(`change ${i} ${n}`, [{ fn: 'change', fl: i, c }]);
}
await sc('change shaped', [{ fn: 'place', spec: { ...P1, shape: SH } }, { fn: 'change', fl: 5, c: { points: sq(0, 0, 3000, 2000) } }, { fn: 'change', fl: 5, c: { thickness: 150, use: 'roof' } }, { fn: 'change', fl: 5, c: { shape: null } }, { fn: 'read' }]);
await sc('change ground on off', [{ fn: 'change', fl: 0, c: { ground: { measure: 'mid', above: 5 } } }, { fn: 'read' }, { fn: 'change', fl: 0, c: { ground: null } }, { fn: 'read' }, { fn: 'gap', fl: 0 }, { fn: 'top', fl: 0 }]);
const big = sq(0, 0, 6000, 4000);
await sc('opening add', [{ fn: 'addOpening', fl: 0, points: sq(2500, 1000, 800, 800) }, { fn: 'addOpening', fl: 0, points: sq(4000, 2000, 800, 800) }, { fn: 'read' }]);
await sc('opening bad', [{ fn: 'addOpening', fl: 0, points: [[0, 0], [1, 1]] }]);
await sc('opening outside', [{ fn: 'addOpening', fl: 0, points: sq(5500, 1000, 1000, 1000) }]);
await sc('opening overlap', [{ fn: 'addOpening', fl: 0, points: sq(2500, 1000, 800, 800) }, { fn: 'addOpening', fl: 0, points: sq(2800, 1300, 800, 800) }]);
await sc('opening cw', [{ fn: 'addOpening', fl: 0, points: sq(2500, 1000, 800, 800).reverse() }]);
await sc('opening shaped', [{ fn: 'place', spec: { ...P1, shape: SH } }, { fn: 'addOpening', fl: 5, points: sq(500, 500, 800, 800) }, { fn: 'read' }]);
await sc('opening frame', [{ fn: 'addOpening', fl: 2, points: sq(2500, 1000, 800, 800) }, { fn: 'addOpening', fl: 3, points: sq(7500, 1000, 1000, 1000) }]);
await sc('opening remove', [{ fn: 'addOpening', fl: 0, points: sq(2500, 1000, 800, 800) }, { fn: 'addOpening', fl: 0, points: sq(4000, 2000, 800, 800) }, { fn: 'removeOpenings', fl: 0, k: [0] }, { fn: 'read' }, { fn: 'removeOpenings', fl: 0, k: [0, 'x'] }, { fn: 'removeOpenings', fl: 0, k: [] }]);
await sc('floor rm', [{ fn: 'removeFloors', fls: [0] }, { fn: 'removeFloors', fls: [-1] }, { fn: 'removeFloors', fls: [] }]);
await sc('floor rm with opening', [{ fn: 'addOpening', fl: 0, points: sq(2500, 1000, 800, 800) }, { fn: 'removeFloors', fls: [0, 1] }, { fn: 'read' }]);
await sc('removeDrawn', [{ fn: 'removeDrawn', fls: [1, -1] }]); await sc('removeDrawn none', [{ fn: 'removeDrawn', fls: [-1] }]);
for (let i = 0; i < 5; i++) {
  await sc('shift ' + i, [{ fn: 'addOpening', fl: i, points: sq(i === 1 ? 7500 : i === 3 ? 6500 : i === 0 ? 3000 : 500, 500, 600, 600) }, { fn: 'shift', fl: i, dx: 100.5, dy: -250 }, { fn: 'read' }]);
  await sc('xform rot ' + i, [{ fn: 'xform', fl: i, kind: 'rot' }, { fn: 'read' }]);
  await sc('xform mirror ' + i, [{ fn: 'xform', fl: i, kind: 'mirror' }]);
}
await sc('write thin', [{ fn: 'write', fl: 0, over: { thickness: 9.9 } }]); await sc('write nan', [{ fn: 'write', fl: 0, over: { thickness: null } }]);
await sc('write kind', [{ fn: 'write', fl: 0, over: { kind: 'wood', use: 'canopy', offset: -20 } }]);
await sc('write area', [{ fn: 'write', fl: 0, over: { fa: { host: 'x', step: 100, edge: 30, hostTop: 120, hostBottom: -320 } } }, { fn: 'write', fl: 1, over: { fa: { host: 'x', step: 100, edge: 0, hostTop: 0.2, hostBottom: -200 } } }]);
await sc('rebuild', [{ fn: 'rebuild' }]); await sc('rebuild after ground', [{ fn: 'change', fl: 0, c: { ground: { measure: 'high', above: 0 } } }, { fn: 'rebuild' }, { fn: 'gap', fl: 0 }]);
const ops = out.ops; out.ops = [];
const K = 3, per = Math.ceil(ops.length / K);
fs.writeFileSync(path.join(OUT, 'fp21b3_floors_oracle.json'), JSON.stringify({ ...out, parts: K }));
for (let k = 0; k < K; k++) fs.writeFileSync(path.join(OUT, `fp21b3_floors_ops${k}.json`), JSON.stringify(ops.slice(k * per, (k + 1) * per)));
console.log('ok', JSON.stringify(out).length, ops.filter((o) => o.threw).length, 'threw of', ops.length);
