// CC_APP=<0.17.0 app folder> node ifc_link_oracle.mjs > ifc_link_oracle.json
// Runs the plan geometry of app/ifc-link.js (chain, straighten, area exported; cutSegments, welder, circle, arcOver, edgesFromAbove, doorSwing
// reached through a loader hook): meshes (boxes, cylinders, a sloped roof, an L-shaped extrusion, a triangle soup, degenerate triangles) cut at
// several heights and seen from above, the segments chained / straightened / fitted with arcs, and doors on stub reader objects.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/ifc-link.js')) r.source = String(r.source)+'\\nexport { cutSegments, welder, circle, arcOver, edgesFromAbove, doorSwing };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const L = await import(A + '/ifc-link.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const out = {};
// ---- meshes
const prism = (poly, z0, z1) => { // closed prism over a convex-or-simple polygon fan from vertex 0 (convex only)
  const n = poly.length, P = [], I = [];
  for (const [x, y] of poly) P.push(x, y, z0); for (const [x, y] of poly) P.push(x, y, z1);
  for (let i = 1; i < n - 1; i++) { I.push(0, i + 1, i); I.push(n, n + i, n + i + 1); }
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; I.push(i, j, n + j, i, n + j, n + i); }
  return { P: Float64Array.from(P), I: Uint32Array.from(I) };
};
const circ = (cx, cy, r, n) => Array.from({ length: n }, (_, i) => [cx + r * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)]);
let seed = 12345; const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const soup = { P: Float64Array.from(Array.from({ length: 60 }, (_, i) => (i % 3 === 2 ? rnd() * 100 : rnd() * 1000))), I: Uint32Array.from(Array.from({ length: 60 }, (_, i) => i % 20)) };
const roof = { P: Float64Array.from([0, 0, 0, 1000, 0, 0, 1000, 1000, 500, 0, 1000, 500, 500, 500, 900]), I: Uint32Array.from([0, 1, 2, 0, 2, 3, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4]) };
const meshes = {
  box: prism([[0, 0], [1000, 0], [1000, 500], [0, 500]], 0, 2700), box2: prism([[2000, 0], [2200, 0], [2200, 3000], [2000, 3000]], 100, 2600),
  cyl8: prism(circ(0, 0, 300, 8), 0, 3000), cyl16: prism(circ(500, 500, 400, 16), 0, 3000), cyl48: prism(circ(0, 0, 250, 48), 0, 3000), cyl96: prism(circ(100, -100, 1000, 96), -500, 3000),
  hex: prism(circ(0, 0, 200, 6), 0, 1000), roof, soup, lshape: prism([[0, 0], [300, 0], [300, 100], [100, 100], [100, 300], [0, 300]], 0, 2400),
  flat: { P: Float64Array.from([0, 0, 5, 10, 0, 5, 0, 10, 5]), I: Uint32Array.from([0, 1, 2]) }, degenerate: { P: Float64Array.from([0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3]), I: Uint32Array.from([0, 1, 2, 1, 2, 3]) },
  empty: { P: new Float64Array(0), I: new Uint32Array(0) }, tiny: prism([[0, 0], [0.001, 0], [0.001, 0.001]], 0, 1),
};
out.meshes = Object.entries(meshes).map(([name, m]) => ({ name, P: Array.from(m.P), I: Array.from(m.I) }));
out.cuts = []; out.edges = [];
const zs = [-1, 0, 5, 100, 1200, 1500, 2399.5, 2700, 3000, 1e9];
for (const [name, m] of Object.entries(meshes)) {
  for (const z of zs) { const s = []; L.cutSegments(m.P, m.I, z, s); const ch = L.chain(s); out.cuts.push({ name, z, segs: J(s), chain: J(ch), fit: J(ch.map((c) => L.fitArcs(L.straighten(c.pts, c.closed), c.closed))), area: J(ch.map((c) => L.area(L.straighten(c.pts, c.closed)))) }); }
  const e = []; L.edgesFromAbove(m.P, m.I, e); const ch = L.chain(e); out.edges.push({ name, segs: J(e), chain: J(ch), fit: J(ch.map((c) => L.fitArcs(L.straighten(c.pts, c.closed), c.closed))) });
}
// ---- welder
const wel = [];
for (const tol of [0.01, 1, 1e-9, 100]) { const w = L.welder(tol); const adds = []; for (let i = 0; i < 40; i++) { const x = Math.round(rnd() * 20) * tol * 0.7, y = Math.round(rnd() * 20) * tol * 0.7; adds.push({ x, y, r: w.add(x, y) }); } adds.push({ x: -0.3 * tol, y: -2.2 * tol, r: w.add(-0.3 * tol, -2.2 * tol) }); wel.push({ tol, adds, pts: J(w.pts) }); }
out.welder = wel;
// ---- chain / straighten / area / fitArcs on handmade input
const segsList = {
  square: [0, 0, 10, 0, 10, 0, 10, 10, 10, 10, 0, 10, 0, 10, 0, 0], reversed: [0, 0, 10, 0, 10, 10, 10, 0, 0, 10, 10, 10, 0, 0, 0, 10], dup: [0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0], point: [1, 1, 1, 1], welded: [0, 0, 5, 0, 5.004, 0.003, 10, 0], open: [0, 0, 1, 0, 1, 0, 2, 1, 2, 1, 3, 1], two: [0, 0, 1, 0, 5, 5, 6, 5], tee: [0, 0, 1, 0, 1, 0, 2, 0, 1, 0, 1, 1], empty: [], triangle: [0, 0, 4, 0, 4, 0, 0, 3, 0, 3, 0, 0],
  figure8: [0, 0, 1, 1, 1, 1, 2, 0, 2, 0, 1, -1, 1, -1, 0, 0, 1, 1, 1, -1],
};
out.chains = Object.entries(segsList).map(([name, s]) => ({ name, segs: s, tol: 0.01, r: J(L.chain(s)) }));
out.chains.push({ name: 'tol1', segs: segsList.welded, tol: 1, r: J(L.chain(segsList.welded, 1)) });
const lines = [[[0, 0], [1, 0], [2, 0], [3, 0]], [[0, 0], [1, 0], [2, 0.004], [3, 0]], [[0, 0], [1, 0.01], [2, 0], [3, 0]], [[0, 0], [5, 0], [5, 5]], [[0, 0], [1, 0], [0.5, 0]], [[0, 0], [1, 0], [2, 0], [2, 0]], [[0, 0], [0, 0], [1, 1]], [[0, 0], [10, 0], [10, 10], [0, 10]], [[0, 0], [1, 0], [2, 0], [3, 0], [0, 0.001]]];
out.straighten = []; for (const p of lines) for (const closed of [false, true]) for (const tol of [undefined, 0.5, 1e-9]) out.straighten.push({ p, closed, tol: tol ?? null, r: J(L.straighten(p, closed, tol)), area: J(L.area(p)) });
out.areaOnly = [[[0, 0], [1, 0], [1, 1], [0, 1]], [[0, 0], [1, 1]], [[0, 0]], [[3, 3], [6, 3], [6, 8]]].map((p) => ({ p, r: J(L.area(p)) }));
const arcPts = (cx, cy, r, a0, a1, n) => Array.from({ length: n }, (_, i) => [cx + r * Math.cos(a0 + (a1 - a0) * i / (n - 1)), cy + r * Math.sin(a0 + (a1 - a0) * i / (n - 1))]);
const fits = {
  quarter: arcPts(0, 0, 100, 0, Math.PI / 2, 12), half: arcPts(5, 5, 50, 0, Math.PI, 20), threeq: arcPts(0, 0, 80, 0, 1.5 * Math.PI, 30), cw: arcPts(0, 0, 100, Math.PI / 2, 0, 12), short4: arcPts(0, 0, 100, 0, 1, 4), five: arcPts(0, 0, 100, 0, 0.5, 5), big: arcPts(0, 0, 1e6, 0, 0.3, 10), huge: arcPts(0, 0, 1e8, 0, 0.0003, 10), coarse: arcPts(0, 0, 100, 0, Math.PI, 5),
  line: [[0, 0], [1, 0], [2, 0], [3, 0], [4, 0], [5, 0]], noisy: arcPts(0, 0, 100, 0, 1, 12).map(([x, y], i) => [x + (i % 2) * 0.2, y]), mixed: [[0, 0], [100, 0], ...arcPts(100, 50, 50, -Math.PI / 2, Math.PI / 2, 14).slice(1), [0, 100]],
};
const fullc = (n, r = 100) => Array.from({ length: n }, (_, i) => [r * Math.cos(2 * Math.PI * i / n), r * Math.sin(2 * Math.PI * i / n)]);
const closedFits = { c6: fullc(6), c12: fullc(12), c48: fullc(48), c5: fullc(5), rounded: [[0, 0], [100, 0], ...arcPts(100, 50, 50, -Math.PI / 2, Math.PI / 2, 10).slice(1, -1), [100, 100], [0, 100]], tri: [[0, 0], [4, 0], [0, 3]], two: [[0, 0], [1, 0]] };
out.fit = [];
for (const [name, p] of Object.entries(fits)) for (const closed of [false, true]) { let r; try { r = J(L.fitArcs(p, closed)); } catch (e) { r = 'threw'; } out.fit.push({ name, closed, p: J(p), r }); }
for (const [name, p] of Object.entries(closedFits)) { let r; try { r = J(L.fitArcs(p, true)); } catch (e) { r = 'threw'; } out.fit.push({ name, closed: true, p: J(p), r }); }
out.arcOver = []; for (const [name, p] of Object.entries(fits)) for (const [i, j] of [[0, 4], [0, p.length - 1], [1, 5], [0, 2]]) { if (j >= p.length) continue; let r; try { r = J(L.arcOver(p, i, j)); } catch (e) { r = 'threw'; } out.arcOver.push({ name, i, j, p: J(p), r }); }
out.circle = [[[0, 0], [1, 1], [2, 0]], [[0, 0], [1, 0], [2, 0]], [[0, 0], [0, 0], [1, 1]], [[5, 5], [10, 5], [5, 10]], [[0, 0], [1e-5, 1e-5], [2e-5, 0]]].map(([a, b, c]) => ({ a, b, c, r: J(L.circle(a, b, c)) }));
// ---- doors
const id4 = (x, y, rot = 0, s = 1) => [Math.cos(rot) * s, Math.sin(rot) * s, 0, 0, -Math.sin(rot) * s, Math.cos(rot) * s, 0, 0, 0, 0, 1, 0, x, y, 0, 1];
const doors = [];
const mk = (own, typed, width, place, m) => ({ f: { attr: (id, n) => (id === 1 ? { OperationType: own, OverallWidth: width, ObjectPlacement: place }[n] : id === 2 ? { OperationType: typed }[n] : null) }, geo: { g: { placement: () => m } }, typedBy: new Map(typed === undefined ? [] : [[1, 2]]) });
for (const [own, typed, width, place, m, mm] of [
  [{ enum: 'SINGLE_SWING_LEFT' }, undefined, 900, { ref: 7 }, id4(1000, 2000), 1], [{ enum: 'SINGLE_SWING_RIGHT' }, undefined, 900, { ref: 7 }, id4(1000, 2000), 1], [{ enum: 'SINGLE_SWING_LEFT' }, undefined, 0.9, { ref: 7 }, id4(1, 2, 0.7), 1000], [{ enum: 'SINGLE_SWING_RIGHT' }, undefined, 0.9, { ref: 7 }, id4(1, 2, -2.2, 1.5), 1000],
  [{ enum: 'SINGLE_SWING_LEFT' }, { enum: 'SINGLE_SWING_RIGHT' }, 900, { ref: 7 }, id4(0, 0, 3.0), 1], [{ enum: 'DOUBLE_DOOR_SINGLE_SWING' }, undefined, 900, { ref: 7 }, id4(0, 0), 1], [{ enum: 'SINGLE_SWING_LEFT' }, undefined, 0, { ref: 7 }, id4(0, 0), 1], [{ enum: 'SINGLE_SWING_LEFT' }, undefined, 900, null, id4(0, 0), 1], [undefined, undefined, 900, { ref: 7 }, id4(0, 0), 1], [{ enum: 'SINGLE_SWING_LEFT' }, undefined, -5, { ref: 7 }, id4(0, 0), 1],
  [{ enum: 'SINGLE_SWING_LEFT' }, undefined, 900, { ref: 7 }, (() => { const m = id4(0, 0); m[4] = -m[4]; m[5] = -m[5]; return m; })(), 1],
]) { const { f, geo, typedBy } = mk(own, typed, width, place, m); doors.push({ op: (typed?.enum ?? own?.enum) ?? '', own: own?.enum ?? null, typed: typed?.enum ?? null, width: width, place: place ? 1 : 0, m, mm, r: J(L.doorSwing(f, geo, 1, typedBy, 'IFC-Door', mm)) }); }
out.doors = doors;
console.log(JSON.stringify(out));
