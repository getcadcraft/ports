// The Node oracle for cc-manifold's `Manifold::refine_to_length` (manifold-3d 3.5.4 wasm):
//   node tests/refine_oracle.mjs <path to manifold-3d/manifold.js> > tests/refine.json
// Each case is an input mesh (as the wasm hands it out), the length, and the mesh `refineToLength(length)` returns
// (positions, triangles, face ids, runs). The Rust test `tests/refine.rs` builds the input from the same mesh and compares.
const manArg = process.argv[2];
if (!manArg) { console.error('usage: node refine_oracle.mjs <path to manifold-3d/manifold.js>'); process.exit(2); }
const M = await (await (await import(manArg.startsWith('/') ? new URL('file://' + manArg).href : manArg)).default)();
M.setup();
const { Manifold, Mesh } = M;
const meshOf = (m) => { const g = m.getMesh(); return { vp: Array.from(g.vertProperties), tv: Array.from(g.triVerts), face: g.faceID ? Array.from(g.faceID) : [], runIndex: Array.from(g.runIndex), nv: g.vertProperties.length / g.numProp, np: g.numProp }; };
const out = [];
const add = (name, m, lengths) => {
  const input = meshOf(m);
  for (const length of lengths) {
    const mm = new Manifold(new Mesh({ numProp: 3, vertProperties: Float32Array.from(input.vp), triVerts: Uint32Array.from(input.tv) }));
    out.push({ name: `${name}@${length}`, vp: input.vp, tv: input.tv, length, want: meshOf(mm.refineToLength(length)) });
  }
};
add('cube', Manifold.cube([10, 10, 10]), [100, 10, 5, 3, 4.99, 2.5]);
add('box', Manifold.cube([20, 7, 3], true), [4, 2.2]);
add('tilted', Manifold.cube([10, 6, 4]).rotate([20, 35, 50]).translate([1, 2, 3]), [3, 1.7]);
add('cylinder', Manifold.cylinder(10, 4, 4, 12), [3, 1.5]);
add('cone', Manifold.cylinder(10, 5, 0, 10), [2.5]);
add('sphere', Manifold.sphere(5, 16), [1.2]);
add('extrude_L', Manifold.extrude([[[0, 0], [10, 0], [10, 3], [3, 3], [3, 10], [0, 10]]], 4), [2, 1.3]);
add('extrude_holes', Manifold.extrude([[[0, 0], [20, 0], [20, 20], [0, 20]], [[5, 5], [5, 15], [15, 15], [15, 5]]], 3), [2.5]);
add('cube_minus_sphere', Manifold.cube([10, 10, 10], true).subtract(Manifold.sphere(6, 12)), [2]);
add('two', Manifold.cube([4, 4, 4]).add(Manifold.cube([4, 4, 4]).translate([10, 0, 0])), [1.5]);
add('thin', Manifold.cube([30, 30, 0.5]), [5]);
add('revolve', Manifold.revolve([[[2, 0], [5, 0], [5, 3], [2, 6]]], 10), [1.5]);
// tetrahedra of seeded random corners: every triangle gets its own mix of divisions (the partitions of unequal sides)
let seed = 12345;
const rnd = () => { seed = (seed * 1664525 + 1013904223) % 4294967296; return seed / 4294967296; };
for (let k = 0; k < 24; k++) {
  const sc = 4 + 12 * rnd();
  const v = [[0, 0, 0], [sc, 0, 0], [sc * rnd(), sc * (0.3 + rnd()), 0], [sc * rnd(), sc * rnd(), sc * (0.3 + rnd())]];
  const vp = v.flat().map((x) => Math.fround(x));
  const tv = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3];
  const m = new Manifold(new Mesh({ numProp: 3, vertProperties: Float32Array.from(vp), triVerts: Uint32Array.from(tv) }));
  if (m.status() !== 'NoError' || m.volume() < 0) continue;
  add(`tetra${k}`, m, [1 + 2 * rnd()]);
}
console.log(JSON.stringify(out));
