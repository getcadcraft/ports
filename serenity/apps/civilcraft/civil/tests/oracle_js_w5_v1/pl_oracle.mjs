// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs pl_oracle.mjs > ../data/landscape_planted_oracle.json   (APP defaults to ./app)
// landscape/areas.js clipRegion, landscape/planted.js (cleanAreas, areaDefaults, obstacles, areaRegion, areaFill, areaQuantities, areaQuantityItems,
// areaGradeItems, areaElements), landscape/planting.js placed, and site3d.js siteInput's landscape.plants (site3d-landscape.js landscapeInput), on a
// project with a palette of seed species, plants, beds, hedges, planted areas that clip around paving, and a ground.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const AR = await imp('landscape/areas.js'), PA = await imp('landscape/planted.js'), PL = await imp('landscape/planting.js'), PJ = await imp('project.js'), S3 = await imp('site3d.js');
const HS = await imp('landscape/hardscape.js');
const seed = JSON.parse(readFileSync(resolve(APP, 'landscape/plants-seed.json'), 'utf8'));
const num = (v) => (Number.isFinite(v) ? v : 0);
const sumNum = (v) => (typeof v === 'number' ? num(v) : Array.isArray(v) ? v.reduce((a, x) => a + sumNum(x), 0) : v && typeof v === 'object' ? Object.values(v).reduce((a, x) => a + sumNum(x), 0) : 0);
const head = (a, n = 5) => ({ n: a.length, first: a.slice(0, n), last: a.slice(-n) });
const sq = (x, y, w, h) => [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }];

// ---- clipRegion
const regionOf = (r, probes) => {
  const ins = probes.map((p) => (r.inside(p.x, p.y) ? 1 : 0)).join('');
  const nr = probes.map((p) => { const d = r.near(p.x, p.y); return Number.isFinite(d) ? d : 'inf'; });
  return { area: r.area, perimeter: r.perimeter, outlineLength: r.outlineLength, cutLength: r.cutLength, capped: r.capped, edges: head(r.edges.map((e) => [e.a.x, e.a.y, e.b.x, e.b.y, e.from]), 4), edgeSum: sumNum(r.edges.map((e) => [e.a.x, e.a.y, e.b.x, e.b.y])), cuts: r.edges.filter((e) => e.from === 'cut').length, ins, near: nr };
};
const grid = []; for (let y = -2; y <= 22; y += 2.5) for (let x = -2; x <= 22; x += 2.5) grid.push({ x, y });
const clipCases = [
  ['square', sq(0, 0, 20, 20), []],
  ['one hole', sq(0, 0, 20, 20), [sq(5, 5, 6, 6)]],
  ['two overlapping holes', sq(0, 0, 20, 20), [sq(4, 4, 8, 8), sq(8, 8, 8, 8)]],
  ['hole sticking out', sq(0, 0, 20, 20), [sq(15, 15, 10, 10)]],
  ['hole outside', sq(0, 0, 20, 20), [sq(30, 30, 5, 5)]],
  ['hole covers outline', sq(0, 0, 20, 20), [sq(-5, -5, 30, 30)]],
  ['hole equal to outline', sq(0, 0, 20, 20), [sq(0, 0, 20, 20)]],
  ['clockwise outline, triangle hole', [...sq(0, 0, 20, 20)].reverse(), [[{ x: 5, y: 5 }, { x: 15, y: 5 }, { x: 10, y: 14 }]]],
  ['concave', [{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 20 }, { x: 10, y: 8 }, { x: 0, y: 20 }], [sq(2, 1, 4, 3)]],
  ['hole sharing an edge', sq(0, 0, 20, 20), [sq(0, 0, 10, 20)]],
  ['hole touching the corner', sq(0, 0, 20, 20), [sq(15, 15, 5, 5)]],
  ['degenerate hole', sq(0, 0, 20, 20), [[{ x: 1, y: 1 }, { x: 2, y: 2 }, { x: 3, y: 3 }], [{ x: 1, y: 1 }, { x: 2, y: 2 }]]],
  ['two points', [{ x: 0, y: 0 }, { x: 1, y: 1 }], []],
  ['nan point', [{ x: 0, y: 0 }, { x: 20, y: NaN }, { x: 20, y: 0 }, { x: 20, y: 20 }, { x: 0, y: 20 }], [null, sq(5, 5, 2, 2)]],
  ['no holes arg', sq(0, 0, 5, 5), undefined],
];
const clip = clipCases.map(([name, o, h]) => ({ name, ...regionOf(AR.clipRegion(o, h), grid) }));
clip.push({ name: 'capped at 10 edges', ...regionOf(AR.clipRegion(sq(0, 0, 20, 20), [sq(4, 4, 8, 8), sq(8, 8, 8, 8)], { maxEdges: 10 }), grid) });
clip.push({ name: 'capped at 5', ...regionOf(AR.clipRegion(sq(0, 0, 20, 20), [sq(4, 4, 8, 8), sq(8, 8, 8, 8)], { maxEdges: 5 }), grid) });
const helpers = { polyArea: [sq(0, 0, 4, 3), [...sq(0, 0, 4, 3)].reverse(), []].map((p) => AR.polyArea(p)), pointIn: [[2, 1], [5, 1], [0, 0], [4, 3], [2, 3]].map(([x, y]) => AR.pointIn(x, y, sq(0, 0, 4, 3))),
  segCross: [[{ x: 0, y: 0 }, { x: 4, y: 4 }, { x: 0, y: 4 }, { x: 4, y: 0 }], [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 0, y: 1 }, { x: 4, y: 1 }], [{ x: 0, y: 0 }, { x: 2, y: 0 }, { x: 2, y: 0 }, { x: 2, y: 3 }], [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 2, y: -1 }, { x: 2, y: 1 }], [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 1, y: -1 }, { x: 1, y: 0 }]].map(([a, b, c, d]) => AR.segCross(a, b, c, d)) };

