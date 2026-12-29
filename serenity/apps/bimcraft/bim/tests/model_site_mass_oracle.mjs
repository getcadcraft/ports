// The Node oracle for model-site-mass.js (BimCraft 0.17.0): readMasses (footprints from the extruded profile, from a pset's bodies and from a freeform
// cage; counter-clockwise; the storeys of the building), insidePoint and cageFootprint. The masses are written by this script (a proxy with a profile
// and the CadCraft_SiteMass pset, as CivilCraft's "Masses as IFC" writes them) into a new building made by the release's own tools.
//   node tests/model_site_mass_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, ModelWriter, WebIFC } = B;
const M = await (await import(pathToFileURL(path.join(path.resolve(process.argv[5]), 'manifold.js')).href)).default();
M.setup();
const { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js');
const loadM = async (text) => { const eng = await IfcModel.create(WebIFC, null, { manifold: M }); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const N = await imp('new-model.js'), SM = await imp('model-site-mass.js'), U = await imp('ifc-util.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const src = N.newBuilding({ name: 'Massed', levels: N.stackLevels(3, 3000, (i) => 'Level ' + (i + 1)), fileName: 'm.ifc', now: new Date('2026-12-13T12:00:00Z') });
const ed = await loadM(src), w = new ModelWriter(WebIFC, ed.api, ed.mid);
const building = U.ids(w.api, w.mid, 'IFCBUILDING')[0], site = U.ids(w.api, w.mid, 'IFCSITE')[0];
const proxy = (w2, { name, guid, pts, at = [0, 0, 0], pset = {}, parent = building, noShape = false, extra = null }) => {
  const g = guid;
  const lp = w2.placeAt(w2.api.GetLine(w2.mid, parent, false).ObjectPlacement.value, at[0], at[1], at[2], 0);
  const id = w2.make('IFCBUILDINGELEMENTPROXY', g, w2.ownerHistory(), w2.L(name), null, w2.L('Mass'), w2.H(lp), null, null, null);
  w2.noteGuid(g, id);
  w2.contain(id, parent);
  if (!noShape && pts) { const prof = w2.profile(pts); w2.setShape(id, [w2.rep('body', 'Body', 'SweptSolid', [w2.extrude(prof, 0, 9000)])]); }
  w2.upsertPset(id, SM.MASS_PSET, Object.entries(pset).map(([k, v]) => [k, typeof v === 'number' ? (Number.isInteger(v) && k === 'Floors' ? 'IFCINTEGER' : 'IFCREAL') : 'IFCLABEL', v]));
  if (extra) w2.upsertPset(id, SM.CITY_PSET, Object.entries(extra).map(([k, v]) => [k, 'IFCLABEL', v]));
  return id;
};
const CAGE = (z0, z1, x1 = 4000, y1 = 3000) => ({ cage: { v: [[0, 0, z0], [x1, 0, z0], [x1, y1, z0], [0, y1, z0], [0, 0, z1], [x1, 0, z1], [x1, y1, z1], [0, y1, z1]], f: [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]], crease: [], corner: [], level: 0, grounded: true } });
quiet(() => w.run((x) => {
  proxy(x, { name: 'Rect', guid: 'MASSGUID0000000000001A', pts: [[0, 0], [10000, 0], [10000, 6000], [0, 6000]], pset: { MassId: 'M1', Use: 'office', Floors: 3, FloorHeight: 3.0, FootprintArea: 60, GrossFloorArea: 180, Height: 9.0, BaseOnSlope: 'flat', Parcel: 'P-1' } });
  proxy(x, { name: 'Clockwise L', guid: 'MASSGUID0000000000002A', at: [20000, 0, 0], pts: [[0, 0], [0, 8000], [4000, 8000], [4000, 4000], [8000, 4000], [8000, 0]], pset: { MassId: 'M2', Use: 'home', Floors: 2.4, FloorHeight: 2.8, FootprintArea: 48, Neighbor: 'no', RoofKind: 'gable', RoofPitch: 35, HeightFrom: 'osm', Source: 'osm', Key: 'k-2' } });
  proxy(x, { name: 'Bodies', guid: 'MASSGUID0000000000003A', pts: [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], pset: { MassId: 'M3', Floors: 4, Solid: JSON.stringify([{ p: [[0, 0], [3000, 0], [3000, 2000]], z: 100, h: 6000 }, { p: [[5000, 5000], [6000, 5000], [6000, 6000]], h: 2000 }]) } });
  proxy(x, { name: 'Bad bodies', guid: 'MASSGUID0000000000004A', pts: [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], pset: { MassId: 'M4', Solid: JSON.stringify([{ p: [[0, 0], [3000, 0]], h: 6000 }]) } });
  proxy(x, { name: 'Zero height', guid: 'MASSGUID0000000000005A', pts: [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], pset: { MassId: 'M5', Solid: JSON.stringify([{ p: [[0, 0], [3000, 0], [3000, 2000]], h: 0 }]) } });
  proxy(x, { name: 'Cage', guid: 'MASSGUID0000000000006A', pts: null, noShape: true, pset: { MassId: 'M6', Floors: 2, Solid: JSON.stringify(CAGE(0, 6000)) } });
  proxy(x, { name: 'Cage junk', guid: 'MASSGUID0000000000007A', pts: [[0, 0], [2000, 0], [2000, 2000], [0, 2000]], pset: { MassId: 'M7', Solid: '{"cage": {"v": 3}}' } });
  proxy(x, { name: 'Neighbor', guid: 'MASSGUID0000000000008A', parent: site, at: [0, 30000, 0], pts: [[0, 0], [5000, 0], [5000, 5000], [0, 5000], [0, 0]], pset: { MassId: 'M8', Floors: 2, FloorHeight: 3.0, Neighbor: 'yes', Source: 'overpass', HeightFrom: 'levels', Key: 'w12' }, extra: { height: '12', roof: 'flat' } });
  proxy(x, { name: 'No shape', guid: 'MASSGUID0000000000009A', pts: null, noShape: true, pset: { MassId: 'M9' } });
  proxy(x, { name: 'Two points', guid: 'MASSGUID000000000010A', pts: [[0, 0], [1000, 1000]], pset: { MassId: 'M10' } });
  return {};
}));
const model = new TextDecoder().decode(ed.save());
const ed2 = await loadM(model), w2 = new ModelWriter(WebIFC, ed2.api, ed2.mid);
const view = (m) => ({ guid: m.guid, name: m.name, massId: m.massId, use: m.use, floors: m.floors, floorHeight: m.floorHeight, footprint: m.footprint, gfa: m.gfa, base: m.base, parcel: m.parcel, storeys: m.storeys.length, hasBuilding: m.building !== undefined, pts: m.pts, solid: m.solid, hasCage: !!m.cage, neighbor: m.neighbor, roofKind: m.roofKind, pitch: m.pitch, attrs: m.attrs ?? null, height: m.height, heightFrom: m.heightFrom, source: m.source, key: m.key });
const roundv = (x) => (typeof x === 'number' ? Math.round(x * 1e9) / 1e9 : Array.isArray(x) ? x.map(roundv) : x && typeof x === 'object' ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, roundv(v)])) : x);
const masses = roundv(clean(quiet(() => SM.readMasses(w2).map(view))));
const polys = { rect: [[0, 0], [10, 0], [10, 6], [0, 6]], L: [[0, 0], [8, 0], [8, 4], [4, 4], [4, 8], [0, 8]], U: [[0, 0], [9, 0], [9, 6], [6, 6], [6, 2], [3, 2], [3, 6], [0, 6]], tri: [[0, 0], [4, 0], [0, 4]], line: [[0, 0], [5, 0], [10, 0]] };
const inside = Object.fromEntries(Object.entries(polys).map(([k, p]) => [k, roundv(SM.insidePoint(p))]));
const cages = { box: CAGE(0, 6000).cage, shifted: CAGE(2000, 5000, 7000, 1000).cage };
const MC = await imp('mass-cage.js');
const foot2 = Object.fromEntries(Object.entries(cages).map(([k, c]) => [k, roundv(clean(SM.cageFootprint(MC.readCage(c))))]));
const file = path.join(out, 'model_site_mass_oracle.json');
fs.writeFileSync(file, JSON.stringify({ model, masses, polys, inside, cages, foot: foot2 }));
console.log('bytes', fs.statSync(file).size, masses.length, JSON.stringify(masses.map((m) => m.name)));
