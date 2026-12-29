// Oracle for bool3d.rs `boolean_solids_full` (boolean3d.js booleanSolids: { iid, faces, volume, closed, curve }, 0.17.0):
//   node bool3d_result_oracle.mjs <0.17.0 app dir> <dir with manifold.js and manifold.wasm of manifold-3d> > data/bool3d_result_oracle.json
// Each case builds its own model (cylinders with their circles tagged, boxes), runs one boolean and records the result and what
// the new solid is made of; the model before is kept as the JavaScript's snapshot, for the Rust test to restore.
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
const out = { cases: [] };
const run = (name, op, a, b = []) => {
  const { m, ids } = build();
  const snap = m.snapshot();
  let r;
  try {
    const res = B3.booleanSolids(MF, m, op, a.map((k) => ids[k]), b.map((k) => ids[k]));
    const def = m.def(m.root.insts.get(res.iid).def), ex = exactSolid(def);
    r = { res, def: { verts: def.verts.size, faces: def.faces.size, edges: def.edges.size, curved: [...def.edges.values()].filter((e) => e.curve).length, exact: !!ex, exactVolume: ex ? ex.volume : null, info: M.solidInfo(def).volume }, insts: m.root.insts.size };
  } catch (e) { r = { error: String(e.message) }; }
  out.cases.push({ name, op, a: a.map((k) => ids[k]), b: b.map((k) => ids[k]), snap, r: fix(r) });
};
run('union-disjoint', 'union', ['cylA', 'boxFar']);
run('subtract-hole', 'subtract', ['plate'], ['pin']);
run('subtract-cut-circle', 'subtract', ['cylA'], ['half']);
run('intersect-cut-circle', 'intersect', ['cylA', 'half']);
run('union-boxes', 'union', ['box1', 'box2']);
run('union-cylinders', 'union', ['cylA', 'cylB']);
run('subtract-boxes', 'subtract', ['box1'], ['box2']);
run('intersect-cyls', 'intersect', ['cylA', 'cylB']);
run('big-cyl-minus-box', 'subtract', ['cylBig'], ['box1']);
run('need-two', 'union', ['box1']);
run('empty-intersect', 'intersect', ['box1', 'boxFar']);
console.log(JSON.stringify(out));
