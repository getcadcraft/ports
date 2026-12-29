// node --import ./loader.mjs gg_oracle.mjs > graded_surface_oracle.json   (APP = the 0.17.0 app folder; default ./app)
// gradedSurface (0.17: overlay patches, terrain pieces with priorBreaklines, outsideRuns, owners, final) on scenarios whose specs are
// part of the output, so the Rust test builds the same inputs.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const T = await imp('tin.js'), G = await imp('grading.js'), TN = await imp('terrains.js');
const build = (inp) => T.buildSurface({ ...inp, boundary: null });
const sq = (x0, y0, x1, y1, z = 100) => [{ x: x0, y: y0, z }, { x: x1, y: y0, z }, { x: x1, y: y1, z }, { x: x0, y: y1, z }];
const plane = (x, y) => 100 + 0.03 * x + 0.02 * y + 0.4 * Math.sin(x / 9) * Math.cos(y / 7);
const grid = (n, step) => { const pts = []; for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) pts.push({ x: i * step, y: j * step, z: plane(i * step, j * step) }); return pts; };
const base = { points: grid(13, 10), breaklines: [
  { name: 'ridge', pts: [{ x: 5, y: 5, z: plane(5, 5) }, { x: 115, y: 105, z: plane(115, 105) }] },
  { name: 'road', pts: [{ x: 0, y: 60, z: 110 }, { x: 120, y: 60, z: 112 }] },
  { name: 'supp', terrainSupport: true, pts: [{ x: 70, y: 20, z: 103 }, { x: 80, y: 20, z: 103 }, { x: 90, y: 20, z: 104 }, { x: 100, y: 20, z: 104 }] },
] };
const feat = (id, name, pts, closed = false) => ({ id, name, pts, closed });
const ring = (x0, y0, x1, y1, f) => sq(x0, y0, x1, y1).map((p) => ({ ...p, z: f(p.x, p.y) }));
const terrainFeatures = [
  feat('f1', 'bnd1', ring(60, 30, 100, 70, (x, y) => 104 + 0.05 * (x - 60)), true),
  feat('f2', 'hole1', ring(72, 42, 88, 58, () => 106), true),
  feat('f3', 'mid', [{ x: 60, y: 50, z: 104 }, { x: 72, y: 50, z: 106 }, { x: 88, y: 50, z: 106 }, { x: 100, y: 50, z: 109 }]),
  feat('f4', 'bnd2', ring(90, 55, 118, 95, () => 108), true),
  feat('f5', 'line2', [{ x: 90, y: 75, z: 108 }, { x: 118, y: 75, z: 111 }]),
];
const terrains = [
  { id: 'tn1', name: 'T1', on: true, features: ['f3'], points: [], boundary: 'f1', holes: ['f2'] },
  { id: 'tn2', name: 'T2', on: true, features: ['f5'], points: [], boundary: 'f4', holes: [] },
];
const pad = { name: 'Pad A', pts: sq(15, 15, 45, 40).map(({ x, y }) => ({ x, y })), z: 102, cut: 2, fill: 2 };
const sample = (s) => { const o = []; for (let y = 3; y < 110; y += 12.5) for (let x = 3; x < 118; x += 12.5) o.push(s.elevationAt(x, y, 1e-6)); return o; };
const dumpSurf = (s) => s && { stats: (({ points, triangles, minZ, maxZ, area2d, area3d }) => ({ points, triangles, minZ, maxZ, area2d, area3d }))(s.stats()), sample: sample(s) };
const dumpBl = (b) => ({ name: b.name, ts: !!b.terrainSupport, n: b.pts.length, sx: b.pts.reduce((a, p) => a + p.x, 0), sy: b.pts.reduce((a, p) => a + p.y, 0), sz: b.pts.reduce((a, p) => a + p.z, 0) });
const dumpReg = (r) => r && r.map((p) => ({ x: p.x, y: p.y }));
function run(name, spec, mk) {
  const bt = T.buildSurface({ points: spec.base.points, breaklines: spec.base.breaklines });
  const items = mk(spec);
  const r = G.gradedSurface(bt.surface, spec.base.points, spec.base.breaklines, items, build);
  const info = r.items.map((i) => (i && typeof i === 'object' ? { terrain: !!i.terrain, inside: i.inside ?? null, holes: i.holes ?? null } : null));
  return { name, spec, r: {
    surface: dumpSurf(r.surface), notes: r.report.notes.length, errors: r.report.errors.length, items: r.report.items.map((i) => ({ name: i.name, problems: i.problems })),
    regions: r.regions.map(dumpReg), owners: r.owners, info,
    final: r.final ? { points: r.final.points.length, sz: r.final.points.reduce((a, p) => a + p.z, 0), breaklines: r.final.breaklines.map(dumpBl) } : null,
  } };
}
const out = [];
const specBase = { base, features: terrainFeatures, terrains, pad };
const tItem = (spec, i) => TN.terrainItem(spec.terrains[i], () => TN.buildTerrain(spec.terrains[i], spec.features, []));
// kind: 'pad' | 'terrain:<i>' | 'overlay' | 'fail' | 'info:<kind>'
const make = (spec) => spec.items.map((it) => {
  if (it.kind === 'pad') return { ...spec.pad, name: spec.pad.name };
  if (it.kind.startsWith('terrain:')) return tItem(spec, Number(it.kind.slice(8)));
  if (it.kind === 'overlay') return { name: 'Overlay', patch: () => ({ overlay: true, problems: [], breaklines: it.lines, info: { overlay: true } }) };
  if (it.kind === 'overlay-fail') return { name: 'Bad overlay', patch: () => ({ overlay: true, problems: ['no good'], breaklines: it.lines, info: {} }) };
  if (it.kind === 'fail') return { name: 'Failing', patch: () => ({ problems: ['it failed'], region: null, points: [], breaklines: [], info: { x: 1 } }) };
  if (it.kind === 'info-terrain') return { ...tItem(spec, 0), infoOnly: true };
  if (it.kind === 'poly') return { name: 'Poly', patch: () => ({ problems: [], region: it.region, points: it.points, breaklines: it.breaklines, info: { poly: it.region } }) };
  throw new Error(it.kind);
});
const ov = [{ name: 'ovl', pts: [{ x: 74, y: 20, z: 105 }, { x: 85, y: 22, z: 105 }, { x: 96, y: 18, z: 106 }] }];
const ov2 = [{ name: 'ovl2', pts: [{ x: 0, y: 100, z: 120 }, { x: 60, y: 100, z: 120 }] }];
const scen = {
  pad_only: [{ kind: 'pad' }],
  terrain1: [{ kind: 'terrain:0' }],
  terrain12: [{ kind: 'terrain:0' }, { kind: 'terrain:1' }],
  pad_t1_t2: [{ kind: 'pad' }, { kind: 'terrain:0' }, { kind: 'terrain:1' }],
  t2_then_t1: [{ kind: 'terrain:1' }, { kind: 'terrain:0' }],
  overlay_over_terrain: [{ kind: 'terrain:0' }, { kind: 'overlay', lines: ov }],
  overlay_alone: [{ kind: 'overlay', lines: ov2 }, { kind: 'pad' }],
  overlay_fail: [{ kind: 'overlay-fail', lines: ov }, { kind: 'pad' }],
  failing_then_pad: [{ kind: 'fail' }, { kind: 'pad' }],
  info_only: [{ kind: 'info-terrain' }, { kind: 'pad' }],
  poly_over_lines: [{ kind: 'poly', region: sq(40, 50, 90, 70), points: [{ x: 50, y: 55, z: 108 }, { x: 80, y: 65, z: 109 }], breaklines: [{ name: 'edge', pts: [...sq(40, 50, 90, 70, 108), { x: 40, y: 50, z: 108 }] }, { name: 'a', pts: [{ x: 50, y: 55, z: 108 }, { x: 80, y: 65, z: 109 }] }] }],
  nothing: [],
};
for (const [k, items] of Object.entries(scen)) out.push(run(k, { ...specBase, items }, make));
console.log(JSON.stringify(out));
