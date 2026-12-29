// The Node oracle for cutters-solid.js and cutters-shape.js (BimCraft 0.17.0): closedProblem, sectionLoops, sectionPieces, featureEdges,
// hull, convexParts, outlineOf, prismsOf, slicesOf, outlinesOf, shadow, cutFlat, cutPaths, keepFlat, keepPaths, unionRings, wallPlanEdges, featuresOf,
// joinRow, cutSectionFaces. Writes tests/data/cutters_shape_oracle.json.
//   node tests/cutters_shape_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const priv = (f, names) => {
  const src = fs.readFileSync(path.join(B.APP, f), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, g) => `${k} '${pathToFileURL(path.join(B.APP, g)).href}'`) + `\nexport { ${names} };\n`;
  const out = path.join(process.argv[3], '_priv17_' + f.replace(/\W/g, '_') + '.mjs'); fs.writeFileSync(out, src); return import(pathToFileURL(path.resolve(out)).href);
};
const S = await priv('cutters-shape.js', 'convexParts, grown, within, isConvex, ccw');
const So = await B.imp('cutters-solid.js');
const Sh = await B.imp('cutters-shape.js');
const W = await B.imp('wall-plan-graphics.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
let seed = 11; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
// ---- meshes
const boxT = (x0, y0, z0, x1, y1, z1, inward = false) => {
  const P = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
  const F = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
  return F.map((f) => (inward ? [f[0], f[2], f[1]] : f).map((i) => P[i]));
};
// a prism of a convex ring (fan), bottom z0, top z1, outward
const prismT = (ring, z0, z1) => {
  const n = ring.length, out = [];
  for (let i = 1; i + 1 < n; i++) { out.push([[...ring[0], z0], [...ring[i + 1], z0], [...ring[i], z0]]); out.push([[...ring[0], z1], [...ring[i], z1], [...ring[i + 1], z1]]); }
  for (let i = 0; i < n; i++) { const a = ring[i], b = ring[(i + 1) % n]; out.push([[...a, z0], [...b, z0], [...b, z1]]); out.push([[...a, z0], [...b, z1], [...a, z1]]); }
  return out;
};
const lShape = (() => { // an L: two prisms sharing a wall are not a closed surface, so the L is built from its outline: top/bottom by hand
  const R = [[0, 0], [2000, 0], [2000, 800], [800, 800], [800, 2000], [0, 2000]];
  const tops = [[0, 1, 2], [0, 2, 3], [0, 3, 5], [3, 4, 5]];
  const out = [];
  for (const t of tops) { out.push(t.map((i) => [...R[i], 0]).reverse()); out.push(t.map((i) => [...R[i], 500])); }
  for (let i = 0; i < R.length; i++) { const a = R[i], b = R[(i + 1) % R.length]; out.push([[...a, 0], [...b, 0], [...b, 500]]); out.push([[...a, 0], [...b, 500], [...a, 500]]); }
  return out;
})();
const octa = (() => { const P = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].map((p) => p.map((v) => v * 700 + 1000)); const F = [[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]]; return F.map((f) => f.map((i) => P[i])); })();
const hollow = [...boxT(0, 0, 0, 3000, 3000, 3000), ...boxT(1000, 1000, 500, 2000, 2000, 2500, true)];
const twoBoxes = [...boxT(0, 0, 0, 1000, 1000, 1000), ...boxT(2000, 0, 0, 3000, 1000, 1000)];
const hex = Array.from({ length: 6 }, (_, i) => [Math.cos(i * Math.PI / 3) * 900, Math.sin(i * Math.PI / 3) * 900]);
const cyl = prismT(Array.from({ length: 12 }, (_, i) => [Math.cos(i * Math.PI / 6) * 400 + 500, Math.sin(i * Math.PI / 6) * 400 + 500]), 0, 1500);
const meshes = { box: boxT(0, 0, 0, 1000, 800, 600), boxFlip: boxT(0, 0, 0, 1000, 800, 600, true), L: lShape, octa, hollow, twoBoxes, hex: prismT(hex, 0, 700), cyl, tilt: boxT(0, 0, 0, 1000, 800, 600).map((t) => t.map(([x, y, z]) => [x + z * 0.3, y, z])) };
const open = { openBox: boxT(0, 0, 0, 1000, 800, 600).slice(1), few: boxT(0, 0, 0, 1, 1, 1).slice(0, 3), sliver: [...boxT(0, 0, 0, 1000, 800, 600), [[0, 0, 0], [0, 0, 0], [5, 5, 5]]], dup: [...boxT(0, 0, 0, 1000, 800, 600), ...boxT(0, 0, 0, 1000, 800, 600)], noedges: [[[0, 0, 0], [0, 0, 0], [0, 0, 0]], [[1, 1, 1], [1, 1, 1], [1, 1, 1]], [[2, 2, 2], [2, 2, 2], [2, 2, 2]], [[3, 3, 3], [3, 3, 3], [3, 3, 3]]], flatQuad: [...boxT(0, 0, 0, 1000, 800, 600).slice(0, 2), ...boxT(0, 0, 0, 1000, 800, 600).slice(0, 2), ...boxT(0, 0, 0, 1000, 800, 600).slice(0, 2)] };
const cases = { meshes: { ...meshes, ...open },  closed: [], loops: [], pieces: [], feature: [], hull: [], convex: [], outline: [], prisms: [], slices: [], shadow: [], cutFlat: [], cutPaths: [], keepFlat: [], keepPaths: [], union: [], edges: [], features: [], joinRow: [], section: [], grown: [], within: [] };
for (const [k, t] of Object.entries({ ...meshes, ...open, none: [], undef: null })) cases.closed.push({ k, out: tryit(() => So.closedProblem(t)) });
const X = [1, 0, 0], Y = [0, 1, 0], Z = [0, 0, 1];
const planes = [
  { o: [0, 0, 300], n: Z, ex: X, ey: Y }, { o: [0, 0, 250], n: Z, ex: X, ey: Y }, { o: [500, 0, 0], n: X, ex: Y, ey: Z }, { o: [0, 400, 0], n: Y, ex: X, ey: Z }, { o: [0, 0, 0], n: Z, ex: X, ey: Y }, { o: [0, 0, 600], n: Z, ex: X, ey: Y },
  { o: [400, 400, 300], n: [1, 1, 0], ex: [-0.7071067811865476, 0.7071067811865476, 0], ey: Z }, { o: [500, 500, 400], n: [1, 0.3, 0.5], ex: [0, 1, 0], ey: [0, 0, 1] }, { o: [1000, 1000, 1000], n: Z, ex: X, ey: Y }, { o: [1000, 1000, 1000], n: [0, 0, 5], ex: X, ey: Y },
  { o: [0, 0, 1500], n: Z, ex: X, ey: Y }, { o: [1500, 0, 0], n: X, ex: Y, ey: Z }, { o: [0, 0, 0], n: [0, 0, 0], ex: X, ey: Y }, { o: [0, 0, 200], n: Z, ex: [0.6, 0.8, 0], ey: [-0.8, 0.6, 0] },
];
for (const [k, t] of Object.entries({ ...meshes, ...open })) for (const p of planes) {
  cases.loops.push({ k, ...p, out: tryit(() => So.sectionLoops(t, p.o, p.n, p.ex, p.ey)) });
  cases.pieces.push({ k, ...p, out: tryit(() => So.sectionPieces(t, p.o, p.n, p.ex, p.ey)) });
}
for (const [k, t] of Object.entries({ ...meshes, ...open })) for (const deg of [undefined, 5, 20, 60, 100]) cases.feature.push({ k, deg: deg ?? null, out: tryit(() => So.featureEdges(t, deg)) });
// a dense section: a many-sided prism (over 600 triangles stay as triangles)
{
  const ring = Array.from({ length: 700 }, (_, i) => [Math.cos(i * 2 * Math.PI / 700) * 500, Math.sin(i * 2 * Math.PI / 700) * 500]);
  const t = prismT(ring, 0, 400), p = planes[0];
  cases.pieces.push({ k: 'dense', summary: true, o: p.o, n: p.n, ex: p.ex, ey: p.ey, ring, out: tryit(() => { const r = So.sectionPieces(t, p.o, p.n, p.ex, p.ey); return { count: r.length, sizes: r.slice(0, 5).map((q) => q.length), first: r[0], last: r[r.length - 1] }; }) });
}
// ---- hull / convex / shape
const pointSets = [[], [[0, 0]], [[0, 0], [1, 1]], [[0, 0], [1, 0], [1, 1], [0, 1]], [[0, 0], [1, 0], [2, 0]], [[0, 0], [4, 0], [4, 4], [0, 4], [2, 2], [1, 3], [3, 1]], [[0, 0], [0, 0], [0, 0]], [[3, 1], [1, 3], [2, 2], [0, 0], [4, 4], [4, 0], [0, 4], [5, 5.0000000001]]];
for (let i = 0; i < 12; i++) pointSets.push(Array.from({ length: 5 + i * 3 }, () => [Math.round(rnd() * 1000) / 10, Math.round(rnd() * 1000) / 10]));
for (const p of pointSets) cases.hull.push({ p, out: tryit(() => Sh.hull(p)) });
const polys = [[[0, 0], [1, 0], [1, 1], [0, 1]], [[0, 0], [2000, 0], [2000, 800], [800, 800], [800, 2000], [0, 2000]], [[0, 0], [10, 0], [10, 10], [5, 3], [0, 10]], [[0, 0], [4, 0], [4, 4], [3, 1], [2, 4], [0, 4]], [[0, 0], [1, 0], [2, 0]], [[0, 0], [10, 0], [10, 10], [9, 1], [1, 9], [0, 10], [-5, 5]],
  Array.from({ length: 12 }, (_, i) => [Math.cos(i * Math.PI / 6) * (i % 2 ? 5 : 10), Math.sin(i * Math.PI / 6) * (i % 2 ? 5 : 10)])];
