// The Node oracle for section-volume.js (BimCraft 0.17.0). Writes <out-dir>/section_volume_oracle.json.
//   node tests/oracle_js/section_volume.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const S = await imp(process.argv[3], 'section-volume.js');
const raws = [
  undefined, null, 5, 'x', [], {}, { box: { min: [1, 2, 3], max: [4, 5, 6] } }, { box: { min: [4, 5, 6], max: [1, 2, 3] } },
  { box: { min: '123', max: 'ab' } }, { box: { min: [null, undefined, 'x'], max: [true, '7', [8]] } }, { box: [1, 2] },
  { box: { min: { 0: 1, 1: 2, 2: 3 }, max: { 0: 5 } } }, { box: { min: [-5, -5, -5], max: [1e12, 1e12, 1e12] } },
  { box: { min: [0, 0, 0], max: [10, 10, 10] }, tilt: { x1: [30, 0], y0: [0, -45], z1: [90, -90], z0: [0, 0], bad: [1, 1], x0: 'no', y1: [NaN, 'q'] } },
  { box: { min: [0, 0, 0], max: [10, 10, 10] }, tilt: [1, 2] },
  { box: { min: [0, 0, 0], max: [4, 4, 4] }, planes: [{ az: -90, el: 30, off: 1 }, { az: 725, el: 100, off: 1e9 }, null, 5, [], { az: 'x' }, { az: 10 }, { az: 20 }, { az: 30 }, { az: 40 }] },
  { box: { min: [1, 1, 1], max: [3, 3, 3] }, planes: { 0: { az: 1 } } },
];
const sizes = [undefined, [10, 10, 10], [5, Infinity, 3], [0, 0, 0], [-1, NaN, 2], [1e12, 2, 3]];
const out = { clean: [], volume: [], planes: [], poly: [], inside: [], from: [], grips: [], specs: [], drag: [], dragBox: [] };
const cells = [];
for (const r of raws) for (const s of sizes) { const c = S.cleanCell(r, s); out.clean.push({ raw: r === undefined ? '__undef' : r, size: s ?? null, out: c, plain: S.isPlainBox(c) }); if (s && s[0] === 10) cells.push(c); }
for (const raw of [undefined, [], [{}], raws.slice(6, 10), Array.from({ length: 12 }, (_, i) => ({ box: { min: [i, 0, 0], max: [i + 1, 1, 1] } })), 'no']) for (const s of sizes) out.volume.push({ raw: raw === undefined ? '__undef' : raw, size: s ?? null, out: S.cleanVolume(raw, s) });
const pts = [[0, 0, 0], [1, 1, 1], [5, 5, 5], [10, 10, 10], [-1, 5, 5], [2.5, 2.5, 2.5], [9.99, 0.01, 5], [3, 3, 3]];
for (const c of cells) {
  const pl = S.cellPlanes(c), P = S.polyhedron(pl);
  out.planes.push({ cell: c, out: pl, centre: S.centreOf(c.box) });
  out.poly.push({ cell: c, out: P });
  out.inside.push({ cell: c, r: pts.map((p) => [S.inside(pl, p), S.inside(pl, p, 0.5), S.insideAny([pl, S.cellPlanes(cells[0])], p), S.insideAny([], p)]) });
}
for (const [n, p, box] of [[[1, 0, 0], [5, 0, 0], { min: [0, 0, 0], max: [10, 10, 10] }], [[0, 0, 1], [1, 1, 3], { min: [0, 0, 0], max: [4, 4, 4] }], [[-1, -1, 0], [0, 0, 0], { min: [0, 0, 0], max: [2, 2, 2] }], [[0, 0, 0], [1, 1, 1], { min: [0, 0, 0], max: [2, 2, 2] }], [[0, 0, 5], [0, 0, 0], { min: [0, 0, 0], max: [2, 2, 2] }], [[1, 2, 3], [4, 5, 6], { min: [0, 0, 0], max: [8, 8, 8] }], [[0, -1, 0.5], [0, 0, 0], { min: [-1, -1, -1], max: [1, 1, 1] }]]) out.from.push({ in: [n, p, box], out: S.planeFromPoint(n, p, box) });
for (const b of [{ min: [0, 0, 0], max: [1, 2, 3] }, { min: [-1, 5, 2], max: [4, 5, 9] }]) out.grips.push({ box: b, out: S.boxGrips(b) });
const gsets = [[[0, 1, 2, 3, 4, 5]], [[0, 1, 2, 3, 4, 5], [6, 7, 8, 9, 10, 11]], [[0, 1, 2, 3, 4, 5, 6], [7, 8, 9, 10, 11, 12], [13, 14, 15]], [[]], []];
for (const g of gsets) {
  const m = S.modelSpec(g); out.specs.push({ g, model: m, key: S.specKey(m), glsl: S.clipGlsl(m), caps: g.map((_, c) => g[c].slice(0, 3).map((i) => { const cs = S.capSpec(g, c, i); return { c, i, out: cs, key: S.specKey(cs.spec), glsl: S.clipGlsl(cs.spec) }; })).flat() });
}
out.specs.push({ g: 'none', key: S.specKey(null), keyU: S.specKey(undefined), glsl: S.clipGlsl({ groups: [[]], clauses: [[]] }) });
const rays = [{ o: [0, 0, 10], d: [0, 0, -1] }, { o: [5, 5, 10], d: [0, 0.3, -1] }, { o: [0, 0, 0], d: [1, 0, 0] }, { o: [-5, 2, 3], d: [1, 0.1, -0.1] }, { o: [1, 1, 1], d: [0, 0, 0] }, { o: [0, 0, 5], d: [1, 1, 0] }, { o: [3, -4, 8], d: [0.1, 0.5, -1] }];
for (const ray of rays) for (const axes of [[0], [1], [2], [0, 1], [0, 2], [1, 2], [0, 1, 2], []]) for (const view of [[0, 0, -1], [1, 1, -1], [0, 0, 0]]) out.drag.push({ ray, start: [1, 2, 3], axes, view, out: S.dragDelta(ray, [1, 2, 3], axes, view) });
for (const faces of [[[0, 0]], [[0, 1]], [[1, 1], [2, 0]], [[0, 0], [1, 0], [2, 0]], [[0, 1], [0, 0]]]) for (const delta of [[1, 1, 1], [-5, -5, -5], [100, 100, 100], [0.001, 0, 0]]) for (const size of [undefined, [10, 10, 10], [3, Infinity, 2]]) {
  const box = { min: [1, 1, 1], max: [4, 4, 4] };
  out.dragBox.push({ box, faces, delta, size: size ?? null, out: S.dragBox(box, faces, delta, size), out2: S.dragBox(box, faces, delta, size, 1) });
}
write(process.argv[2], 'section_volume_oracle.json', out);
