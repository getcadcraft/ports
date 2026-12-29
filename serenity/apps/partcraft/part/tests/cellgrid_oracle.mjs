// Node oracle for cellgrid.js (0.17.0).
//   node tests/cellgrid_oracle.mjs <partcraft-0.17.0>/app > tests/data/cellgrid_oracle.json
// cellgrid.js imports the Properties registry and i18n; the oracle runs it with the i18n strings left empty, so a refusal's text is its catalog key.
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const C = await import(new URL('cellgrid.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const t = (fn) => { try { return jn(fn()); } catch (e) { return { threw: String(e.message) }; } };
const B = C.CELLGRID_DEFAULTS.cellgrid();
const feats = [B, { ...B, shape: 'circle' }, { ...B, shape: 'circle', layout: 'straight' }, { ...B, shape: 'square', layout: 'staggered' }, { ...B, shape: 'square', layout: 'straight' }, { ...B, shape: 'slot' }, { ...B, shape: 'slot', layout: 'straight', slotLength: 20 }, { ...B, shape: 'teardrop', tip: 75, point: 30 }, { ...B, shape: 'teardrop', layout: 'straight' },
  { ...B, pitch: 8, wall: undefined }, { ...B, pitch: 5 }, { ...B, pitch: 8, sheet: true }, { ...B, sheet: true, end: 'depth' }, { ...B, shape: 'cone' }, { ...B, size: 0 }, { ...B, wall: 0 }, { ...B, shape: 'slot', slotLength: 2 }, { ...B, shape: 'slot', layout: 'random' }, { ...B, tip: 50 }, { ...B, point: 5000 }, { ...B, seed: 1.5 }, { ...B, seed: -1 }, { ...B, seed: undefined }, { ...B, round: -1 },
  { ...B, overhang: 5 }, { ...B, fromAngle: 10, toAngle: 5 }, { ...B, fromH: 5, toH: 3 }, { ...B, fromH: 5, toH: 0 }, { ...B, margin: -1 }, { ...B, layout: 'zig' }, { ...B, perRow: 4, rowCount: 3, layout: 'straight' }, { ...B, perRow: 4, layout: 'voronoi' }, { ...B, perRow: 6000 }, { ...B, perRow: 2.5 }, { ...B, rowPitch: -1 }, { ...B, rowPitch: 3, layout: 'straight' }, { ...B, rowPitch: 3, layout: 'random' },
  { ...B, edge: 'x' }, { ...B, end: 'x' }, { ...B, side: 'x' }, { ...B, end: 'depth', depth: 0 }, { ...B, angle: 4000 }, { ...B, at: [1] }, { ...B, at: [1, 'a'] }, { ...B, at: 5 }, { ...B, layout: 'random', pointed: true }, { ...B, layout: 'voronoi', round: 1 },
  { ...B, onWall: true, faces: [{ name: 'a' }], perRow: 3 }, { ...B, rowPitch: 2, perRow: 2 }, { ...B, toAngle: 180, fromH: 1 }, { ...B, shape: 'circle', size: 5, wall: 1, pitch: 7 }];
const cases = feats.map((f, i) => ({ i, f: jn(f), out: {
  problem: t(() => C.cellgridProblem(f)), counts: t(() => [C.hasCounts(f), C.countsLayout(f)]), wallOf: t(() => C.wallOf(f)), stag: t(() => C.isStaggered(f)), pitch: t(() => C.pitchOf(f)), reach: t(() => C.cellReach(f)), area: t(() => C.cellArea(f)),
  shape: t(() => { const s = C.cellShape(f); return { poly: s.poly, walls: s.walls }; }), shape16: t(() => C.cellShape(f, 16)), shapeOdd: t(() => C.cellShape(f, 7.5)),
  facet: t(() => [C.facetArea(f), C.facetArea(f, 8)]), gap: t(() => [C.cellGap(f, 0, 0), C.cellGap(f, f.size * 0.5, 0), C.cellGap(f, f.size * 1.2, 0.3 * f.size), C.cellGap(f, 3 * f.size, 2 * f.size), C.cellGap(f, f.size + 1, 0, 16)]),
} }));
// readCellgrid
const ids = new Set(['sk1', 'f1']);
const ctx = { ids, goodName: (n) => typeof n === 'string' && n.length > 0 && n.length < 40, nameFeatures: (n) => [String(n).split(':')[0]] };
const reads = [
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', angle: 10, at: [1, 2], edge: 'clip', end: 'through', side: 'in' },
  { sketch: null, faces: [{ name: 'f1:top' }], shape: 'hexagon', size: 6, wall: 1.5, margin: 2, layout: 'staggered', at: [0, 0], edge: 'whole', end: 'depth', depth: 2, side: 'both', pitch: 8, perRow: 3, rowCount: 0, rowPitch: 2, onWall: true, tip: 80, seed: 5, pointed: true, sheet: false },
  { sketch: null, faces: [{ name: 'f1:top', at: [1, 2, 3] }], shape: 'square', size: 6, wall: 1.5, margin: 2, layout: 'straight', at: [0, 0], edge: 'whole', end: 'through', side: 'in', sheet: true, rowCount: 4 },
  { sketch: 'zz', faces: [], shape: 'circle' }, { sketch: 'sk1', faces: [{ name: 'f1' }], shape: 'circle' }, { sketch: 'sk1', faces: 5 }, { sketch: 'sk1', faces: [{ name: 'q:top' }] }, { sketch: null, faces: [{ name: 'f1:t', at: [1, 2] }] }, { sketch: null, faces: [{ name: 'f1:t', at: [1, 2, 1e10] }] }, { sketch: null, faces: [] }, { sketch: null, faces: [null] },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in', perRow: -1 },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in', rowPitch: 'x' },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in', onWall: 'yes' },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in', tip: '80' },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in', sheet: 1 },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 0, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in' },
  { sketch: 'sk1', faces: [], shape: 'circle', size: 5, wall: 1, margin: 2, layout: 'straight', at: [1, 2], edge: 'clip', end: 'through', side: 'in', rowPitch: 0, onWall: false, perRow: 0, seed: 2 },
];
const rd = reads.map((f, i) => { const g = { name: 'G' }; let out; try { C.readCellgrid(f, g, ctx); out = { g: jn(g) }; } catch (e) { out = { err: String(e.message), g: jn(g) }; } return { i, f: jn(f), out }; });
const parts = [{ features: [] }, { features: [{ type: 'cellgrid' }] }, { features: [{ type: 'cellgrid', perRow: 3 }] }, { features: [{ type: 'cellgrid', rowCount: 2 }, { type: 'box' }] }, { features: [{ type: 'cellgrid', rowPitch: 2 }] }, { features: [{ type: 'cellgrid', onWall: true, faces: [{}], perRow: 2 }] }, { features: [{ type: 'cellgrid', onWall: true, faces: [], perRow: 2 }] },
  { features: [{ type: 'cellgrid', pitch: 3 }] }, { features: [{ type: 'cellgrid', sheet: true }] }, { features: [{ type: 'cellgrid', shape: 'teardrop' }] }, { features: [{ type: 'cellgrid', layout: 'random' }] }, { features: [{ type: 'cellgrid', pointed: true }] }, { features: [{ type: 'cellgrid', fromAngle: 5 }] }, { features: [{ type: 'cellgrid', toAngle: 360, toH: 0 }] }, { features: [{ type: 'cellgrid', toH: 4 }] }]
  .map((p) => ({ p, out: [C.usesCellgridCounts(p), C.usesCellgridWall(p), C.usesCellgrid(p), C.usesPerforate(p), C.usesCellgridMore(p)] }));
