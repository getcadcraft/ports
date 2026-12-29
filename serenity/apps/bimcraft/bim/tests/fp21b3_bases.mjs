// The base model of the FP21 slice b3 oracles (BimCraft 0.17.0), made by the release's own tools: a new three-level building with a room of
// walls, columns (rect, round, steel, timber turned, drawn-profile), beams (rect, steel, curved, sloped, with blockouts, cut at columns),
// drawn floors (concrete, framed, beam and block, typed, with an opening, shaped) and a project profile.
//   node tests/fp21b3_bases.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, quiet, clean } from './fp21b3_lib.mjs';
const B = await boot(process.argv[3]);
const { imp, load, ModelWriter } = B;
const OPS = await imp('model-ops.js'), N = await imp('new-model.js'), LV = await imp('model-levels.js'), COL = await imp('model-columns.js'), BM = await imp('model-beams.js'), FL = await imp('model-floors.js'), PR = await imp('profiles.js');
const src = N.newBuilding({ name: 'Struct', levels: N.stackLevels(3, 3000, (i) => 'Level ' + (i + 1)), fileName: 's.ifc', now: new Date('2026-12-20T12:00:00Z') });
const ed = await load(src);
const w0 = () => new ModelWriter(B.WebIFC, ed.api, ed.mid);
const levels = LV.readLevels(w0());
const L1 = levels[0].guid, L2 = levels[1].guid, L3 = levels[2].guid;
const run = (op, label) => quiet(() => ed.modelChange(op, { label, verb: 'x' }));
run(OPS.drawWalls({ storey: L1, segs: [{ a: [0, 0], b: [6000, 0] }, { a: [6000, 0], b: [6000, 4000] }, { a: [6000, 4000], b: [0, 4000] }, { a: [0, 4000], b: [0, 0] }] }), 'walls');
run(COL.placeColumns({ storey: L1, points: [[0, 0]], shape: 'rect', width: 300, depth: 300, topLevel: L2 }), 'c1');
run(COL.placeColumns({ storey: L1, points: [[3000, 2000]], shape: 'round', width: 400, topLevel: L2, topOffset: 100 }), 'c2');
run(COL.placeColumns({ storey: L1, points: [[6000, 0]], shape: 'steel', section: 'W12X26', baseOffset: -400, height: 2800 }), 'c3');
run(COL.placeColumns({ storey: L1, points: [[6000, 4000]], shape: 'steel', section: 'IPE300', topLevel: L2 }), 'c4');
run(COL.placeColumns({ storey: L1, points: [[0, 4000]], shape: 'rect', width: 250, depth: 350, angle: 30, material: 'timber', height: 3500 }), 'c5');
const prof = PR.startingProfiles()[0];
run(COL.placeColumns({ storey: L2, points: [[1500, 1500]], shape: 'profile', profileId: prof.id, material: 'concrete', height: 2800 }), 'c6');
run(BM.setBeamCuts({ cut: true, gap: 25 }), 'cuts');
run(BM.placeBeams({ storey: L1, segs: [{ a: [0, 0], b: [6000, 0] }], shape: 'rect', width: 300, depth: 500, topLevel: L2 }), 'b1');
run(BM.placeBeams({ storey: L1, segs: [{ a: [0, 4000], b: [6000, 4000] }], shape: 'steel', section: 'HEB200', topLevel: L2 }), 'b2');
run(BM.placeBeams({ storey: L1, segs: [{ a: [1000, 1000], b: [4000, 1500], bulge: 0.3 }], shape: 'rect', width: 250, depth: 400, height: 2800 }), 'b3');
run(BM.placeBeams({ storey: L1, segs: [{ a: [0, 2000], b: [6000, 2000] }], shape: 'rect', width: 300, depth: 600, height: 2800 }), 'b4');
run(BM.placeBeams({ storey: L2, segs: [{ a: [500, 500], b: [5500, 3500] }], shape: 'profile', profileId: prof.id, height: 3000 }), 'b5');
let beams = BM.readBeams(w0());
run(BM.changeBeam(beams[3].guid, { endRise: 300 }), 'rise');
run(BM.changeBeam(beams[0].guid, { blockouts: [{ along: 3000, length: 400, width: 200, depth: 0, across: 0, down: 0 }, { along: 1500, length: 300, width: 150, depth: 200, across: 20, down: 100 }] }), 'holes');
const sq = (x, y, a, b) => [[x, y], [x + a, y], [x + a, y + b], [x, y + b]];
run(FL.placeDrawnFloor({ storey: L2, points: sq(0, 0, 6000, 4000), kind: 'concrete', use: 'floor', thickness: 200, offset: 0 }), 'f1');
run(FL.placeDrawnFloor({ storey: L2, points: sq(7000, 0, 4000, 3000), kind: 'wood', use: 'roof', thickness: 250, offset: 100 }), 'f2');
run(FL.placeDrawnFloor({ storey: L3, points: sq(0, 0, 5000, 4000), kind: 'concrete', use: 'floor', thickness: 255, offset: 0, frame: { construction: 'framed', spacing: 400, direction: 0, sheathing: 18, width: 38, joists3d: true } }), 'f3');
run(FL.placeDrawnFloor({ storey: L3, points: sq(6000, 0, 5000, 4000), kind: 'concrete', use: 'floor', thickness: 200, offset: 0, frame: { construction: 'beamblock', direction: 90 } }), 'f4');
run(FL.placeDrawnFloor({ storey: L2, points: sq(0, 5000, 4000, 3000), kind: 'concrete', use: 'balcony', typeKey: 'floor-timber-joist', offset: 0 }), 'f5');
const fl = FL.readDrawnFloors(w0());
run(FL.addFloorOpening(fl[0].guid, sq(1000, 1000, 800, 800)), 'o1');
const text = new TextDecoder().decode(ed.save());
fs.writeFileSync(path.join(process.argv[2], 'fp21b3_base.ifc'), text);
const w = w0();
const info = { levels: levels.map((l) => ({ id: l.id, guid: l.guid, elevation: l.elevation })), columns: COL.readColumns(w).map((c) => c.guid), beams: BM.readBeams(w).map((b) => b.guid), floors: FL.readDrawnFloors(w).map((f) => ({ guid: f.guid, id: f.id, storey: f.storey })), profile: prof.id };
fs.writeFileSync(path.join(process.argv[2], 'fp21b3_base_info.json'), JSON.stringify(clean(info)));
console.log(text.length, JSON.stringify(info).length, info.columns.length, info.beams.length, info.floors.length);
