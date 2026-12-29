// Oracle for select-rules.js and select-chain.js (0.17.0): parseRule trees and errors, faceIndicesOf / edgeIndicesOf / selectFaces / selectEdges /
// applyRules / hasRules on several bodies, turnAngles, tangentEdges, tangentFaces, loopEdges, sharpEdges.
//   node tests/select_rules_oracle.mjs <app dir> tests/data/select_rules_oracle.json
import { setup } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp } = S;
const R = await imp('select-rules.js');
const C = await imp('select-chain.js');

// ---- bodies (y up). A box w x h x d with a vertical hole of radius r, a sphere-ish "other" face and an optional top chamfer
const line = (a, b, A, B) => ({ faces: [A, B], a, b, len: Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]), type: 'line', at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2] });
function box(w, h, d, r) {
  const faces = [
    { name: 'top', type: 'plane', n: [0, 1, 0], at: [w / 2, h, d / 2], o: [0, h, 0], area: w * d - Math.PI * r * r },
    { name: 'bottom', type: 'plane', n: [0, -1, 0], at: [w / 2, 0, d / 2], o: [0, 0, 0], area: w * d - Math.PI * r * r },
    { name: 'left', type: 'plane', n: [-1, 0, 0], at: [0, h / 2, d / 2], o: [0, 0, 0], area: h * d },
    { name: 'right', type: 'plane', n: [1, 0, 0], at: [w, h / 2, d / 2], o: [w, 0, 0], area: h * d },
    { name: 'front', type: 'plane', n: [0, 0, -1], at: [w / 2, h / 2, 0], o: [0, 0, 0], area: h * w },
    { name: 'back', type: 'plane', n: [0, 0, 1], at: [w / 2, h / 2, d], o: [0, 0, d], area: h * w },
  ];
  if (r) faces.push({ name: 'hole', type: 'cylinder', axis: { o: [w / 2, 0, d / 2], d: [0, 1, 0] }, r, area: 2 * Math.PI * r * h, at: [w / 2 + r, h / 2, d / 2] });
  const P = (x, y, z) => [x, y, z];
  const edges = [
    line(P(0, h, 0), P(w, h, 0), 'top', 'front'), line(P(w, h, 0), P(w, h, d), 'top', 'right'), line(P(w, h, d), P(0, h, d), 'top', 'back'), line(P(0, h, d), P(0, h, 0), 'top', 'left'),
    line(P(0, 0, 0), P(w, 0, 0), 'bottom', 'front'), line(P(w, 0, 0), P(w, 0, d), 'bottom', 'right'), line(P(w, 0, d), P(0, 0, d), 'bottom', 'back'), line(P(0, 0, d), P(0, 0, 0), 'bottom', 'left'),
    line(P(0, 0, 0), P(0, h, 0), 'left', 'front'), line(P(w, 0, 0), P(w, h, 0), 'right', 'front'), line(P(w, 0, d), P(w, h, d), 'right', 'back'), line(P(0, 0, d), P(0, h, d), 'left', 'back'),
  ];
  if (r) for (const y of [0, h]) { const c = [w / 2, y, d / 2]; edges.push({ faces: [y ? 'top' : 'bottom', 'hole'], a: [w / 2 + r, y, d / 2], b: [w / 2 + r, y, d / 2], len: 2 * Math.PI * r, type: 'circle', circ: { c, n: [0, 1, 0], r }, at: [w / 2 - r, y, d / 2] }); }
  return { faces, edges };
}
// an L-shaped block (concave edge), x-z profile: (0,0) (20,0) (20,10) (10,10) (10,20) (0,20), height 5
function lblock() {
  const pr = [[0, 0], [20, 0], [20, 10], [10, 10], [10, 20], [0, 20]], h = 5, n = pr.length;
  const faces = [{ name: 'top', type: 'plane', n: [0, 1, 0], at: [8, h, 8], o: [0, h, 0], area: 300 }, { name: 'bottom', type: 'plane', n: [0, -1, 0], at: [8, 0, 8], o: [0, 0, 0], area: 300 }];
  const edges = [];
  for (let i = 0; i < n; i++) {
    const a = pr[i], b = pr[(i + 1) % n], dx = b[0] - a[0], dz = b[1] - a[1], l = Math.hypot(dx, dz);
    faces.push({ name: 's' + i, type: 'plane', n: [dz / l, 0, -dx / l], at: [(a[0] + b[0]) / 2, h / 2, (a[1] + b[1]) / 2], o: [a[0], 0, a[1]], area: l * h });
    edges.push(line([a[0], h, a[1]], [b[0], h, b[1]], 'top', 's' + i), line([a[0], 0, a[1]], [b[0], 0, b[1]], 'bottom', 's' + i), line([a[0], 0, a[1]], [a[0], h, a[1]], 's' + i, 's' + ((i + n - 1) % n)));
  }
  return { faces, edges };
}
// a cylinder-with-fillet body with a mesh: top plane (y=2), side wall (y 0..1), fillet band (y 1..2), bottom plane; tangent & sharp edges
function round() {
  const seg = 16, pos = [], idx = [], tri = [], R0 = 2;
  const ring = (y) => { for (let k = 0; k < seg; k++) { const a = 2 * Math.PI * k / seg; pos.push(R0 * Math.cos(a), y, R0 * Math.sin(a)); } };
  ring(0); ring(1); ring(2);
  const band = (r0, r1, f) => { for (let k = 0; k < seg; k++) { const a = r0 * seg + k, b = r0 * seg + (k + 1) % seg, c = r1 * seg + k, d = r1 * seg + (k + 1) % seg; idx.push(a, b, c, b, d, c); tri.push(f, f); } };
  // outward normals: (a,b,c) winding -> cross
  band(0, 1, 1); band(1, 2, 2);
  const faces = [
    { name: 'top', type: 'plane', n: [0, 1, 0], at: [0, 2, 0], o: [0, 2, 0], area: 12.5 }, { name: 'wall', type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 1, 0] }, r: 2, area: 12, at: [2, 0.5, 0] },
    { name: 'band', type: 'torus', area: 12, at: [2, 1.5, 0] }, { name: 'bottom', type: 'plane', n: [0, -1, 0], at: [0, 0, 0], o: [0, 0, 0], area: 12.5 },
  ];
  const circ = (y, A, B) => ({ faces: [A, B], a: [R0, y, 0], b: [R0, y, 0], len: 2 * Math.PI * R0, type: 'circle', circ: { c: [0, y, 0], n: [0, 1, 0], r: R0 }, at: [-R0, y, 0] });
  return { faces, edges: [circ(2, 'top', 'band'), circ(1, 'band', 'wall'), circ(0, 'wall', 'bottom')], mesh: { positions: pos, indices: idx }, triFace: tri };
}
const bodies = { box: box(10, 20, 30, 0), hole: box(10, 20, 30, 3), l: lblock(), round: round(), empty: { faces: [], edges: [] } };
const tilted = box(10, 20, 30, 0); tilted.faces[0].n = [0, 0.9999, 0.0141]; tilted.faces[2].n = [-0.99999, 0.004, 0]; bodies.tilted = tilted;

