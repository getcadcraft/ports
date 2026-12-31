// Node oracle for outline-svg.js (0.17.0): fromLoops (+ faces.js loopCircles), fromSketch (lines, arcs, circles, splines, conics,
// ellipses, text loops and strokes), faceWithMiddles, topLoops (on the real manifold-3d wasm), withBridges, svgText, dxfParts, chain.
//   node tests/oracle_js/outline_svg.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/outline_svg_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const manUrl = pathToFileURL(path.resolve(process.argv[3] || 'manifold.js')).href;
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const W = await import(manUrl);
const M = await W.default(); M.setup();
const O = await import(url('outline-svg.js'));
const F = await import(url('faces.js'));
const V = await import(url('vec.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && (e.code || e.message)), width: e && e.width, at: J(e && e.at) }; } };
const cases = [];
const K = (op, input, fn) => cases.push({ op, input: J(input), out: run(fn) });

const poly = (c, r, n, a0 = 0) => Array.from({ length: n }, (_, i) => [c[0] + r * Math.cos(a0 + 2 * Math.PI * i / n), c[1] + r * Math.sin(a0 + 2 * Math.PI * i / n)]);
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const cyl = (o, d, r) => ({ type: 'cylinder', axis: { o, d }, r });
const front = V.BASE_PLANES.front;
const frameJ = (f) => ({ o: f.o, x: f.x, y: f.y, n: f.n });

// ---- fromLoops
const rounded = [];
{ const R = 3, W2 = 20, H = 12; // rounded rectangle: arcs of 12 steps at each corner
  const corners = [[W2 - R, R, -Math.PI / 2], [W2 - R, H - R, 0], [R, H - R, Math.PI / 2], [R, R, Math.PI]];
  for (const [cx, cy, a] of corners) for (let k = 0; k <= 12; k++) rounded.push([cx + R * Math.cos(a + (Math.PI / 2) * k / 12), cy + R * Math.sin(a + (Math.PI / 2) * k / 12)]); }
const fl = [
  ['rect', [rect(0, 0, 10, 6)], []],
  ['circle', [poly([2, 3], 5, 48)], [cyl([2, 3, 0], [0, 0, 1], 5)]],
  ['circle-reversed', [poly([2, 3], 5, 48).reverse()], [cyl([2, 3, 0], [0, 0, -1], 5)]],
  ['rounded', [rounded], [cyl([17, 3, 0], [0, 0, 1], 3), cyl([17, 9, 0], [0, 0, 1], 3), cyl([3, 9, 0], [0, 0, 1], 3), cyl([3, 3, 0], [0, 0, 1], 3)]],
  ['plate-hole', [rect(-10, -10, 10, 10), poly([0, 0], 4, 32).reverse()], [cyl([0, 0, 5], [0, 0, 1], 4)]],
  ['d-shape', [[...poly([0, 0], 5, 24, -Math.PI / 2).slice(0, 13), [0, 5]]], [cyl([0, 0, 0], [0, 0, 1], 5)]],
  ['slanted-cylinder', [poly([0, 0], 5, 48)], [cyl([0, 0, 0], [1, 0, 0], 5)]],
  ['short-loop', [[[0, 0], [1, 0], [1, 1]]], []],
  ['empty', [], []],
  ['no-faces', [poly([0, 0], 5, 48)], null],
  ['bad-cyl', [poly([0, 0], 5, 48)], [null, { type: 'cylinder' }, cyl([0, 0, 0], [0, 0, 1], 0), cyl([0, 0, 0], [0, 0, 1], -2), { type: 'plane' }]],
];
for (const [name, loops, faces] of fl) {
  K('fromLoops', { name, frame: frameJ(front), loops, faces }, () => O.fromLoops(front, loops, faces));
  K('loopCircles', { name, frame: frameJ(front), loops, faces }, () => F.loopCircles(front, loops, faces));
}

// ---- fromSketch
const P = (id, x, y) => ({ id, type: 'point', x, y });
const skA = { entities: [P('p1', 0, 0), P('p2', 10, 0), P('p3', 10, 5), P('p4', 0, 5), P('p5', 4, 2.5), P('p6', 20, 0), P('p7', 25, 0), P('p8', 20, 5), P('p9', 30, 30),
  { id: 'l1', type: 'line', p1: 'p1', p2: 'p2' }, { id: 'l2', type: 'line', p1: 'p2', p2: 'p3' }, { id: 'l3', type: 'line', p1: 'p4', p2: 'p3' }, { id: 'l4', type: 'line', p1: 'p4', p2: 'p1' },
  { id: 'c1', type: 'circle', c: 'p5', r: 1.5 }, { id: 'c2', type: 'circle', c: 'p5', r: 0.5, construction: true },
  { id: 'a1', type: 'arc', c: 'p6', s: 'p7', e: 'p8' }, { id: 'l5', type: 'line', p1: 'p1', p2: 'p9', construction: true }] };
const skB = { entities: [P('s1', 0, 0), P('s2', 6, 4), P('s3', 12, -1), P('s4', 18, 3), P('s5', 24, 0),
  P('k1', 0, 20), P('k2', 5, 25), P('k3', 10, 20), P('k4', 5, 15),
  P('o0', 0, 40), P('o1', 20, 40), P('oa', 10, 50), P('e1', 50, 0), P('e2', 60, 0), P('e3', 50, 4), P('e4', 62, 6),
  P('f1', 0, 60), P('f2', 3, 63), P('f3', 5, 65), P('f4', 8, 63),
  { id: 'sp1', type: 'spline', kind: 'fit', pts: ['s1', 's2', 's3', 's4', 's5'] },
  { id: 'sp2', type: 'spline', kind: 'fit', closed: true, pts: ['k1', 'k2', 'k3', 'k4'] },
  { id: 'sp3', type: 'spline', kind: 'control', pts: ['f1', 'f2', 'f3', 'f4'] },
  { id: 'cn1', type: 'conic', p0: 'o0', p1: 'o1', a: 'oa', rho: 0.4 }, { id: 'cn2', type: 'conic', p0: 'o0', p1: 'o1', a: 'oa', rho: 0.5 }, { id: 'cn3', type: 'conic', p0: 'o0', p1: 'o0', a: 'oa', rho: 0.4 },
  { id: 'el1', type: 'ellipse', c: 'e1', m: 'e2', r: 4 }, { id: 'el2', type: 'ellipse', c: 'e1', m: 'e3', r: 9, s: 'e2', e: 'e4' }, { id: 'el3', type: 'ellipse', c: 'e1', m: 'e2', r: 0 }] };
const textRec = { id: 't1', font: 'sans', x: 100, y: 100, angle: 30, loops: [[0, 0, 4, 0, 4, 6, 0, 6], [1, 1, 3, 1, 3, 5, 1, 5]] };
const strokeRec = { id: 't2', font: 'single', x: 200, y: 10, angle: -45, strokes: [[0, 0, 5, 5, 10, 0], [1, 1, 2, 2]] };
const skC = { ...skA, texts: [textRec, strokeRec] };
const skD = { entities: [] };
for (const [name, sk] of [['lines-arcs-circles', skA], ['curves', skB], ['with-texts', skC], ['empty', skD]]) K('fromSketch', { name, sk }, () => O.fromSketch(sk));

// ---- chain
const L = (a, b) => ({ k: 'line', a, b });
K('chain', { segs: [L([0, 0], [1, 0]), L([1, 1], [1, 0]), L([0, 0], [0, 1]), L([0, 1], [1, 1]), L([5, 5], [6, 5]), L([6, 5], [6, 6]), L([9, 9], [9, 9])], tol: 1e-6 }, () => O.chain([L([0, 0], [1, 0]), L([1, 1], [1, 0]), L([0, 0], [0, 1]), L([0, 1], [1, 1]), L([5, 5], [6, 5]), L([6, 5], [6, 6]), L([9, 9], [9, 9])], 1e-6));
K('chain', { segs: [L([0, 0], [1, 0]), L([1.0000005, 0], [2, 0])], tol: 1e-6 }, () => O.chain([L([0, 0], [1, 0]), L([1.0000005, 0], [2, 0])]));
K('chain', { segs: [], tol: 1e-6 }, () => O.chain([]));

// ---- meshes
const meshOf = (tris) => {   // vertices shared between triangles (planarGroups joins triangles by shared edges)
  const pos = [], idx = [], at = new Map();
  for (const t of tris) for (const p of t) { const k = p.join(','); if (!at.has(k)) { at.set(k, pos.length / 3); pos.push(...p); } idx.push(at.get(k)); }
  return { positions: Float32Array.from(pos), indices: Uint32Array.from(idx) };
};
const upTri = (a, b, c, y) => {   // a, b, c in (x, z), wound so that the normal is +Y
  const p = [a, b, c].map(([x, z]) => [x, y, z]);
  const ny = (p[1][2] - p[0][2]) * (p[2][0] - p[0][0]) - (p[1][0] - p[0][0]) * (p[2][2] - p[0][2]);
  return ny > 0 ? [p[0], p[1], p[2]] : [p[0], p[2], p[1]];
};
const quad = (a, b, c, d, y) => [upTri(a, b, c, y), upTri(a, c, d, y)];
const frameQuads = (ro, ri, y) => { // square ring between half-sizes ro and ri
  const o = [[-ro, -ro], [ro, -ro], [ro, ro], [-ro, ro]], i = [[-ri, -ri], [ri, -ri], [ri, ri], [-ri, ri]], t = [];
  for (let k = 0; k < 4; k++) t.push(...quad(o[k], o[(k + 1) % 4], i[(k + 1) % 4], i[k], y));
  return t;
};
const plate = [...frameQuads(10, 6, 2), ...quad([-3, -3], [3, -3], [3, 3], [-3, 3], 2)];   // ring + a middle island, same plane
const plate2 = [...frameQuads(10, 6, 2), ...frameQuads(3, 1, 2), ...quad([-1, -1], [1, -1], [1, 1], [-1, 1], 2)];   // ring, ring in it, island in that
const solidish = [...frameQuads(10, 6, 2), ...quad([-20, -20], [-12, -20], [-12, -12], [-20, -12], 2), ...quad([-8, 12], [8, 12], [8, 14], [-8, 14], 2)];
for (const [name, tris] of [['ring-island', plate], ['ring-ring-island', plate2], ['ring-and-pieces', solidish]]) {
  const mesh = meshOf(tris);
  const groups = F.planarGroups(mesh).groups;
  const gs = groups.map((g) => ({ n: g.n, d: g.d, tris: g.tris.length }));
  K('groups', { name, tris }, () => gs);
  groups.forEach((g, i) => K('faceWithMiddles', { name, tris, i }, () => { const r = O.faceWithMiddles(mesh, groups, i); return { frame: frameJ(r.frame), loops: r.loops }; }));
  K('faceWithMiddles', { name, tris, i: 99 }, () => O.faceWithMiddles(mesh, groups, 99));
  // topLoops: summarised, loops are compared as sets
  K('topLoops', { name, tris }, () => O.topLoops(M, mesh).map((l) => ({ n: l.length, area: F.areaOf ? 0 : 0, pts: l })));
}
K('topLoops', { name: 'empty', tris: [] }, () => O.topLoops(M, meshOf([])));

// ---- withBridges / svgText / dxfParts on outlines
const outlineOf = (loops, faces = []) => O.fromLoops(front, loops, faces);
const O1 = outlineOf([rect(-20, -10, 20, 10), poly([0, 0], 4, 40).reverse()], [cyl([0, 0, 0], [0, 0, 1], 4)]);
const O2 = outlineOf([rect(-20, -20, 20, 20), rect(-12, -12, 12, 12).reverse(), rect(-6, -6, 6, 6)]);
const O3 = outlineOf([rect(-20, -20, 20, 20), poly([0, 0], 12, 48).reverse(), poly([0, 0], 6, 48)], [cyl([0, 0, 0], [0, 0, 1], 12), cyl([0, 0, 0], [0, 0, 1], 6)]);
const O4 = O.fromSketch(skA), O5 = O.fromSketch(skB), O6 = O.fromSketch(skC);
const O7 = { loops: [{ closed: true, segs: [{ k: 'arc', c: [0, 0], r: 10, a0: 0, sweep: 2 * Math.PI }] }, { closed: true, segs: [{ k: 'arc', c: [0, 0], r: 5, a0: 1, sweep: -2 * Math.PI }] }, { closed: false, segs: [L([1, 1], [2, 2])] }, { closed: false, segs: [L([30, 30], [31, 31])] }] };
const O8 = { loops: [{ closed: true, segs: [{ k: 'arc', c: [0, 0], r: 10, a0: 0, sweep: 4.5 }, { k: 'bez', P: [[10 * Math.cos(4.5), 10 * Math.sin(4.5)], [-5, -12], [5, -14], [10, 0]] }] }] };
const ols = { plain: O1, 'rect-middle': O2, 'ring-island': O3, sketch: O4, curves: O5, texts: O6, circles: O7, 'arc-bez': O8, empty: { loops: [] } };
const bridgeSets = [null, { count: 2, width: 1.5 }, { count: 3, width: 2 }, { count: 1, width: 0.8 }, { count: 0.4, width: 2 }, { count: 2, width: 0 }, { count: 4, width: 30 }, { count: 2, width: 3 }];
for (const [name, o] of Object.entries(ols)) {
  for (const b of bridgeSets) {
    K('withBridges', { name, outline: o, bridges: b }, () => { const r = O.withBridges(o, b); return { ...r, bounds: r.paths.length ? O.boundsOf(r.paths) : null }; });
  }
  const r = (() => { try { return O.withBridges(o, name === 'plain' || name === 'ring-island' || name === 'rect-middle' ? { count: 2, width: 1.5 } : null); } catch { return null; } })();
  if (r) {
    K('svgText', { name, paths: r.paths, title: 'A <b> & "q" \u0001 \u0008x' }, () => O.svgText(r.paths, { title: 'A <b> & "q" \u0001 \u0008x' }));
    K('dxfParts', { name, paths: r.paths }, () => O.dxfParts(r.paths));
  }
}
K('svgText', { name: 'none', paths: [], title: '' }, () => O.svgText([], { title: '' }));
K('boundsOf', { paths: [] }, () => O.boundsOf([]));
console.log(JSON.stringify(cases));
