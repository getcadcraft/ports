// Oracle for sheet-unfold.js (flat pattern of a built sheet metal part) and checkSheetMetal of sheet-check.js.
//   node tests/asm_sheet_unfold_oracle.mjs <app dir> tests/data/sheet_unfold_oracle.json <manifold-3d/manifold.js>
// Whole-part cases: the JS kernel rebuilds each part (batch:false, real manifold-3d wasm); the plain data flatFromRegen reads
// (results status, mesh, bbox, faces, sheet state) is saved with its answer, and Rust replays it. Pure helpers are called on
// chosen and random inputs through a copy of the module that exports its private names.
import { readFileSync } from 'node:fs';
import { setup, withExports } from './fp19b/common.mjs';
const S = await setup(process.argv, { manifold: true });
const { run, imp, M, appDir } = S;
const K = await imp('kernel.js');
const U = await imp('sheet-unfold.js');
const C = await imp('sheet-check.js');
const X = await withExports(appDir, 'sheet-unfold.js', ['split', 'lessRects', 'simplify', 'straightSegs', 'insideSpan', 'overlaps', 'earClip', 'pointStore', 'boundary', 'chainLoops', 'loopSegs', 'loopArea', 'gussetsFlat', 'bendFormsFlat', 'slitLines', 'keyPoints']);
let seed = 12345;
const rnd = () => { seed = (seed * 1664525 + 1013904223) % 4294967296; return seed / 4294967296; };
const R = (a, b) => a + (b - a) * rnd();
const fixture = JSON.parse(readFileSync(new URL('./fixtures/sheet_mesh_installers.json', import.meta.url), 'utf8'));
const extra = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8'));
const parts = [...fixture.cases.filter((c) => !c.name.includes('err') || c.name.includes('flange') || c.name.includes('contour')).map((c) => [c.name, c.part]), ...extra.cases.map((c) => [c.name, c.part])];
const sub = (r) => ({
  results: Object.fromEntries([...r.results].map(([k, v]) => [k, { status: v.status, message: v.message, info: v.info }])),
  mesh: r.mesh ? { positions: Array.from(r.mesh.positions), indices: Array.from(r.mesh.indices), triFace: r.mesh.triFace ? Array.from(r.mesh.triFace) : undefined } : null,
  stats: { bbox: r.stats?.bbox },
  faces: (r.faces || []).map((f) => (f.type === 'cylinder' ? { type: f.type, axis: f.axis, r: f.r } : { type: f.type })),
  sheetmetal: Object.fromEntries(r.sheetmetal),
});
// MODE=pure (the pure helpers) or MODE=flat:<k>:<n> (whole parts number i with i % n == k): files stay under 500 KB
const MODE = process.argv[5] || 'pure';
const [mk, mkk, mn] = MODE.split(':');
const only = process.argv[6] ? process.argv[6].split(',') : null;
for (const [pi, [name, part]] of (mk === 'flat' ? parts : []).entries()) {
  if (pi % +mn !== +mkk) continue;
  if (only && !only.includes(name)) continue;
  let r;
  try { r = K.regenerate(part, M, { batch: false }); } catch (e) { console.error('regen fail', name, e.message); continue; }
  if (!r.sheetmetal || !r.sheetmetal.size) { if (!/err|gone|no_|lost|none|too_big|too_long/.test(name)) continue; }
  const regen = sub(r);
  const size = JSON.stringify(regen).length;
  if (size > 450000) { console.error('too big', name, size); continue; }
  run('flatFromRegen', { name, part, regen }, () => {
    const f = U.sheetState(part, r);
    const found = f ? { baseId: f.base.id, stateT: f.state?.t ?? null } : null;
    const aux = f?.state ? { keyPoints: X.keyPoints(f.state), gussets: X.gussetsFlat(f.state), pressed: X.bendFormsFlat(f.state), slits: X.slitLines(part, r, f.state) } : null;
    // checkSheetMetal on the starting limits and on a strict table (every rule fires on something); its flat is compared above
    const strict = { rows: [{ name: 'x', r: 5, f: 30, h: 20 }], use: 0, stock: { w: 10, h: 10 }, stretch: 0 };
    const chk = (lim) => { const c = C.checkSheetMetal(part, r, lim); return { ...c, flat: c.flat ? true : null }; };
    const check = chk(undefined), checkStrict = chk(strict);
    try { return { found, aux, check, checkStrict, flat: U.flatFromRegen(part, r) }; } catch (e) { return { found, aux, check, checkStrict, error: e.message }; }
  });
}
if (mk !== 'pure') { S.save(); process.exit(0); }
// ---- pure helpers
const P = () => [R(-10, 10), R(-10, 10)];
for (let i = 0; i < 60; i++) {
  const poly = i % 2 ? [[0, 0], [R(5, 9), R(-1, 1)], [R(5, 9), R(5, 9)], [R(-1, 1), R(5, 9)]] : [P(), P(), P()];
  const a = P(), b = P();
  run('split', { poly, a, b }, () => X.split(poly, a, b));
}
for (let i = 0; i < 50; i++) {
  const tri = [P(), P(), P()];
  const rects = [];
  for (let k = 0; k < 1 + (i % 3); k++) { const x = R(-8, 4), y = R(-8, 4), w = R(1, 8), h = R(1, 8); rects.push([[x, y], [x + w, y], [x + w, y + h], [x, y + h]]); }
  run('lessRects', { tri, rects }, () => X.lessRects(tri, rects));
}
for (let i = 0; i < 40; i++) {
  const n = 3 + Math.floor(rnd() * 40), pts = [];
  for (let k = 0; k < n; k++) pts.push(i % 3 === 0 ? [k, R(-0.05, 0.05)] : i % 3 === 1 ? [10 * Math.cos(k / n * 3), 10 * Math.sin(k / n * 3)] : [k * 0.5, Math.sin(k) * 2]);
  const tol = R(0.001, 0.5);
  run('simplify', { pts, tol }, () => X.simplify(pts, tol));
  run('straightSegs', { pts, tol }, () => X.straightSegs(pts, tol));
}
for (let i = 0; i < 40; i++) {
  const polys = [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]];
  if (i % 2) polys.push([[3, 3], [3, 6], [6, 6], [6, 3], [3, 3]]);
  const p = [R(-2, 12), R(-2, 12)], ang = R(0, 6.28), d = [Math.cos(ang), Math.sin(ang)], lo = R(-10, 5), hi = R(5, 20);
  run('insideSpan', { p, d, lo, hi, polys }, () => X.insideSpan(p, d, lo, hi, polys));
}
for (let i = 0; i < 30; i++) {
  const polys = [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]];
  const o = i % 3 === 0 ? [R(-5, 5), R(-5, 5)] : [R(20, 30), 0];
  polys.push([[o[0], o[1]], [o[0] + 8, o[1]], [o[0] + 8, o[1] + 8], [o[0], o[1] + 8], [o[0], o[1]]]);
  const m = R(0.001, 0.05);
  run('overlaps', { polys, m }, () => X.overlaps(polys, m));
}
for (let i = 0; i < 40; i++) {
  const n = 3 + (i % 9), pts = [];
  for (let k = 0; k < n; k++) { const a = k / n * 2 * Math.PI, rad = i % 3 === 0 ? 5 : R(2, 6); pts.push([rad * Math.cos(a), rad * Math.sin(a)]); }
  if (i % 4 === 1) pts.reverse();
  if (i % 5 === 2) { pts.splice(1, 0, [pts[0][0] / 2 + 0.3, pts[0][1] / 2]); }
  run('earClip', { pts }, () => X.earClip(pts));
}
run('pointStore', { M: 0.01, adds: [[0, 0], [0.005, 0], [0.011, 0], [0, 0], [1, 1], [1.004, 1.003], [0.0149, 0], [2, 2]] }, () => { const s = X.pointStore(0.01); const ids = [[0, 0], [0.005, 0], [0.011, 0], [0, 0], [1, 1], [1.004, 1.003], [0.0149, 0], [2, 2]].map((p) => s.add(p)); return { ids, pts: s.pts }; });
// boundary -> chainLoops -> loopSegs on a triangulated shape (a square with a circular hole and tagged arc edges)
const mesh2 = (sq, hole, nh, tagHole) => {
  const tris = [], ptsOut = [], tags = [];
  const ring = [];
  for (let k = 0; k < nh; k++) { const a = k / nh * 2 * Math.PI; ring.push([5 + hole * Math.cos(a), 5 + hole * Math.sin(a)]); }
  const outer = [[0, 0], [10, 0], [10, 10], [0, 10]];
  // fan each outer edge to the ring point nearest, a rough but valid ring triangulation
  const nearest = (p) => { let b = 0; ring.forEach((q, i) => { if (Math.hypot(q[0] - p[0], q[1] - p[1]) < Math.hypot(ring[b][0] - p[0], ring[b][1] - p[1])) b = i; }); return b; };
  for (let k = 0; k < nh; k++) { const a = ring[k], b = ring[(k + 1) % nh]; tris.push([b, a, [5, 5]]); }
  // outer ring as 4 triangles to the centre is not a hole; use an annulus instead: outer square corners to ring
  const tri2 = [];
  for (let k = 0; k < 4; k++) { const p = outer[k], q = outer[(k + 1) % 4]; const i = nearest(p), j = nearest(q); tri2.push([p, q, ring[j]]); if (i !== j) { let t = i; while (t !== j) { const nx = (t + 1) % nh; tri2.push([p, ring[nx], ring[t]]); t = nx; } } else tri2.push([p, ring[j], ring[i]]); }
  return { tris: tri2, ring, tagHole };
};
for (const nh of [8, 16, 24]) {
  const { tris, ring } = mesh2(10, 2, nh, true);
  for (const tagged of [false, true]) {
    const tags = tagged ? ring.map((p, k) => ({ a: p, b: ring[(k + 1) % nh], c: [5, 5], r: 2 })) : [];
    run('boundaryPipeline', { M: 0.01, tris, tags }, () => {
      const M0 = 0.01, store = X.pointStore(M0);
      const T = tris.map((t) => ({ ids: t.map((p) => store.add(p)) }));
      const tg = new Map();
      for (const g of tags) { const i = store.add(g.a), j = store.add(g.b); tg.set(Math.min(i, j) + ',' + Math.max(i, j), { c: g.c, r: g.r }); }
      const edges = X.boundary(T, store, M0, tg);
      const loops = X.chainLoops(edges, store.pts);
      return { edges: edges.map((e) => ({ i: e.i, j: e.j, tag: e.tag })), loops: loops.map((l) => ({ area: X.loopArea(l), segs: X.loopSegs(l, M0) })) };
    });
  }
}
// a projected-outline tag (fit) around a circle
run('boundaryFit', { M: 0.01 }, () => {
  const M0 = 0.01, store = X.pointStore(M0), ring = [];
  for (let k = 0; k < 40; k++) { const a = k / 40 * 2 * Math.PI; ring.push([5 * Math.cos(a), 5 * Math.sin(a)]); }
  const T = [];
  for (let k = 0; k < 40; k++) T.push({ ids: [store.add([0, 0]), store.add(ring[k]), store.add(ring[(k + 1) % 40])] });
  const edges = X.boundary(T, store, M0, new Map());
  for (const e of edges) e.tag = { fit: 0.01 };
  const loops = X.chainLoops(edges, store.pts);
  return loops.map((l) => ({ area: X.loopArea(l), segs: X.loopSegs(l, M0) }));
});
S.save();
