// Oracle for solid3d.rs `solids_volume` (solidsOf of model3d.js, summed: the volume of solids with their true circles; CadCraft 0.17.0):
//   node solids_volume_oracle.mjs <0.17.0 app dir> <dir with manifold.js and manifold.wasm of manifold-3d> > data/solids_volume_oracle.json
// Models of tagged cylinders and boxes (the builder of bool3d_result_oracle.mjs), before and after booleans; each one records the
// JavaScript's snapshot and what solidsOf says of every instance.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const MAN = process.argv[3] || './manifold-3d';
const M = await import(path.join(APP, 'm3d/model.js'));
const V = await import(path.join(APP, 'm3d/vec.js'));
const B3 = await import(path.join(APP, 'boolean3d.js'));
const { exactSolid } = await import(path.join(APP, 'curves/round.js'));
const MF = await B3.manifold(() => import(pathToFileURL(path.resolve(MAN, 'manifold.js')).href));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const faces = (def) => [...def.faces.keys()];
const build = () => {
  const m = new M.Model();
  const ids = {};
  m.change('build', () => {
    const box = (name, p, w, h, dz) => { const d = m.newDef('group', name); M.addPolygon(d, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], w, h)); M.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation(p)); };
    const cyl = (name, p, r, n, dz) => { const d = m.newDef('group', name); const pts = M.ngonPts([0, 0, 0], [0, 0, 1], [1, 0, 0], r, n); M.addPolygon(d, pts); M.tagCurve(d, pts, 'circle', true); M.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation(p)); };
    ids.cylA = cyl('Cyl', [0, 0, 0], 0.5, 16, 1);
    ids.cylB = cyl('Cyl2', [0.6, 0, 0], 0.5, 16, 1);
    ids.boxFar = box('Box', [3, 0, 0], 1, 1, 1);
    ids.plate = box('Plate', [-2, -2, 0], 4, 4, 1);
    ids.pin = cyl('Pin', [0, 0, -1], 0.4, 12, 3);
    ids.half = box('Half', [0, -1, -1], 2, 2, 3);
    ids.box1 = box('B1', [10, 0, 0], 2, 2, 2);
    ids.box2 = box('B2', [11, 1, 1], 2, 2, 2);
    ids.cylBig = cyl('Big', [20, 0, 0], 2, 32, 3);
  });
  return { m, ids };
};
const SO = await import(path.join(APP, 'model3d.js'));
const out = { cases: [] };
const record = (name, m) => out.cases.push({ name, snap: m.snapshot(), solids: fix(SO.solidsOf(m).map((s) => ({ iid: s.iid, closed: s.closed, curve: s.curve, volume: s.volume }))) });
{ const { m } = build(); record('start', m); }
for (const [name, op, a, b] of [['union', 'union', ['cylA', 'cylB'], []], ['hole', 'subtract', ['plate'], ['pin']], ['cut', 'subtract', ['cylA'], ['half']], ['boxes', 'union', ['box1', 'box2'], []]]) {
  const { m, ids } = build();
  B3.booleanSolids(MF, m, op, a.map((k) => ids[k]), b.map((k) => ids[k]));
  record(name, m);
}
console.log(JSON.stringify(out));
