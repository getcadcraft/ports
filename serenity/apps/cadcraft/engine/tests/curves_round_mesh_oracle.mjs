// Oracle for curves_round.rs `exact_mesh` (curves/round.js exactDef, the mesh branch; CadCraft 0.17.0):
//   node curves_round_mesh_oracle.mjs <0.17.0 app dir> > data/curves_round_mesh_oracle.json
// Mesh definitions made from push/pull cylinders and boxes, given a shape recipe id as the Shapes shelf does; each records the
// JavaScript's snapshot of the model and what exactDef says of the mesh definition.
import path from 'node:path';
const APP = process.argv[2];
const M = await import(path.join(APP, 'm3d/model.js'));
const V = await import(path.join(APP, 'm3d/vec.js'));
const { exactDef } = await import(path.join(APP, 'curves/round.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const faces = (def) => [...def.faces.keys()];
const out = { cases: [] };
const run = (name, shape, make) => {
  const m = new M.Model();
  let md;
  m.change('build', () => {
    const d = m.newDef('group', 'G');
    make(d);
    md = m.newMeshDef(M.meshFromGeometry(d).mesh, 'Mesh');
    if (shape) md.shape = { id: shape };
    m.place(m.root, md.id, V.translation([0, 0, 0]));
  });
  const ex = exactDef(md);
  out.cases.push({ name, shape: shape || null, def: md.id, snap: m.snapshot(), exact: fix(ex && { volume: ex.volume, area: ex.area, bands: ex.bands, circles: ex.circles.length }) });
};
const cyl = (r, n, dz, axis = [0, 0, 1], ref = [1, 0, 0]) => (d) => { const pts = M.ngonPts([0, 0, 0], axis, ref, r, n); M.addPolygon(d, pts); M.pushPull(d, faces(d).pop(), dz); };
const box = (w, h, dz) => (d) => { M.addPolygon(d, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], w, h)); M.pushPull(d, faces(d).pop(), dz); };
run('cylinder', 'cylinder', cyl(0.5, 16, 1));
run('tube-recipe-big', 'tube', cyl(2, 32, 3));
run('mesh-cylinder', 'meshCylinder', cyl(0.25, 12, 0.5));
run('not-a-round-recipe', 'cube', cyl(0.5, 16, 1));
run('no-recipe', null, cyl(0.5, 16, 1));
run('axis-x', 'cylinder', cyl(0.5, 16, 1, [1, 0, 0], [0, 1, 0]));
run('box-as-cylinder', 'cylinder', box(1, 2, 3));
console.log(JSON.stringify(out));
