// The Node oracle for cc-manifold's `Manifold::project` (manifold-3d 3.5.4 wasm):
//   node tests/project_oracle.mjs <path to manifold-3d/manifold.js> > tests/project.json
// Each case is an input mesh (as the wasm hands it out) and what `project()` returns (its polygons, area and counts). The Rust test
// `tests/project.rs` builds the solid from the same mesh and compares.
const manArg = process.argv[2];
if (!manArg) { console.error('usage: node project_oracle.mjs <path to manifold-3d/manifold.js>'); process.exit(2); }
const M = await (await (await import(manArg.startsWith('/') ? new URL('file://' + manArg).href : manArg)).default)();
M.setup();
const { Manifold, Mesh } = M;
const out = [];
const add = (name, m) => {
  const g = m.getMesh();
  // the solid the Rust test builds is the one made from this (single precision) mesh: project that one, not the lazy original
  const again = g.numTri === 0 ? m : new Manifold(new Mesh({ numProp: g.numProp, vertProperties: Float32Array.from(g.vertProperties), triVerts: Uint32Array.from(g.triVerts) }));
  const p = again.project();
  out.push({ name, vp: Array.from(g.vertProperties), tv: Array.from(g.triVerts), numProp: g.numProp, polys: p.toPolygons(), area: p.area(), numVert: p.numVert(), numContour: p.numContour(), isEmpty: p.isEmpty() });
};
add('cube', Manifold.cube([10, 10, 10]));
add('box_centered', Manifold.cube([20, 7, 3], true));
add('tilted_cube', Manifold.cube([10, 6, 4]).rotate([20, 35, 50]).translate([1, 2, 3]));
add('rot_z', Manifold.cube([10, 6, 4]).rotate([0, 0, 33]));
add('upside_down', Manifold.cube([10, 6, 4]).rotate([180, 0, 0]));
add('cylinder', Manifold.cylinder(10, 4, 4, 12));
add('cylinder_fine', Manifold.cylinder(10, 4, 4, 48));
add('cone', Manifold.cylinder(10, 5, 0, 10));
add('frustum', Manifold.cylinder(10, 3, 6, 9, true));
add('sphere', Manifold.sphere(5, 16));
add('sphere_rotated', Manifold.sphere(5, 24).rotate([30, 40, 50]));
add('extrude_L', Manifold.extrude([[[0, 0], [10, 0], [10, 3], [3, 3], [3, 10], [0, 10]]], 4));
add('extrude_holes', Manifold.extrude([[[0, 0], [20, 0], [20, 20], [0, 20]], [[5, 5], [5, 15], [15, 15], [15, 5]]], 3));
add('extrude_twist', Manifold.extrude([[[0, 0], [10, 0], [10, 4], [0, 4]]], 6, 8, 60, [0.5, 0.5]));
add('extrude_scaled', Manifold.extrude([[[0, 0], [8, 0], [8, 8], [0, 8]]], 5, 0, 0, [0.3, 0.3]));
add('revolve_ring', Manifold.revolve([[[2, 0], [5, 0], [5, 3], [2, 6]]], 10));
add('torus', Manifold.revolve([[[4, 0], [6, 0], [6, 2], [4, 2]]], 16));
add('cube_minus_sphere', Manifold.cube([10, 10, 10], true).subtract(Manifold.sphere(6, 12)));
add('cube_cavity', Manifold.cube([10, 10, 10], true).subtract(Manifold.cube([4, 4, 4], true)));
add('cube_through_hole', Manifold.cube([10, 10, 10], true).subtract(Manifold.cylinder(20, 2, 2, 16, true)));
add('cube_blind_hole', Manifold.cube([10, 10, 10], true).subtract(Manifold.cylinder(6, 2, 2, 16).translate([0, 0, 2])));
add('two_apart', Manifold.cube([4, 4, 4]).add(Manifold.cube([4, 4, 4]).translate([10, 0, 0])));
add('two_overlap', Manifold.cube([6, 6, 6]).add(Manifold.cube([6, 6, 6]).rotate([0, 0, 45]).translate([3, 3, 2])));
add('two_touch_edge', Manifold.cube([4, 4, 4]).add(Manifold.cube([4, 4, 4]).translate([4, 4, 0])));
add('stacked', Manifold.cube([10, 10, 2]).add(Manifold.cube([4, 4, 6]).translate([3, 3, 2])));
add('arch', Manifold.cube([20, 6, 10]).subtract(Manifold.cylinder(8, 4, 4, 24).rotate([90, 0, 0]).translate([10, 7, 0])));
add('hull_pts', Manifold.hull([[0, 0, 0], [5, 1, 0], [2, 6, 1], [1, 2, 7], [4, 3, 3]]));
add('thin', Manifold.cube([30, 30, 0.5]));
add('sphere_union_sphere', Manifold.sphere(4, 20).add(Manifold.sphere(4, 20).translate([5, 0, 1])));
add('bolt', Manifold.cylinder(3, 6, 6, 6).add(Manifold.cylinder(14, 3, 3, 24).translate([0, 0, 3])));
add('gear', Manifold.extrude([Array.from({ length: 24 }, (_, i) => { const a = (i / 24) * 2 * Math.PI, r = i % 2 ? 5 : 7; return [r * Math.cos(a), r * Math.sin(a)]; })], 3));
add('empty', Manifold.cube([1, 1, 1]).intersect(Manifold.cube([1, 1, 1]).translate([5, 5, 5])));
let seed = 777;
const rnd = () => { seed = (seed * 1664525 + 1013904223) % 4294967296; return seed / 4294967296; };
for (let k = 0; k < 24; k++) {
  const sc = 4 + 12 * rnd();
  const v = [[0, 0, 0], [sc, 0, 0], [sc * rnd(), sc * (0.3 + rnd()), 0], [sc * rnd(), sc * rnd(), sc * (0.3 + rnd())]];
  const vp = v.flat().map((x) => Math.fround(x));
  const m = new Manifold(new Mesh({ numProp: 3, vertProperties: Float32Array.from(vp), triVerts: Uint32Array.from([0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3]) }));
  if (m.status() !== 'NoError' || m.volume() < 0) continue;
  add(`tetra${k}`, m.rotate([rnd() * 90, rnd() * 90, rnd() * 360]));
}
// random unions of rotated boxes: silhouettes with several touching and crossing outlines
for (let k = 0; k < 12; k++) {
  let m = Manifold.cube([3 + 5 * rnd(), 3 + 5 * rnd(), 2 + 4 * rnd()], true);
  for (let j = 0; j < 3; j++) m = m.add(Manifold.cube([2 + 5 * rnd(), 2 + 5 * rnd(), 2 + 4 * rnd()], true).rotate([rnd() * 60, rnd() * 60, rnd() * 180]).translate([4 * rnd() - 2, 4 * rnd() - 2, 4 * rnd() - 2]));
  add(`union${k}`, m);
}
console.log(JSON.stringify(out));