for (const p of polys) cases.convex.push({ p, out: tryit(() => S.convexParts(p)) });
const specs = [{ shape: 'box', width: 600, depth: 400, height: 2000 }, { shape: 'cylinder', diameter: 150, height: 300 }, { shape: 'cylinder', diameter: 0, height: 300 }, { shape: 'outline', height: 500, points: polys[1] }, { shape: 'outline', height: 500, points: polys[2] }, { shape: 'outline', height: 500, points: polys[0] }, { shape: 'outline', height: 500, points: [[0, 0], [1, 0], [2, 0]] }];
for (const c of specs) cases.outline.push({ c, out: tryit(() => Sh.outlineOf(c)) });
const M1 = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], M2 = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 100, 200, 50, 1], M3 = [0.8, 0.6, 0, 0, -0.6, 0.8, 0, 0, 0, 0, 1, 0, -300, 150, 20, 1];
const mats = [M1, M2, M3];
const prismsOfSpec = [];
for (const c of specs) for (const M of mats) { prismsOfSpec.push({ c, M }); cases.prisms.push({ c: { ...c }, M, out: tryit(() => Sh.prismsOf(c, M)) }); }
for (const [k, mesh] of [['box', meshes.box], ['empty', []], ['L', meshes.L]]) for (const problem of ['', 'missing', 'open']) {
  const c = { shape: 'solid', height: 0, mesh, solid: { problem } };
  cases.prisms.push({ solidKey: k, c: { shape: 'solid', problem }, M: M2, out: tryit(() => Sh.prismsOf(c, M2)) });
}
// slices on the prisms of each spec
const sp = [{ o: [0, 0, 100], n: Z, ex: X, ey: Y }, { o: [0, 0, 1000], n: Z, ex: X, ey: Y }, { o: [50, 0, 0], n: X, ex: Y, ey: Z }, { o: [0, 20, 0], n: [0, 1, 0.2], ex: X, ey: [0, -0.2, 1] }, { o: [0, 0, 0], n: Z, ex: X, ey: Y }, { o: [0, 0, 300], n: Z, ex: X, ey: Y }];
for (const { c, M } of prismsOfSpec) {
  const prs = Sh.prismsOf(c, M);
  for (const p of sp) {
    cases.slices.push({ c, M, ...p, out: tryit(() => prs.map((pr) => ({ slices: Sh.slicesOf(pr, p.o, p.n, p.ex, p.ey), outlines: Sh.outlinesOf(pr, p.o, p.n, p.ex, p.ey) }))) });
  }
  cases.shadow.push({ c, M, ex: X, ey: Y, out: tryit(() => prs.map((pr) => Sh.shadow(pr, X, Y))) });
  cases.shadow.push({ c, M, ex: Y, ey: Z, out: tryit(() => prs.map((pr) => Sh.shadow(pr, Y, Z))) });
}
for (const [k, mesh] of [['L', meshes.L], ['hollow', meshes.hollow], ['octa', meshes.octa]]) for (const problem of ['', 'missing']) for (const p of planes.slice(0, 8)) {
  const c = { shape: 'solid', height: 0, mesh, solid: { problem } }, prs = Sh.prismsOf(c, M3);
  cases.slices.push({ solidKey: k, c: { shape: 'solid', problem }, M: M3, ...p, out: tryit(() => prs.map((pr) => ({ slices: Sh.slicesOf(pr, p.o, p.n, p.ex, p.ey), outlines: Sh.outlinesOf(pr, p.o, p.n, p.ex, p.ey) }))) });
}
// ---- flat boolean helpers
const sq = (x, y, s) => [[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
const faces = [sq(0, 0, 100), sq(100, 0, 100), [[0, 200], [100, 200], [50, 300]], sq(500, 500, 10)];
const cutSets = [[], [sq(50, 50, 100)], [sq(-10, -10, 400)], [sq(40, 40, 20), sq(140, 40, 20)], [[[0, 0], [10, 0]]], [[[100, 0], [100, 100], [0, 100], [0, 0]]], [sq(0, 0, 100)], [[[30, 200], [70, 200], [50, 260]]]];
for (const c of cutSets) { cases.cutFlat.push({ polys: faces, cuts: c, out: tryit(() => Sh.cutFlat(faces, c)) }); cases.keepFlat.push({ polys: faces, keep: c, out: tryit(() => Sh.keepFlat(faces, c)) }); }
const paths = [[[0, 50], [200, 50]], [[0, 0], [100, 0], [100, 100]], [[-50, -50], [300, 300]], [[10, 10], [10, 10]], [[0, 0]], [[1000, 1000], [1001, 1001]]];
for (const c of cutSets) { cases.cutPaths.push({ paths, cuts: c, out: tryit(() => Sh.cutPaths(paths, c)) }); cases.keepPaths.push({ paths, keep: c, out: tryit(() => Sh.keepPaths(paths, c)) }); }
for (const p of [sq(0, 0, 10), [[0, 0], [10, 0], [5, 8]]]) for (const d of [0, 0.5, 2]) cases.grown.push({ p, d, out: tryit(() => S.grown(p, d)) });
for (const p of [faces[0], faces[2]]) for (const c of [sq(50, 50, 100), sq(-5, -5, 50), [[0, 0], [100, 0], [100, 100]]]) cases.within.push({ p, c, out: tryit(() => S.within(p, S.ccw(c))) });
// ---- union
const unions = [[], [sq(0, 0, 10)], [sq(0, 0, 10), sq(10, 0, 10)], [sq(0, 0, 10), sq(5, 5, 10)], [sq(0, 0, 10), sq(5, 5, 10), sq(100, 100, 5)], [sq(0, 0, 10), sq(10, 0, 10), sq(20, 0, 10), sq(0, 10, 30)], [sq(0, 0, 10), sq(10.00000001, 0, 10)], [sq(0, 0, 10), sq(2, 2, 3)], [sq(0, 0, 10), sq(10, 10, 10)]];
{ const big = []; for (let i = 0; i < 12; i++) for (let j = 0; j < 12; j++) if ((i * 7 + j * 3) % 5 !== 0) big.push(sq(i * 10, j * 10, 10)); unions.push(big); }
for (const u of unions) { cases.union.push({ polys: u, out: tryit(() => Sh.unionRings(u)) }); cases.edges.push({ polys: u, out: tryit(() => W.wallPlanEdges([{ pieces: u }])) }); }
// ---- features, joinRow
const prA = Sh.prismsOf({ shape: 'box', width: 100, depth: 100, height: 100 }, M1), prB = Sh.prismsOf({ shape: 'box', width: 40, depth: 40, height: 400 }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 30, 0, -100, 1]), prC = Sh.prismsOf({ shape: 'outline', points: polys[1].map((q) => [q[0] / 20, q[1] / 20]), height: 200 }, M1);
const mk = (list, mode, group, layer) => list.map((p) => ({ ...p, mode, group, layer }));
const featSets = [[], mk(prA, 'cut', 'g1'), mk(prA, 'keep', 'g1'), [...mk(prA, 'keep', 'g1'), ...mk(prB, 'keep', 'g2'), ...mk(prA, 'keep', 'g1')], mk(prA, 'add', 'g1', 1), mk(prA, 'add', 'g1', null), [...mk(prC, 'cut', 'c'), ...mk(prB, 'add', 'g', 2)], mk(prB, undefined, 'g')];
for (const prs of featSets) for (const p of [{ o: [0, 0, 0], n: Z, ex: X, ey: Y }, { o: [0, 0, 50], n: Z, ex: X, ey: Y }, { o: [0, 0, 90], n: Z, ex: X, ey: Y }]) {
  cases.features.push({ featIx: featSets.indexOf(prs), ...p, out: tryit(() => { const f = Sh.featuresOf(prs, p.o, p.n, p.ex, p.ey); return { f, changes: Sh.changes(f) }; }) });
}
const hatch = (p, l) => [p.length, l.index ?? -1, 0, 1];
const row = { guid: 'w1', pieces: [sq(-20, -20, 140)], loops: [sq(-20, -20, 140)], layers: [{ index: 0, polys: [sq(-20, -20, 70)], hatch: [1, 2, 3, 4], fill: 'solid', color: '#111' }, { index: 1, polys: [sq(50, -20, 70), sq(-20, 50, 140)], hatch: [], fill: 'solid' }, { index: 2, polys: [], hatch: [], fill: 'none' }], boundaries: [{ paths: [[[-20, 50], [120, 50]], [[50, -20], [50, 50]]], color: '#333' }, { paths: [[[500, 500], [600, 600]]] }] };
const rowNoLayers = { guid: 'w2', pieces: [sq(-20, -20, 140)], loops: [sq(-20, -20, 140)] };
for (const prs of featSets) for (const r of [row, rowNoLayers]) for (const key of ['pieces', 'loops']) for (const withHatch of [true, false]) {
  const p = { o: [0, 0, 50], n: Z, ex: X, ey: Y };
  cases.joinRow.push({ rowIs: r === row ? 'row' : 'rowNoLayers', key, featIx: featSets.indexOf(prs), hatch: withHatch, ...p, out: tryit(() => Sh.joinRow(r, key, Sh.featuresOf(prs, p.o, p.n, p.ex, p.ey), withHatch ? hatch : undefined)) });
}
// ---- cutSectionFaces
const view = { cuts: [{ key: 'w1', source: 'authored-wall', loops: [sq(-20, -20, 140)], layers: row.layers, boundaries: row.boundaries }, { key: 'w2', source: 'mesh', loops: [sq(-20, -20, 140)] }, { key: 'w3', source: 'authored-wall', loops: [sq(0, 0, 10)] }], lines: [[0, 0, 100, 100, 7], [-50, 20, 200, 20], [500, 500, 600, 600, 'x']] };
const byKeys = [new Map(), new Map([['w1', mk(prA, 'cut', 'g')]]), new Map([['w1', mk(prA, 'add', 'g', 1)], ['w2', mk(prA, 'cut', 'g')]]), new Map([['w2', mk(prA, 'add', 'g', 1)]]), new Map([['w1', mk(prA, 'keep', 'g')], ['w3', mk(prB, 'cut', 'g')]]), new Map([['zzz', mk(prA, 'cut', 'g')]])];
const cutArgs = [{ o: [0, 0, 0] }, { o: [10, 20, 0] }, null];
for (const dir of [[0, 1], [1, 0], [0.6, 0.8]]) for (const [bi, by] of byKeys.entries()) for (const cut of cutArgs) for (const withHatch of [true, false]) {
  cases.section.push({ bi, cut, dir, hatch: withHatch, out: tryit(() => Sh.cutSectionFaces(view, by, cut, dir, withHatch ? hatch : undefined)) });
}
cases.featSets = featSets; cases.row = row; cases.rowNoLayers = rowNoLayers; cases.view = view; cases.byKeys = byKeys.map((b) => [...b.entries()]);
fs.writeFileSync(path.join(out, 'cutters_shape_oracle.json'), JSON.stringify({ cases }));
console.log('bytes', fs.statSync(path.join(out, 'cutters_shape_oracle.json')).size, Object.entries(cases).filter(([k, v]) => Array.isArray(v) && !['featSets', 'byKeys'].includes(k)).map(([k, v]) => k + ':' + v.length + '/' + v.filter((c) => c.out?.threw).length).join(' '));
