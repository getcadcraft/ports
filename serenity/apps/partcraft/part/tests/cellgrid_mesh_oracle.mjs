// Node oracle for cellgrid-mesh.js (0.17.0): cellOutlines on many outlines and settings, loopsCross, outlineOf, nearLookup, bendLines, on the real manifold-3d wasm.
//   node tests/cellgrid_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/cellgrid_mesh_oracle.json
// (i18n is not started; a failed call is "key|name=value;name=value" so that the wording does not matter.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
// cellgrid-mesh.js keeps some helpers private: they are reached through a copy with one extra export line, in a temporary folder linking the other files
const tmp = mkdtempSync(path.join(tmpdir(), 'cgmesh-'));
for (const f of readdirSync(appDir)) if (f !== 'cellgrid-mesh.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'cellgrid-mesh.js'), readFileSync(path.join(appDir, 'cellgrid-mesh.js'), 'utf8') + '\nexport const __hook = { nearLookup, bendLines, panelsAt, onPanel, sheetsBefore };\n');
const url = (f) => pathToFileURL(path.join(tmp, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const CM = await import(url('cellgrid-mesh.js'));
const CG = await import(url('cellgrid.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const rect = (w, h, x = 0, y = 0) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const circ = (r, n = 48, cx = 0, cy = 0) => Array.from({ length: n }, (_, i) => [cx + r * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)]);
const L = [[0, 0], [60, 0], [60, 20], [20, 20], [20, 50], [0, 50]];
const outlines = { rect: [rect(80, 40)], big: [rect(120, 90)], circ: [circ(30)], L: [L], holed: [rect(70, 50), rect(15, 15, 25, 18).reverse()], two: [rect(30, 30), rect(30, 30, 45, 5)], sliver: [rect(80, 3)], band: [rect(200, 40)] };
const base = CG.CELLGRID_DEFAULTS.cellgrid();
const fail = (key, vals) => { throw new Error(key + '|' + Object.entries(vals || {}).map(([k, v]) => k + '=' + v).join(';')); };
const cellJ = (c) => ({ k: c.k, i: c.i, j: c.j, c: c.c, loops: c.loops, whole: c.whole, walls: c.walls, area: c.area });
const summary = (r) => {
  const cs = r.cells, n = cs.length;
  let sa = 0, sx = 0, sy = 0, sp = 0, sc = 0, sw = 0, whole = 0;
  for (const c of cs) { sa += c.area; sx += c.c[0]; sy += c.c[1]; if (c.whole) whole++; sw += c.walls.length; for (const l of c.loops) for (const p of l) { sp++; sc += p[0] * 1.3 + p[1] * 0.7; } }
  const out = { n, whole, sa, sx, sy, sp, sc, sw, insetArea: r.insetArea, outlineArea: r.outlineArea, candidates: r.candidates, clipped: r.clipped, layout: r.layout ?? null, inset: r.inset.length, insetPts: r.inset.reduce((a, l) => a + l.length, 0) };
  out.some = n <= 3 ? cs.map(cellJ) : [0, n - 1].map((k) => cellJ(cs[k]));
  return out;
};
const run = (loops, f, opts = {}) => {
  try { return jn({ ok: summary(CM.cellOutlines(M, loops, f, { fail, ...opts })) }); } catch (e) { return { threw: String(e.message) }; }
};
const calls = [];
const add = (name, loops, f, opts) => calls.push({ name, loops: jn(loops), f: jn(f), opts: jn(opts || {}), out: run(loops, f, opts) });
for (const shape of ['circle', 'square', 'hexagon', 'slot', 'teardrop']) for (const layout of ['straight', 'staggered', 'random', 'voronoi']) for (const [on, ol] of [['circ', outlines.circ], ['holed', outlines.holed]]) {
  const f = { ...base, shape, layout, size: shape === 'slot' ? 4 : 6, margin: 2, wall: 1.5 };
  add(`${shape}/${layout}/${on}`, ol, f, { res: 24 });
}
for (const edge of ['whole', 'clip']) for (const layout of ['straight', 'staggered', 'random', 'voronoi']) for (const on of ['L', 'two', 'big']) add(`edge ${edge} ${layout} ${on}`, outlines[on], { ...base, shape: 'hexagon', size: 8, wall: 2, margin: 0, layout, edge, angle: 15, seed: 5 }, { res: 32 });
for (const o of [{ angle: 30 }, { angle: -45, at: [3, -2] }, { at: [4, 4] }, { angle: 90 }, { pitch: 10 }, { pitch: 10, shape: 'square', layout: 'straight' }, { margin: 0 }, { margin: 8 }, { margin: 20 }, { margin: 50 }, { size: 0.2, wall: 0.1, margin: 0 }, { size: 30, wall: 10, margin: 1 },
  { shape: 'circle', size: 5, wall: 1, round: 1 }, { layout: 'voronoi', round: 1.2, size: 7, wall: 1.5 }, { layout: 'voronoi', pointed: true, overhang: 40, point: 60, size: 9 }, { layout: 'random', pointed: true, size: 6, seed: 9 }, { layout: 'random', seed: 3, edge: 'clip', size: 5 }, { layout: 'voronoi', seed: 11, edge: 'clip' },
  { shape: 'teardrop', tip: 70, point: 270, size: 6 }, { shape: 'teardrop', tip: 100, point: 0, layout: 'straight' }, { shape: 'slot', slotLength: 14, size: 3, layout: 'straight' }, { shape: 'slot', slotLength: 14, size: 3, layout: 'staggered', angle: 20 }])
  for (const on of ['rect', 'holed']) add(`opt ${JSON.stringify(o)} ${on}`, outlines[on], { ...base, ...o }, { res: 24 });
for (const [shape, layout] of [['circle', 'straight'], ['hexagon', 'staggered'], ['square', 'staggered'], ['slot', 'straight'], ['circle', 'staggered']]) for (const [perRow, rowCount] of [[3, 2], [4, 0], [0, 3], [5, 4], [2, 1], [60, 2], [3, 40], [1, 1]]) for (const edge of ['whole', 'clip'])
  add(`counts ${shape}/${layout} ${perRow}x${rowCount} ${edge}`, outlines.rect, { ...base, shape, layout, size: 6, wall: 2, margin: 3, perRow, rowCount, edge, angle: perRow === 5 ? 20 : 0 }, { res: 24 });
// a round wall: the outline is the unrolled rectangle
const wallBase = { ...base, shape: 'circle', size: 5, wall: 2, margin: 1, layout: 'straight' };
const band = (u0, u1, h0, h1) => [[[u0, h0], [u1, h0], [u1, h1], [u0, h1]]];
const C = 2 * Math.PI * 20;
for (const [name, f, o] of [
  ['wrap plain', { ...wallBase }, { wrapU: C, wall: true }], ['wrap staggered', { ...wallBase, layout: 'staggered' }, { wrapU: C, wall: true }], ['wrap perRow', { ...wallBase, perRow: 12 }, { wrapU: C, wall: true }],
  ['wrap perRow stag rows', { ...wallBase, layout: 'staggered', perRow: 10, rowCount: 3 }, { wrapU: C, wall: true }], ['wrap rowPitch', { ...wallBase, perRow: 8, rowCount: 3, rowPitch: 9 }, { wrapU: C, wall: true }],
  ['wrap rowPitch tight', { ...wallBase, perRow: 8, rowCount: 3, rowPitch: 5.5 }, { wrapU: C, wall: true }], ['wrap too many', { ...wallBase, perRow: 200 }, { wrapU: C, wall: true }], ['wrap rows too many', { ...wallBase, perRow: 8, rowCount: 20, rowPitch: 9 }, { wrapU: C, wall: true }],
  ['wrap small', { ...wallBase, size: 200, wall: 3 }, { wrapU: C, wall: true }], ['wrap random', { ...wallBase, layout: 'random' }, { wrapU: C, wall: true }], ['wrap angle', { ...wallBase, angle: 10 }, { wrapU: C, wall: true }],
  ['flat rowPitch', { ...wallBase, rowPitch: 8 }, {}], ['band perRow', { ...wallBase, perRow: 5, rowCount: 2 }, { wall: true }], ['band rowPitch', { ...wallBase, rowCount: 2, rowPitch: 9 }, { wall: true }], ['band hex', { ...wallBase, shape: 'hexagon', layout: 'staggered', perRow: 4, rowCount: 3, rowPitch: 8 }, { wall: true }],
  ['band no fit', { ...wallBase, perRow: 40 }, { wall: true }], ['band block', { ...wallBase, perRow: 3, rowCount: 3, at: [30, 0], rowPitch: 8 }, { wall: true }],
]) add(name, band(-40, 90, 0, 60).map((l) => (name.startsWith('wrap') ? band(-4 * C, 4 * C, 0, 60)[0] : l)), f, { res: 24, ...o });
// the clip option (the face under a sketch outline)
add('clip face', [rect(60, 40)], { ...base, margin: 3, shape: 'square', size: 5, layout: 'straight' }, { res: 16, clip: [rect(40, 30, 10, 5)] });
add('clip face margin0', [rect(60, 40)], { ...base, margin: 0, shape: 'circle', size: 5, layout: 'straight' }, { res: 16, clip: [circ(18, 24, 30, 20)] });
add('zero loop', [[[0, 0], [1, 0], [2, 0]]], base, {});
add('default res', outlines.rect, { ...base, shape: 'circle' }, {});
add('res low', outlines.rect, { ...base, shape: 'circle' }, { res: 3 });
add('res high', outlines.circ, { ...base, shape: 'circle', size: 8 }, { res: 200 });
add('many cells', [rect(400, 400)], { ...base, shape: 'square', size: 3, wall: 1, margin: 0, layout: 'straight' }, { res: 16 });
add('way many cells', [rect(4000, 4000)], { ...base, shape: 'square', size: 3, wall: 1, margin: 0, layout: 'straight' }, { res: 16 });
add('perRow too many', outlines.rect, { ...base, perRow: 100, rowCount: 100 }, {});
const centresOf = (loops, f, opts) => { try { return jn(CM.cellCentres(M, loops, f, { fail, ...opts })); } catch (e) { return { threw: String(e.message) }; } };
const centres = [['rect', outlines.rect, { ...base, shape: 'circle', size: 5, wall: 2 }], ['holed', outlines.holed, { ...base }]].map(([name, loops, f]) => ({ name, loops: jn(loops), f: jn(f), out: centresOf(loops, f, { res: 24 }) }));
// loopsCross
const crossCases = [[rect(10, 10)], [[[0, 0], [10, 10], [10, 0], [0, 10]]], [rect(10, 10), rect(4, 4, 3, 3)], [rect(10, 10), rect(10, 10, 5, 5)], [[[0, 0], [10, 0], [10, 10], [5, 0], [0, 10]]], [circ(10)], [rect(10, 10), rect(10, 10, 10, 0)], [[[0, 0], [1, 0]]], [], [rect(10, 10), rect(4, 4, 10, 3)], [rect(1e-3, 1e-3), rect(1e-3, 1e-3, 5e-4, 5e-4)]];
const crosses = crossCases.map((l) => ({ loops: jn(l), out: CM.loopsCross(l) }));
// outlineOf on a small mesh: two coplanar squares side by side with a hole, in a plane z = 2
const quad = (pos, idx, a, b, c, d, faces, f, tf) => { const o = pos.length / 3; pos.push(...a, ...b, ...c, ...d); idx.push(o, o + 1, o + 2, o, o + 2, o + 3); tf.push(f, f); };
const P = [], I = [], TF = [];
quad(P, I, [0, 0, 2], [10, 0, 2], [10, 10, 2], [0, 10, 2], null, 0, TF);
quad(P, I, [10, 0, 2], [20, 0, 2], [20, 10, 2], [10, 10, 2], null, 1, TF);
quad(P, I, [0, 0, 0], [0, 10, 0], [10, 10, 0], [10, 0, 0], null, 2, TF);
const outlineOf = (mine, o, axes) => { const r = CM.outlineOf({ mesh: { positions: P, indices: I }, triFace: TF }, new Set(mine), o, axes); return jn(r); };
const outlines2 = [[[0], [0, 0, 2], null], [[0, 1], [0, 0, 2], null], [[1], [10, 0, 2], null], [[2], [0, 0, 0], null], [[0, 1], [0, 0, 2], { X: [1, 0, 0], Y: [0, 1, 0] }], [[], [0, 0, 0], null], [[5], [0, 0, 0], null]].map(([mine, o, axes]) => ({ mine, o, axes, out: outlineOf(mine, o, axes) }));
// nearLookup
const frame = { o: [1, 2, 3], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] };
const nlCells = CM.cellOutlines(M, [rect(120, 90)], { ...base, shape: 'hexagon', size: 5, wall: 2, margin: 2 }, { res: 16, fail }).cells;
const look = CM.__hook.nearLookup(nlCells, frame, 3.2);
const probes = [[1, 2, 3], [20, 30, 3], [50, 50, 9], [-5, -5, 0], [121, 91, 3], [60.5, 45.2, 3], [3.3, 7.7, 1]];
const near = probes.map((q) => ({ q, total: 5000, out: jn(look(q, 5000)).length ? look(q, nlCells.reduce((a, c) => a + c.walls.length, 0) + 3) : [] }));
const nearAll = probes.map((q) => ({ q, total: nlCells.reduce((a, c) => a + c.walls.length, 0) + 3 })).map((o) => ({ ...o, out: jn(look(o.q, o.total)) }));
// bendLines
const bend = { sec: { o: [1, 2, 3], e: [0, 1, 0], u: [1, 0, 0], v: [0, 0, 1] }, theta: 1.2, r3: 3, s0: 0.5, s1: 9 };
const bends = [bend, { ...bend, theta: -0.4, r3: 1 }, { ...bend, theta: Math.PI / 2, s0: 0, s1: 5 }].map((b) => ({ b: jn(b), out: jn(CM.__hook.bendLines(b)) }));
// panelsAt, onPanel on a small sheet state
const panel = (id, o, nB, region) => ({ id, k: 'panel', o, x: [1, 0, 0], y: [0, 1, 0], nB, region });
const sq = (x, y, w, h) => [[[x, y], [x + w, y], [x + w, y + h], [x, y + h]]];
const st = { t: 2, baseId: 'b', pieces: [panel('p1', [0, 0, 0], [0, 0, 1], sq(0, 0, 50, 30)), panel('p2', [0, 0, 2], [0, 0, -1], sq(0, 0, 50, 30)), panel('p3', [0, 0, 5], [0, 0, 1], sq(0, 0, 10, 10)), panel('p4', [100, 0, 0], [1, 0, 0], sq(0, 0, 5, 5)), { id: 'b1', k: 'bend' }] };
const fr = [{ n: [0, 0, 1], o: [0, 0, 0] }, { n: [0, 0, 1], o: [0, 0, 2] }, { n: [0, 0, -1], o: [0, 0, 2] }, { n: [0, 0, 1], o: [0, 0, 7] }, { n: [1, 0, 0], o: [100, 0, 0] }, { n: [0, 1, 0], o: [0, 0, 0] }];
const pAt = fr.map((frame2) => ({ frame: frame2, out: jn(CM.__hook.panelsAt(st, frame2)) }));
const onP = [[5, 5, 0], [60, 5, 0], [5, 5, 2], [-1, 5, 0], [49.9, 29.9, 0], [5, 5, 9]].map((q) => ({ q, out: CM.__hook.onPanel(st.pieces.slice(0, 2), q) }));
// sheetsBefore: states of the earlier features whose result is ok, one per base
const sctx = { part: { features: [{ id: 'f1' }, { id: 'f2' }, { id: 'f3' }, { id: 'f4' }, { id: 'f5' }] }, sheetmetal: new Map([['f1', { baseId: 'a', n: 1 }], ['f2', { baseId: 'b', n: 2 }], ['f3', { baseId: 'a', n: 3 }], ['f4', { baseId: 'b', n: 4 }]]), results: new Map([['f1', { status: 'ok' }], ['f2', { status: 'ok' }], ['f3', { status: 'ok' }], ['f4', { status: 'error' }], ['f5', { status: 'ok' }]]) };
const before = ['f1', 'f2', 'f3', 'f4', 'f5', 'zz'].map((id) => ({ id, out: jn(CM.__hook.sheetsBefore(sctx, { id })) }));
console.log(JSON.stringify({ calls, centres, crosses, outlines: outlines2, mesh: { P, I, TF }, nearAll, bends, pAt, onP, st: jn(st), before, sctx: { features: sctx.part.features, sheetmetal: [...sctx.sheetmetal], results: [...sctx.results] } }));
rmSync(tmp, { recursive: true, force: true });