const faceRules = ['top', 'bottom', 'sides', 'TOP', 'top along x', 'bottom along z', 'sides along x', 'sides along y', 'facing +x', 'facing -x', 'facing y', 'facing -z', 'flat', 'round', 'largest', 'smallest', 'at y = 20', 'at x = 0', 'at z=30', 'at y = -5',
  'area > 500', 'area < 500', 'area>0', 'area > 6e2', 'beside top', 'beside largest', 'beside round', 'beside not flat', 'beside (top or bottom)', 'top and round', 'top or round', 'not top', 'not not top', 'flat and not (top or bottom)', 'top or bottom and sides',
  '(top)', '((top or bottom) and flat)', 'sides and not round', 'largest or smallest', '  top  ', 'top\tand\nflat',
  '', '   ', 'top and', 'and top', 'top top', 'bogus', 'vertical', 'of top', 'at y', 'at y > 3', 'at q = 3', 'at y = ', 'area = 3', 'area', 'area >', 'area > x', 'facing', 'facing q', 'facing + ', 'sides along', 'sides along q', '(top', 'top)', '()', 'not', 'top @', 'top #1', 'top 5', '5', '-', '+3', 'area > -5', 'area > +5', 'area > - 5', 'area > --5', 'area > .5', 'area > 5.', 'area > 5e', 'area > 1e400', 'area > 0x10',
  'sharp', 'tangent', 'top ¬', 'tøp', 'at y = 1e-7', 'beside', 'beside beside top', 'facing x and facing -x', 'sides along x and top along x'];
const edgeRules = ['vertical', 'horizontal', 'parallel x', 'parallel y', 'parallel z', 'round', 'round radius = 3', 'round radius < 4', 'round radius > 4', 'round radius', 'straight', 'length > 20', 'length < 20', 'length>25', 'of top', 'of top and not round', 'of bottom or of top', 'of (top and flat)', 'of not top', 'of sides',
  'outer', 'inner', 'convex', 'concave', 'convex or concave', 'sharp', 'sharp > 45', 'sharp < 45', 'sharp > 89.9', 'sharp < 1', 'sharp = 3', 'sharp >', 'sharp > x', 'tangent', 'not tangent', 'tangent and round', 'sharp and not round', 'vertical and of left', 'horizontal and not of top', 'round and inner', 'straight and outer',
  '', 'top', 'vertical and', 'of', 'of bogus', 'parallel', 'parallel w', 'length', 'length = 5', 'length > ', 'round radius =', 'round radius = x', 'round radius radius', '(vertical', 'vertical)', 'vertical vertical', 'VERTICAL', 'beside top', 'facing x', '@', 'of top)'];