// ---- planted.js on plain inputs
const raw = [
  { id: 'l1', kind: 'lawn', name: 'Front lawn', pts: sq(10, 10, 30, 20) },
  { id: 'l2', kind: 'bed', pts: sq(50, 10, 20, 20), mix: [{ key: 'acer-campestre', pct: 60, cv: 'x1' }, { key: 'abelia-x-grandiflora', pct: 40, sup: 'c5' }, { key: 'BAD KEY', pct: 10 }, { key: 'x', pct: 0 }], spacing: 2.5, buildup: { topsoil: 0.4, mulch: 0.1, membrane: true, edging: 'timber' }, angle: -30, seed: 7, level: 101.5 },
  { id: 'l3', kind: 'nonsense', name: 'x'.repeat(200), pts: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }], pattern: 'square', angle: 725, seed: 2.5, clip: false, spacing: 0.01 },
  { id: 'l4', kind: 'meadow', pts: [{ x: 0, y: 0 }, { x: 1, y: 0 }], mix: [] },
  { id: 'bad', kind: 'bed', pts: sq(0, 0, 3, 3) }, null, 5, { id: 'l5', pts: [{ x: NaN, y: 0 }, { x: 1, y: 1 }, { x: 2, y: 2 }, { x: 3, y: 3 }], buildup: { topsoil: -1, mulch: 200, membrane: 'yes', edging: 'gold' } },
  { id: 'l6', kind: 'groundcover', name: 'tab\there', pts: sq(100, 100, 5, 5), link: { source: 'x' } },
];
const cleaned = { m: PA.cleanAreas(raw, 'm'), ft: PA.cleanAreas(raw, 'ft'), notArray: PA.cleanAreas('x', 'm') };
const defaults = ['lawn', 'bed', 'meadow', 'groundcover', 'other'].flatMap((k) => ['m', 'ft'].map((u) => [k, u, PA.areaDefaults(k, u)]));

