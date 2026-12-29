// CC_APP=<0.17.0 app folder> node pdfimport_fills_oracle.mjs > pdfimport_fills_oracle.json
// Runs app/pdfimport-fills.js (CadCraft 0.17.0): hatchFromShading and hatchFromCell on 60+ shadings and cells with several page maps and
// loops, and (through a loader hook) fewStops, gridEdges, linesOver. app/hatch.js tileLines is run directly on tiles of polygons and strokes.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/pdfimport-fills.js')) r.source = String(r.source)+'\\nexport { fewStops, gridEdges, linesOver };'; if (url.endsWith('/hatch.js')) r.source = String(r.source)+'\\nexport { gcd, egcd, tileEdges, edgeFamilies };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const F = await import(A + '/pdfimport-fills.js');
const H = await import(A + '/hatch.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const out = {};
const sq = (x0, y0, x1, y1) => [x0, y0, x1, y0, x1, y1, x0, y1];
const loopsets = [[sq(0, 0, 100, 50)], [sq(0, 0, 100, 50), sq(200, 0, 300, 50)], [sq(10, 10, 10, 20)], [], [[5, 5]], [sq(-50, -50, 50, 50)], [[0, 0, 10, 0, 10, 10, 0, 10, 3]]];
const maps = [[1, 0, 0, 1, 0, 0], [0.5, 0, 0, -0.5, 10, 100], [0, 1, -1, 0, 5, 5], [2, 0, 0, 2, -30, -20], [0, 0, 0, 0, 0, 0], [1, 0.3, 0, 1, 0, 0]];
const ramps = {
  two: [[0, '#ff0000'], [1, '#0000ff']], three: [[0, '#ff0000'], [0.5, '#ffff00'], [1, '#0000ff']], many: Array.from({ length: 30 }, (_, i) => [i / 29, '#' + [i * 8, 255 - i * 8, (i * 37) % 256].map((v) => v.toString(16).padStart(2, '0')).join('')]),
  flat: [[0, '#808080'], [1, '#808080']], inner: [[0.2, '#ff0000'], [0.8, '#00ff00']], same: [[0.5, '#ff0000'], [0.5, '#0000ff']], one: [[0, '#123456']], bad: [[0, '#ff0000'], [1, 'red']], nan: [[NaN, '#ff0000'], [1, '#0000ff']],
};
const shadings = [];
for (const [rn, stops] of Object.entries(ramps)) {
  shadings.push({ name: 'axial ' + rn, s: { kind: 'axial', p0: [0, 0], p1: [100, 0], r0: 0, r1: 0, stops } });
  shadings.push({ name: 'axial diag ' + rn, s: { kind: 'axial', p0: [0, 0], p1: [60, 40], r0: 0, r1: 0, stops } });
  shadings.push({ name: 'axial short ' + rn, s: { kind: 'axial', p0: [20, 0], p1: [50, 0], r0: 0, r1: 0, stops } });
  shadings.push({ name: 'radial ' + rn, s: { kind: 'radial', p0: [50, 25], p1: [50, 25], r0: 0, r1: 60, stops } });
  shadings.push({ name: 'radial rev ' + rn, s: { kind: 'radial', p0: [50, 25], p1: [50, 25], r0: 60, r1: 0, stops } });
  shadings.push({ name: 'radial off ' + rn, s: { kind: 'radial', p0: [20, 10], p1: [80, 40], r0: 5, r1: 30, stops } });
  shadings.push({ name: 'radial small ' + rn, s: { kind: 'radial', p0: [50, 25], p1: [50, 25], r0: 0, r1: 10, stops } });
}
shadings.push({ name: 'axial zero', s: { kind: 'axial', p0: [5, 5], p1: [5, 5], r0: 0, r1: 0, stops: ramps.two } }, { name: 'radial zero', s: { kind: 'radial', p0: [5, 5], p1: [5, 5], r0: 0, r1: 0, stops: ramps.two } });
out.shading = [];
for (const { name, s } of shadings) for (const [mi, m] of maps.entries()) for (const [li, loops] of loopsets.entries()) {
  if ((mi + li) % 5 && !(mi < 2 && li < 1)) continue;
  let r; try { r = J(F.hatchFromShading(s, m, loops)); } catch (e) { r = { threw: String(e).slice(0, 40) }; }
  out.shading.push({ name, s: J(s), m, li, r });
}
out.shading.push({ name: 'null shading', s: null, m: maps[0], li: 0, r: J(F.hatchFromShading(null, maps[0], loopsets[0])) });
out.loopsets = J(loopsets);
out.few = Object.entries(ramps).map(([n, s]) => { let r; try { r = J(F.fewStops(s)); } catch (e) { r = { threw: 1 }; } return { n, s: J(s), r }; });
const cell = (o) => ({ cell: { m: [1, 0, 0, 1, 0, 0], xs: 8, ys: 8, marks: 'lines', box: [0, 0, 8, 8], at: [], segs: [], ...o } });
const cross = [[4, 0, 4, 8], [0, 4, 8, 4]], sqs = [[0, 0, 8, 0], [8, 0, 8, 8], [8, 8, 0, 8], [0, 8, 0, 0]], diag = [[0, 0, 8, 8]];
const curv = Array.from({ length: 12 }, (_, i) => { const a = i / 12 * Math.PI * 2, b = (i + 1) / 12 * Math.PI * 2; return [4 + 3 * Math.cos(a), 4 + 3 * Math.sin(a), 4 + 3 * Math.cos(b), 4 + 3 * Math.sin(b)]; });
const zig = [[0, 0, 2, 4], [2, 4, 4, 0], [4, 0, 6, 4], [6, 4, 8, 0]];
const many = Array.from({ length: 60 }, (_, i) => [i % 8, Math.floor(i / 8), (i % 8) + 0.5, Math.floor(i / 8) + 0.5]);
const cells = [
  ['dots 1', cell({ marks: 'dots', at: [[1, 1]] })], ['dots 4', cell({ marks: 'dots', at: [[1, 1], [5, 1], [1, 5], [5, 5]] })], ['dots 0', cell({ marks: 'dots', at: [] })], ['picture', cell({ marks: 'picture' })],
  ['cross', cell({ segs: cross })], ['square', cell({ segs: sqs })], ['diag', cell({ segs: diag })], ['circle12', cell({ marks: 'curves', segs: curv })], ['zigzag', cell({ marks: 'curves', segs: zig })],
  ['many', cell({ segs: many })], ['none', cell({ segs: [] })], ['no segs', cell({ segs: undefined })], ['zero xs', cell({ xs: 0, segs: cross })], ['neg ys', cell({ ys: -1, segs: cross })],
  ['moved box', cell({ box: [2, 3, 10, 11], segs: [[3, 4, 9, 4], [9, 4, 9, 10]] })], ['rect cell', cell({ xs: 12, ys: 4, segs: [[0, 2, 12, 2]], box: [0, 0, 12, 4] })], ['cell m', { cell: { m: [0.5, 0, 0, 0.5, 3, 4], xs: 8, ys: 8, marks: 'lines', box: [0, 0, 8, 8], at: [], segs: cross } }],
  ['cell flip', { cell: { m: [1, 0, 0, -1, 0, 0], xs: 8, ys: 8, marks: 'lines', box: [0, 0, 8, 8], at: [], segs: zig } }], ['cell sheared', { cell: { m: [1, 0.5, 0, 1, 0, 0], xs: 8, ys: 8, marks: 'lines', box: [0, 0, 8, 8], at: [], segs: cross } }],
  ['no cell', {}], ['cell null', { cell: null }], ['dense hatch', cell({ xs: 0.01, ys: 0.01, segs: cross, box: [0, 0, 0.01, 0.01] })],
];
out.cell = [];
for (const [name, p] of cells) for (const [mi, m] of maps.entries()) for (const [li, loops] of loopsets.entries()) {
  if ((mi * 3 + li) % 6 && !(mi < 2 && li < 1)) continue;
  for (const n of [undefined, 3]) { let r; try { r = J(n === undefined ? F.hatchFromCell(p, m, loops) : F.hatchFromCell(p, m, loops, n)); } catch (e) { r = { threw: String(e).slice(0, 40) }; } out.cell.push({ name, p: J(p), m, li, n: n ?? null, r }); }
}
out.cell.push({ name: 'undefined pattern', p: null, m: maps[0], li: 0, n: null, r: J(F.hatchFromCell(undefined, maps[0], loopsets[0])) });
out.grid = [];
for (const [name, c] of cells) { if (!c.cell || !c.cell.segs) continue; for (const flip of [false, true]) out.grid.push({ name, flip, segs: c.cell.segs, box: c.cell.box, xs: c.cell.xs, ys: c.cell.ys, r: J(F.gridEdges(c.cell.segs, c.cell.box, c.cell.xs, c.cell.ys, flip)) }); }
out.lines = [[[{ dy: 2 }, { dy: -4 }, { dy: 0 }], 100], [[], 10], [[{ dy: 1e-9 }], 5], [[{ dy: NaN }], 5]].map(([f, d]) => ({ f: J(f), d, r: F.linesOver(f, d) }));
// tileLines
const sqTile = { U: [4, 0], V: [0, 4], scale: 1.5875, polys: [[[0, 0], [4, 0], [4, 4], [0, 4]]] };
const tiles = [sqTile, { U: [8, 0], V: [0, 4], scale: 1, polys: [[[0, 0], [4, 0], [4, 2], [0, 2]], [[4, 2], [8, 2], [8, 4], [4, 4]]] }, { U: [4, 0], V: [0, 2], scale: 1.5875, polys: [[[0, 0], [4, 0], [4, 2], [0, 2]]] },
  { U: [3, 1], V: [0, 2], scale: 1.5875, aspect: Math.sqrt(3), polys: [[[2, 0], [1, 1], [-1, 1], [-2, 0], [-1, -1], [1, -1]]] }, { U: [16, 0], V: [0, 16], scale: 2, strokes: [[1, 1, 5, 5], [0, 8, 16, 8], [3, 0, 3, 16]] },
  { U: [8, 0], V: [4, 8], scale: 1.0, polys: [[[2, 0], [4, 0], [6, 2], [6, 4], [4, 6], [2, 6], [0, 4], [0, 2]]] }, { U: [4, 0], V: [0, 4], scale: 1, polys: [] }, { U: [16, 0], V: [0, 16], scale: 0.5, aspect: 2, strokes: [[2, 3, 9, 3], [1, 1, 4, 7]] }];
out.tiles = tiles.map((t) => ({ t: J(t), r: J(H.tileLines(t)) }));
out.tileEdges = tiles.filter((t) => t.polys).map((t) => ({ polys: t.polys, U: t.U, V: t.V, r: J(H.tileEdges(t.polys, t.U, t.V)) }));
out.gcd = [[12, 18], [0, 5], [5, 0], [0, 0], [-4, 6], [7, 13], [2.5, 1]].map(([a, b]) => ({ a, b, r: H.gcd(a, b), e: J(H.egcd(a, b)) }));
console.log(JSON.stringify(out));
