// The Node oracle for trim-section.js (BimCraft 0.17.0): cutLoops, trimHatch, hatchLoops, trimSection and sectionTrims (with a free Solid that has a
// material, taking the hatched cut) on a small model made by the release's own tools.
//   node tests/trim_section_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, ModelWriter, WebIFC } = B;
const M = await (await import(pathToFileURL(path.join(path.resolve(process.argv[5]), 'manifold.js')).href)).default();
M.setup();
const { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js');
const loadM = async (text) => { const eng = await IfcModel.create(WebIFC, null, { manifold: M }); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const LV = await imp('model-levels.js'), N = await imp('new-model.js');
const TS = await imp('trim-section.js'), SM = await imp('solids-model.js'), PM = await imp('project-materials.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const src = N.newBuilding({ name: 'Trim', levels: N.stackLevels(2, 3000, (i) => 'Level ' + (i + 1)), fileName: 't.ifc', now: new Date('2026-12-13T12:00:00Z') });
const ed = await loadM(src), w = new ModelWriter(WebIFC, ed.api, ed.mid);
const level = LV.readLevels(w)[0].guid, mats = PM.readMaterials(w);
const names = mats.map((m) => m.id);
const frame = { o: [1000, 1000, 0], x: [1, 0, 0], n: [0, 0, 1] };
quiet(() => w.run((x) => {
  SM.addSolid(x, { guid: 'SOLIDGUID000000000001A', kind: 'extrude', outline: [[0, 0], [800, 0], [800, 600], [0, 600]], d1: 1200, d2: 0, taper: 0, category: 'generic', material: names[0], cut: false, storey: level, frame });
  SM.addSolid(x, { guid: 'SOLIDGUID000000000002A', kind: 'extrude', outline: [[0, 0], [800, 0], [800, 600], [0, 600]], d1: 1200, d2: 0, taper: 0, category: 'column', material: 'no-such-id', cut: false, storey: level, frame: { ...frame, o: [4000, 1000, 0] } });
  SM.addSolid(x, { guid: 'SOLIDGUID000000000003A', kind: 'extrude', outline: [[0, 0], [800, 0], [800, 600], [0, 600]], d1: 1200, d2: 0, taper: 0, category: 'generic', material: names[1], cut: true, storey: level, frame: { ...frame, o: [4000, 4000, 0] } });
  SM.addSolid(x, { guid: 'SOLIDGUID000000000004A', kind: 'extrude', outline: [[0, 0], [800, 0], [800, 600], [0, 600]], d1: 1200, d2: 0, taper: 0, category: 'generic', material: '', cut: false, storey: level, frame: { ...frame, o: [4000, 7000, 0] } });
}));
const model = new TextDecoder().decode(ed.save());
const ed2 = await loadM(model), w2 = new ModelWriter(WebIFC, ed2.api, ed2.mid);
const trims = clean(quiet(() => TS.sectionTrims(w2, 1000)));
const trims0 = clean(quiet(() => TS.sectionTrims(w2)));
// a box and a hollow box as triangle meshes
const boxTris = (x0, y0, z0, x1, y1, z1, flip) => {
  const P = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
  const F = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
  return F.map((f) => (flip ? [f[0], f[2], f[1]] : f).map((i) => P[i]));
};
const meshes = {
  box: boxTris(0, 0, 0, 1000, 600, 500),
  hollow: [...boxTris(0, 0, 0, 2000, 1000, 500), ...boxTris(500, 250, 0, 1500, 750, 500, true)],
  two: [...boxTris(0, 0, 0, 500, 500, 500), ...boxTris(2000, 0, 0, 2500, 500, 500)],
  open: boxTris(0, 0, 0, 1000, 600, 500).slice(0, 8),
};
const loops = [];
for (const [name, tris] of Object.entries(meshes)) for (const z of [-10, 0, 250, 500, 600]) loops.push({ name, z, loops: clean(TS.cutLoops(tris, z)) });
const hatch = [];
for (const m of ['', 'Concrete C30', 'cement screed', 'Plaster', 'Brick', 'oak', 'Gypsum Board', 'STONE', 'tiles', 'steel', null, undefined, 'limestone']) for (const k of ['trim', 'beam', 'column', 'solid']) hatch.push({ m, k, out: clean(TS.trimHatch(m, k)) });
const sq = (x0, y0, x1, y1) => [[x0, y0, 0], [x1, y0, 0], [x1, y1, 0], [x0, y1, 0]];
const loopSets = {
  one: [sq(0, 0, 1000, 800)],
  hole: [sq(0, 0, 2000, 1000), sq(500, 250, 1500, 750)],
  nest: [sq(0, 0, 4000, 3000), sq(500, 500, 3500, 2500), sq(1000, 1000, 3000, 2000)],
  two: [sq(0, 0, 500, 500), sq(1500, 0, 2000, 500)],
  none: [],
};
const hl = [];
for (const [name, ls] of Object.entries(loopSets)) for (const [pattern, k] of [['diagonal', 1], ['cross', 0.5], ['concrete', 2], ['nope', 1]]) hl.push({ name, pattern, k, out: clean(TS.hatchLoops(ls, pattern, k)) });
const cut = (key, ls, extra = {}) => ({ key, loops: ls, ...extra });
const view = { name: 'v', cuts: [cut(1001, loopSets.hole), cut(1002, loopSets.one, { layers: [] }), cut(1003, loopSets.one), cut(7, loopSets.one), cut(1004, []), cut(1005, loopSets.nest, { boundaries: [[1, 2]] })] };
const tl = [{ key: 1001, guid: 'a', kind: 'trim', material: 'Plaster' }, { key: 1002, guid: 'b', kind: 'beam', material: 'wood' }, { key: 1003, guid: 'c', kind: 'column', material: 'Concrete' }, { key: 1004, guid: 'd', kind: 'solid', material: 'x' }, { key: 1005, guid: 'e', kind: 'beam', material: 'brick' }];
const ts = [];
ts.push({ view, trims: tl, opts: null, out: clean(TS.trimSection(view, tl)) });
ts.push({ view, trims: tl, opts: { scale: 100 }, out: clean(TS.trimSection(view, tl, { scale: 100 })) });
ts.push({ view, trims: tl, opts: { scale: 0 }, out: clean(TS.trimSection(view, tl, { scale: 0 })) });
ts.push({ view, trims: [], opts: null, out: clean(TS.trimSection(view, [])) });
ts.push({ view: { name: 'e' }, trims: tl, opts: null, out: clean(TS.trimSection({ name: 'e' }, tl)) });
ts.push({ view: { cuts: [] }, trims: tl, opts: null, out: clean(TS.trimSection({ cuts: [] }, tl)) });
const file = path.join(out, 'trim_section_oracle.json');
fs.writeFileSync(file, JSON.stringify({ model, trims, trims0, loops, hatch, hl, ts, meshes, loopSets }));
console.log('bytes', fs.statSync(file).size, JSON.stringify(trims).slice(0, 400));