const ups = [undefined, 'y', 'x', 'z', 'q', ''];
for (const [bn, body] of Object.entries(bodies)) {
  for (const rule of faceRules) for (const up of (bn === 'box' || bn === 'l' ? ups : [undefined])) { const o = up === undefined ? {} : { up }; run('faceIndicesOf', { body: bn, rule, opts: o }, () => R.faceIndicesOf(body, rule, o)); }
  for (const rule of edgeRules) for (const up of (bn === 'box' || bn === 'l' ? ups : [undefined])) { const o = up === undefined ? {} : { up }; run('edgeIndicesOf', { body: bn, rule, opts: o }, () => R.edgeIndicesOf(body, rule, o)); }
}
// the tree the parser makes (and its errors)
for (const [rule, kind] of [...faceRules.map((r) => [r, 'faces']), ...edgeRules.map((r) => [r, 'edges'])]) run('parseRule', { rule, kind }, () => R.parseRule(rule, kind));
// body refusals
for (const b of [null, undefined, {}, { faces: [] }, { edges: [] }, { faces: 'x', edges: [] }, { faces: [], edges: [] }]) { run('faceIndicesOf', { body: 'raw', raw: b, rule: 'top' }, () => R.faceIndicesOf(b, 'top')); }
// references
for (const bn of ['box', 'hole', 'l', 'round']) {
  for (const rule of ['top', 'sides', 'largest', 'at z = 0']) run('selectFaces', { body: bn, rule }, () => R.selectFaces(bodies[bn], rule));
  for (const rule of ['vertical', 'round', 'of top', 'sharp', 'tangent', 'convex']) run('selectEdges', { body: bn, rule }, () => R.selectEdges(bodies[bn], rule));
}
const feats = [{ type: 'fillet', edgeRule: 'vertical', r: 1 }, { type: 'fillet', edgeRule: 'vertical', edges: [{ faces: ['a', 'b'] }] }, { type: 'shell', faceRule: 'top' }, { type: 'x', edgeRule: 'round', faceRule: 'sides' }, { type: 'x', edgeRule: 'bogus' }, { type: 'x', faceRule: 'top and bottom' },
  { type: 'x', edgeRule: 'of top and of bottom and vertical' }, { type: 'x', edgeRule: 5 }, { type: 'x', faceRule: null }, { type: 'x' }, { type: 'x', faceRule: 'round', faces: [{ name: 'q' }] }];
for (const f of feats) { for (const bn of ['hole', 'box']) run('applyRules', { body: bn, f }, () => R.applyRules(f, bodies[bn])); run('hasRules', f, () => R.hasRules(f)); }
for (const v of [null, undefined, 0, 'x', { edgeRule: 'a' }, { faceRule: 1 }]) run('hasRules', v, () => R.hasRules(v));
// select-chain
const enc = (a) => ({ angles: Array.from(a), exact: Array.from({ length: a.length }, (_, i) => !!a.exact?.[i]) });
for (const [bn, body] of Object.entries(bodies)) {
  run('turnAngles', { body: bn }, () => enc(C.turnAngles(body)));
  for (let i = 0; i < body.edges.length + 1; i++) { run('tangentEdges', { body: bn, i }, () => C.tangentEdges(body, i)); run('loopEdges', { body: bn, i }, () => C.loopEdges(body, i)); }
  for (let i = 0; i < body.faces.length + 1; i++) run('tangentFaces', { body: bn, i }, () => C.tangentFaces(body, i));
  for (const m of [0, 30, 89, 91]) run('sharpEdges', { body: bn, m }, () => C.sharpEdges(body, m));
  run('sharpEdges', { body: bn, m: 10, only: [0, 1, 2] }, () => C.sharpEdges(body, 10, new Set([0, 1, 2])));
}
run('tangentEdges', { body: 'hole', i: 12, tolDeg: 90 }, () => C.tangentEdges(bodies.hole, 12, { tolDeg: 90 }));
run('tangentEdges', { body: 'l', i: 3, tolDeg: 0.001 }, () => C.tangentEdges(bodies.l, 3, { tolDeg: 0.001 }));
run('loopEdges', { body: 'hole', i: 12, face: 'hole' }, () => C.loopEdges(bodies.hole, 12, { face: 'hole' }));
run('loopEdges', { body: 'hole', i: 12, face: 'top' }, () => C.loopEdges(bodies.hole, 12, { face: 'top' }));
run('loopEdges', { body: 'hole', i: 0, face: 'bottom' }, () => C.loopEdges(bodies.hole, 0, { face: 'bottom' }));
run('loopEdges', { body: 'l', i: 0, face: 'zz' }, () => C.loopEdges(bodies.l, 0, { face: 'zz' }));
// the bodies themselves are saved with the cases (small)
const { writeFileSync } = await import('node:fs');
S.save();
writeFileSync(process.argv[3].replace(/\.json$/, '_bodies.json'), JSON.stringify(bodies));