// rng, poissonPoints, voronoiPolys, pointedTop, clipHalf
const sum = (pts) => ({ n: pts.length, first: pts.slice(0, 3), last: pts.slice(-3), sx: pts.reduce((a, p) => a + p[0], 0), sy: pts.reduce((a, p) => a + p[1], 0) });
const rngs = [0, 1, 7, 12345, -1, 2 ** 32 + 5, 1.9, 4294967295, NaN, 1e20].map((seed) => { const r = C.rng(seed); const a = []; for (let i = 0; i < 6; i++) a.push(r()); return { seed: jn(seed), a }; });
const accs = { all: () => true, disc: ([x, y]) => x * x + y * y < 400, half: ([x]) => x > 0 };
const poisson = [[1, [0, 40, 0, 30], 4, 'all'], [2, [-20, 20, -20, 20], 5, 'disc'], [3, [0, 50, 0, 50], 3, 'half'], [7, [0, 10, 0, 10], 2, 'all'], [9, [0, 100, 0, 100], 1, 'all', 50], [4, [0, 30, 0, 30], 6, 'all', undefined, 100], [0, [0, 5, 0, 5], 20, 'all'], [11, [0, 60, 0, 40], 2.5, 'disc']]
  .map(([seed, box, D, acc, max, tries]) => ({ seed, box, D, acc, max: max ?? null, tries: tries ?? null, out: sum(C.poissonPoints({ seed, box, D, accept: accs[acc], ...(max !== undefined ? { max } : {}), ...(tries !== undefined ? { tries } : {}) })) }));
const seedsA = C.poissonPoints({ seed: 5, box: [0, 40, 0, 30], D: 5, accept: () => true });
const vor = [{ seeds: seedsA, D: 5 }, { seeds: [[0, 0], [3, 1], [-2, 4]], D: 5 }, { seeds: [[0, 0]], D: 3 }, { seeds: [], D: 3 }, { seeds: [[0, 0], [0, 0]], D: 2 }]
  .map(({ seeds, D }) => { const v = C.voronoiPolys(seeds, D); return { seeds, D, out: { n: v.length, polys: v.slice(0, 6), area: v.map((p) => Math.abs(p.reduce((a, q, i) => a + q[0] * p[(i + 1) % p.length][1] - p[(i + 1) % p.length][0] * q[1], 0)) / 2).reduce((a, b) => a + b, 0), lens: v.map((p) => p.length).slice(0, 40) } }; });
const sq = [[0, 0], [4, 0], [4, 4], [0, 4]], tri = [[0, 0], [5, 1], [2, 6]], hex = [0, 1, 2, 3, 4, 5].map((k) => [3 * Math.cos(k * Math.PI / 3), 3 * Math.sin(k * Math.PI / 3)]);
const pointed = [];
for (const poly of [sq, tri, hex]) for (const up of [90, 0, 45, 270, -30]) for (const oh of [45, 30, 80]) pointed.push({ poly, up, oh, out: C.pointedTop(poly, up, oh) });
const clips = [[sq, 1, 0, 2], [sq, 1, 1, 4], [tri, 0, 1, 3], [tri, 1, 0, -10], [tri, 1, 0, 100], [[], 1, 0, 0]].map(([poly, a, b, c]) => ({ poly, a, b, c, out: C.clipHalf(poly, a, b, c) }));
const gaps = [];
console.log(JSON.stringify({ cases, reads: rd, parts, rngs, poisson, vor, pointed, clips, consts: jn({ S: C.CELL_SHAPES, L: C.CELL_LAYOUTS, E: C.CELL_EDGES, N: C.CELL_ENDS, D: C.CELL_SIDES, M: C.MAX_CELLS, more: C.CELLGRID_MORE(), defaults: B, perf: C.PERFORATE_DEFAULTS() }) }));
