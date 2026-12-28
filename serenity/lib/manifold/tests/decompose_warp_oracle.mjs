// The Node oracle for cc-manifold's `Manifold::decompose` and `Manifold::warp` (manifold-3d 3.5.4 wasm):
//   node tests/decompose_warp_oracle.mjs <path to manifold-3d/manifold.js> > tests/decompose_warp.json
// decompose: the pieces of a mesh, each as it comes out and moved by a translation that shows the double-precision
// positions (the pieces keep them); warp: the mesh a warped solid comes out as (the vertices sorted again).
const manArg = process.argv[2];
if (!manArg) { console.error('usage: node decompose_warp_oracle.mjs <path to manifold-3d/manifold.js>'); process.exit(2); }
const M = await (await (await import(manArg.startsWith('/') ? new URL('file://' + manArg).href : manArg)).default)();
M.setup();
const { Manifold } = M;
const meshOf = (m) => { const g = m.getMesh(); return { vp: Array.from(g.vertProperties), tv: Array.from(g.triVerts) }; };
const out = { decompose: [], warp: [] };
const X = 54.523893421169305;
const cut = (dx, dy) => Manifold.cube([100, 50, 2]).subtract(Manifold.cube([60, 60, 10]).translate([X - 60 + dx, -5 + dy, -4]));
const solids = {
  cut_plane: [cut(0, 0), [-54, 0, 0]],
  cut_plane2: [cut(0.3, 0.1), [-54.8, 0, 0]],
  three: [Manifold.cube([4, 4, 4]).add(Manifold.cube([4, 4, 4]).translate([10.123456789012, 0, 0])).add(Manifold.cube([2, 2, 2]).translate([0, 20.3333333333, 0.7777777777])), [-10, -20, 0]],
  frame: [Manifold.cube([10, 10, 3]).subtract(Manifold.cube([6, 6, 5]).translate([2.0000001, 2, -1])).add(Manifold.cube([1, 1, 1]).translate([4.3333333333, 4.7777777777, 0.5])), [-4, -4, 0]],
  one: [Manifold.cube([3, 3, 3]).translate([0.123456789, 0.5, 0.25]), [-0.1, 0, 0]],
};
for (const [name, [m, shift]] of Object.entries(solids)) {
  const pieces = m.decompose();
  out.decompose.push({ name, shift, vp: meshOf(m).vp, tv: meshOf(m).tv, pieces: pieces.map((p) => ({ plain: meshOf(p), moved: meshOf(p.translate(shift)) })) });
}
const f = (p) => { p[0] = p[0] + 0.01 * p[0] * p[2]; p[1] = p[1] * 1.1; p[2] = p[2] + 0.02 * p[0] * p[0]; };
const warps = {
  cut: cut(0.3, 0.1).refineToLength(5),
  frame: solids.frame[0],
  cube: Manifold.cube([2, 3, 4]),
  tilted: Manifold.cube([2, 3, 4]).rotate([10, 20, 30]).translate([1, 1, 1]),
};
for (const [name, m] of Object.entries(warps)) out.warp.push({ name, vp: meshOf(m).vp, tv: meshOf(m).tv, want: meshOf(m.warp(f)) });
console.log(JSON.stringify(out));
