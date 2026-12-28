// Writes tests/cs_hull.json: the convex hull of point sets, as the manifold-3d 3.5.4 wasm's CrossSection.hull gives them.
//   node tests/cs_hull_oracle.mjs <path to manifold-3d/manifold.js> > tests/cs_hull.json
const man = process.argv[2];
if (!man) { console.error('usage: node cs_hull_oracle.mjs <path to manifold-3d/manifold.js>'); process.exit(2); }
const M = await (await import(man.startsWith('/') ? 'file://' + man : man)).default();
M.setup();
let seed = 12345;
const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const cases = [];
const add = (name, loops) => {
  const cs = new M.CrossSection(loops, 'Positive');
  const hullOf = (list) => M.CrossSection.hull(list).toPolygons().map((l) => l.map((q) => [q[0], q[1]]));
  cases.push({ name, loops: cs.toPolygons(), hull: hullOf([cs]) });
};
add('square', [[[0, 0], [4, 0], [4, 3], [0, 3]]]);
add('square_mid', [[[0, 0], [2, 0], [4, 0], [4, 3], [2, 3], [0, 3]]]);
add('notch', [[[0, 0], [4, 0], [2, 1], [4, 3], [0, 3]]]);
add('two', [[[0, 0], [1, 0], [1, 1], [0, 1]], [[5, 5], [6, 5], [6, 6], [5, 6]]]);
add('tri', [[[0, 0], [10, 0], [0, 7]]]);
add('arc', [Array.from({ length: 24 }, (_, i) => [5 * Math.cos(i / 24 * Math.PI * 2), 5 * Math.sin(i / 24 * Math.PI * 2)])]);
add('arc_half', [Array.from({ length: 13 }, (_, i) => [5 * Math.cos(i / 24 * Math.PI * 2), 5 * Math.sin(i / 24 * Math.PI * 2)])]);
for (let k = 0; k < 40; k++) {
  const n = 3 + Math.floor(rnd() * 12);
  const pts = Array.from({ length: n }, () => [Math.round(rnd() * 40) / 4, Math.round(rnd() * 40) / 4]);
  // a polygon through the points in angular order about the centre (simple), so it survives the union
  const c = pts.reduce((s, p) => [s[0] + p[0] / n, s[1] + p[1] / n], [0, 0]);
  pts.sort((a, b) => Math.atan2(a[1] - c[1], a[0] - c[0]) - Math.atan2(b[1] - c[1], b[0] - c[0]));
  add('rand' + k, [pts]);
}
console.log(JSON.stringify({ cases }));