// ---- the project
const rows = ['acer-campestre', 'abelia-x-grandiflora', 'elaeagnus-x-ebbingei', 'erica-carnea', 'carex-morrowii', 'clematis-armandii', 'quercus-coccifera'].map((k) => seed.species.find((s) => s.key === k));
const own = { ...seed.species.find((s) => s.key === 'carex-testacea'), key: 'carex-own', own: { model: 'm1' } };
const palette = [...rows, own];
const p = new PJ.Project();
p.state.units = 'm';
const ground = []; let nn = 1;
for (let x = 0; x <= 200; x += 10) for (let y = -100; y <= 150; y += 10) ground.push({ n: String(nn++), x, y, z: 100 + x * 0.01 + y * 0.004, d: 'G' });
p.setPoints(ground, 'ground');
const hard = HS.cleanHardscape([
  { id: 'l20', kind: 'paving', name: 'Plaza', pts: sq(20, 14, 10, 8) },
  { id: 'l21', kind: 'path', name: 'Path', pts: [{ x: 5, y: 20 }, { x: 45, y: 24 }, { x: 80, y: 16 }], width: 2 },
  { id: 'l22', kind: 'wall', name: 'Wall', pts: [{ x: 55, y: 5 }, { x: 55, y: 28 }], thickness: 0.4 },
  { id: 'l23', kind: 'kerb', name: 'Kerb', pts: [{ x: 60, y: 12 }, { x: 68, y: 12 }], width: 0.2 },
  { id: 'l24', kind: 'steps', name: 'Steps', pts: [{ x: 58, y: 18 }, { x: 66, y: 18 }], width: 3 },
  { id: 'l25', kind: 'ramp', name: 'Ramp', pts: [{ x: 62, y: 22 }, { x: 70, y: 22 }], width: 2 },
], 'm');
const lsRaw = {
  palette,
  plants: [{ id: 'l10', key: 'acer-campestre', x: 15, y: -40 }, { id: 'l11', key: 'carex-own', x: 25, y: -40, z: 99.5 }, { id: 'l12', key: 'no-such-species', x: 35, y: -40 }, { id: 'l13', key: 'quercus-coccifera', x: 45, y: -40, cv: 'a', sup: 'b' }, { id: 'l14', key: 'erica-carnea', x: 500, y: 500 }],
  beds: [{ id: 'l15', name: 'Bed A', pts: sq(100, -60, 30, 20), mix: [{ key: 'abelia-x-grandiflora', pct: 70 }, { key: 'erica-carnea', pct: 30 }], seed: 3 },
    { id: 'l16', pts: sq(140, -60, 20, 20), mix: [{ key: 'carex-morrowii', pct: 100 }], spacing: 1.2, pattern: 'square', angle: 20 }],
  hedges: [{ id: 'l17', name: 'Hedge', pts: [{ x: 100, y: -20 }, { x: 160, y: -10 }], key: 'elaeagnus-x-ebbingei' }, { id: 'l18', pts: [{ x: 100, y: 0 }, { x: 130, y: 0 }, { x: 130, y: 20 }], key: 'elaeagnus-x-ebbingei', rows: 2, rowGap: 0.6, spacing: 0.8 }],
  hardscape: hard,
  areas: [
    { id: 'l30', kind: 'lawn', name: 'Lawn', pts: sq(10, 10, 30, 20) },
    { id: 'l31', kind: 'bed', name: 'Planted', pts: sq(50, 8, 25, 22), mix: [{ key: 'abelia-x-grandiflora', pct: 50 }, { key: 'erica-carnea', pct: 50 }], seed: 5, level: 101.2 },
    { id: 'l32', kind: 'meadow', pts: sq(100, 30, 40, 30), mix: [{ key: 'carex-morrowii', pct: 100 }], pattern: 'square', angle: 15, spacing: 1.5, clip: false },
    { id: 'l33', kind: 'groundcover', pts: [{ x: 5, y: 12 }, { x: 45, y: 12 }, { x: 45, y: 28 }, { x: 5, y: 28 }], mix: [{ key: 'erica-carnea', pct: 100 }], seed: 9, buildup: { topsoil: 0.2, mulch: 0.05, membrane: true, edging: 'steel' } },
  ],
};
const ls = PL.cleanLandscape(lsRaw, 'm', (rows2) => rows2);
p.state.landscape = ls;
p.h.reset(p.state);
const index = PL.speciesIndex([], ls.palette);
const fillSum = (f) => ({ n: f.pts.length, sum: sumNum(f.pts.map((q) => [q.x, q.y])), head: head(f.pts.map((q) => [q.x, q.y, q.key]), 3), counts: f.counts, mixCounts: f.mixCounts ?? null, spacing: f.spacing, area: f.area, capped: f.capped });
const obstacles = PA.obstacles(ls);
const areas = ls.areas.map((a) => {
  const region = PA.areaRegion(a, ls), fill = PA.areaFill(a, ls, index, 'm', region), q = PA.areaQuantities(a, ls, index, 'm');
  return { id: a.id, region: regionOf(region, grid), fill: fillSum(fill), q: { area: q.area, perimeter: q.perimeter, edging: q.edging, topsoil: q.topsoil, mulch: q.mulch, membrane: q.membrane, plants: q.plants, mixCounts: q.mixCounts, counts: q.counts, clipped: q.clipped } };
});
const items = { m: PA.areaQuantityItems(ls, index, 'm'), ft: PA.areaQuantityItems(ls, index, 'ft') };
const elements = PA.areaElements(ls, index, 'm', { zAt: (x, y) => 100 + x * 0.01 + y * 0.004 });
const elementsNoZ = PA.areaElements(ls, index, 'm');
const gradeItems = PA.areaGradeItems(ls).map((g) => ({ id: g.id, kind: g.kind, name: g.name, patch: g.patch() }));
const scene = PA.areaScene(ls, index, 'm').map((s) => ({ id: s.a.id, area: s.region.area, n: s.fill.pts.length }));
// ---- placed
const zAt = (x, y) => (x > 150 ? null : 100 + x * 0.01 + y * 0.004);
const pl = (z) => { const r = PL.placed(ls, index, 'm', z); const by = {}; for (const q of r) by[q.from] = (by[q.from] || 0) + 1; return { n: r.length, by, sum: sumNum(r.map((q) => [q.x, q.y, q.z])), nullZ: r.filter((q) => q.z === null).length, head: head(r.map((q) => [q.x, q.y, q.z, q.key, q.from, q.id]), 4) }; };
const placedOut = { noZ: pl(null), zAt: pl(zAt), ft: (() => { const r = PL.placed(ls, index, 'ft', null); return { n: r.length, sum: sumNum(r.map((q) => [q.x, q.y])) }; })() };
// ---- siteInput landscape plants, with the project's own list, and with the seed as the species index
const si = (opts) => { const inp = S3.siteInput(p, opts); return { unknown: inp.landscape.unknown, n: inp.landscape.plants.length, sum: sumNum(inp.landscape.plants.map((q) => [q.x, q.y, q.z, q.h, q.s])), nullZ: inp.landscape.plants.filter((q) => q.z === null).length, head: head(inp.landscape.plants, 6), owners: [...new Set(inp.landscape.plants.map((q) => q.owner.kind + ':' + q.owner.id + ':' + q.owner.name))], seeds: head(inp.landscape.plants.map((q) => q.seed), 3), hard: inp.landscape.hard.length }; };
const siteOut = { plain: si({}), withSeed: si({ species: PL.speciesIndex(seed.species, ls.palette) }) };
p.state.landscape = { ...ls, show: 'young', plants3d: 'simple' };
siteOut.young = si({});
p.state.landscape = { ...ls, show: 'plant', plants3d: 'forms' };
siteOut.plant = si({});
console.log(JSON.stringify({ clip, helpers, cleaned, defaults, obstacles, areas, items, elements, elementsNoZ, gradeItems, scene, placed: placedOut, site: siteOut, ls }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
