// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs si_oracle.mjs > ../data/site_input_oracle.json   (APP defaults to ./app; supersedes oracle_js_w4_v4/si_oracle.mjs, which lacks sumComps, before, tie and perBody)
// site3d.js siteInput(project) and buildSite3D on the project of ft_oracle.mjs plus a terrain template, a Landscape workspace with paving,
// a path and a ramp, and a pipe network with structure types: the corridor sections (det, comps), walls, templates, hard and structure types, and the scene they make.
// (copy of the intersection oracle header) (lineRef, curveReturn, placeOn, pointOn, refLine, lineAsFeature, ixParts, syncRuled) and
// createRuledSync, run on a small project (a main road, a cross road, a curved road, offset alignments, curve returns, ruled lines).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse((await import('node:fs')).readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const TP = await imp('templates.js');
const PJ = await imp('project.js'), OA = await imp('offset-alignment.js'), CR = await imp('curve-return.js'), IX = await imp('intersection-corridor.js'), LL = await imp('line-limits.js');
const al = (id, name, pis, z0, z1, L) => ({ id, name, pis, start: 0, pvis: z0 === null ? [] : [{ sta: 0, z: z0 }, { sta: L, z: z1 }] });
const mk = () => {
  const p = new PJ.Project();
  const s = p.state;
  s.units = 'm';
  s.alignments = [
    al('a1', 'Main', [{ x: 0, y: 0 }, { x: 200, y: 0 }], 100, 104, 200),
    al('a2', 'Cross', [{ x: 100, y: -100 }, { x: 100, y: 100 }], 101, 99, 200),
    al('a3', 'Curved', [{ x: 0, y: 50 }, { x: 120, y: 50, r: 40 }, { x: 180, y: 120 }], 98, 102, 170),
    al('a4', 'Flat', [{ x: 20, y: 30 }, { x: 180, y: 30 }], null, null, 0),
  ];
  const oa = [
    { id: 'oa1', name: 'Main edge', parent: 'a1', hz: [{ sta: 0, off: 5 }, { sta: 200, off: 8 }], vt: [{ sta: 0, z: 100.5 }, { sta: 100, z: 102.4 }, { sta: 200, z: 104.5 }], from: 20, to: 180 },
    { id: 'oa2', name: 'Curved edge', parent: 'a3', hz: [{ sta: 0, off: -4 }] },
    { id: 'oa3', name: 'Ruled edge', parent: 'a1', hz: [{ sta: 0, off: -6 }, { sta: 200, off: -6 }], lim: { from: { x: 'a2', d: -20 }, to: { x: 'a2', d: 20 } }, tie: { x: 'a2', sta: 100 } },
    { id: 'oa4', name: 'Slope edge', parent: 'a1', hz: [{ sta: 0, off: 3 }, { sta: 200, off: 3 }], vt: [{ sta: 0, slope: -0.02 }] },
    { id: 'oa5', name: 'Orphan', parent: 'a9', hz: [{ sta: 0, off: 3 }] },
  ].map((o) => OA.cleanOffsetAlignment(o));
  s.offsetAlignments = oa;
  s.curveReturns = [
    { id: 'rt1', name: 'NE corner', a: 'a1', sa: 'R', b: 'a2', sb: 'L', kind: 1, r: [20] },
    { id: 'rt2', name: 'Edge corner', a: 'oa1', sa: 'R', b: 'a2', sb: 'L', kind: 1, r: [12] },
    { id: 'rt3', name: 'Three arcs', a: 'a1', sa: 'L', b: 'a2', sb: 'R', kind: 3, r: [30, 15, 30], o: [6, 6] },
    { id: 'rt4', name: 'Bad', a: 'a1', sa: 'R', b: 'a4', sb: 'L', kind: 1, r: [5] },
    { id: 'rt5', name: 'Gone', a: 'a1', sa: 'R', b: 'a77', sb: 'L', kind: 1, r: [5] },
  ].map((o) => CR.cleanCurveReturn(o));
  s.features = [
    { id: 'f1', name: 'Ruled a', pts: [{ x: 50, y: 3, z: 1 }, { x: 60, y: 8, z: 2 }, { x: 70, y: 9, z: 3 }], closed: false, use: 'off', ruled: { a: { on: 'a1', at: { sta: 30 } }, b: { on: 'a2', at: 'end' } } },
    { id: 'f2', name: 'Ruled x', pts: [{ x: 90, y: 1, z: 1 }, { x: 95, y: 5, z: 1 }], closed: false, use: 'off', ruled: { a: { on: 'a1', at: { x: 'a2' } }, b: { on: 'rt1', at: 'start' } } },
    { id: 'f3', name: 'Ruled d', pts: [{ x: 90, y: 1, z: 1 }, { x: 95, y: 5, z: 1 }], closed: false, use: 'off', ruled: { a: { on: 'oa3', at: { sta: 120 } }, b: { on: 'a1', at: { d: 15, x: 'a2' } } } },
    { id: 'f4', name: 'Plain', pts: [{ x: 0, y: 0, z: 1 }, { x: 10, y: 0, z: 1 }], closed: false, use: 'off' },
    { id: 'f5', name: 'Construction', pts: [{ x: 90, y: 20, z: 1 }, { x: 110, y: 20, z: 1 }], closed: false, use: 'off', construction: true },
    { id: 'f6', name: 'Island', pts: [{ x: 120, y: 10, z: 1 }, { x: 130, y: 10, z: 1 }, { x: 130, y: 20, z: 1 }], closed: true, use: 'off' },
  ];
  p.h.reset(p.state);
  return p;
};

const p = mk();
const ground = [];
let nn = 1;
for (let x = 0; x <= 200; x += 10) for (let y = -100; y <= 150; y += 10) ground.push({ n: String(nn++), x, y, z: 100 + x * 0.01, d: 'G' });
p.setPoints(ground, 'ground');
const ex = TP.exampleTemplates('m');
const tp = (kind, id) => { const t = ex.find((x) => x.kind === kind); return { ...t, id, name: id, source: 'project' }; };
p.state.templates = [tp('pavement', 'tp1'), tp('end', 'tp2')];
p.state.templates.push({ ...p.state.templates[0], id: 'tp3', name: 'tp3' });
p.h.reset(p.state);
const FT = (o) => ({ side: 'both', on: true, ...o });
p.state.featureTemplates = [
  FT({ id: 'ft1', name: 'On feature', line: 'f4', tpl: 'tp1' }),
  FT({ id: 'ft2', name: 'On main', line: 'a1', tpl: 'tp1' }),
  FT({ id: 'ft3', name: 'On edge', line: 'oa1', tpl: 'tp1', side: 'L', from: 30, to: 120 }),
  FT({ id: 'ft4', name: 'On curve', line: 'rt1', tpl: 'tp2' }),
  FT({ id: 'ft5', name: 'No end, keys, every', line: 'a1', tpl: 'tp1', noEnd: true, every: 15, keys: [33, 77.5], cut: 3, fill: 4 }),
  FT({ id: 'ft6', name: 'Controls', line: 'a1', tpl: 'tp1', ctl: [{ code: 'EOP', from: 20, to: 90, off: 4 }, { code: 'EOP', from: 120, to: 180, src: 'oa1', z: true }, { code: 'SH', from: 10, to: 60, src: 'f4' }] }),
  FT({ id: 'ft7', name: 'On gone', line: 'a77', tpl: 'tp1' }),
  FT({ id: 'ft8', name: 'No template', line: 'a1', tpl: 'nope' }),
  FT({ id: 'ft9', name: 'No profile', line: 'a4', tpl: 'tp1' }),
  FT({ id: 'ft10', name: 'Bad curve', line: 'rt4', tpl: 'tp1' }),
  FT({ id: 'ft11', name: 'Off', line: 'a3', tpl: 'tp1', on: false }),
  FT({ id: 'ft12', name: 'Feature without z', line: 'f5', tpl: 'tp1' }),
  { ...FT({ id: 'ft13', name: 'Draft', line: 'a1', tpl: 'tp1' }), draft: true },
  FT({ id: 'ft14', name: 'Short feature', line: 'f6', tpl: 'tp3', side: 'R' }),
  FT({ id: 'ft15', name: 'Site', line: 'oa4', tpl: 'tp1', ctl: [{ code: 'SH', from: 40, to: 90, off: 2 }] }),
];
p.state.features.push({ id: 'f9', name: 'Road line', pts: [{ x: 10, y: 60, z: 100 }, { x: 60, y: 70, z: 101 }, { x: 110, y: 66, z: 102.5 }, { x: 150, y: 95, z: 103 }], closed: false, use: 'off' });
p.state.featureTemplates.push(FT({ id: 'ft16', name: 'On road line', line: 'f9', tpl: 'tp1', ctl: [{ code: 'EOP', from: 30, to: 70, off: 3 }] }));

const HS = await imp('landscape/hardscape.js');
const S3 = await imp('site3d.js');
const cp = (v) => JSON.parse(JSON.stringify(v));
const terr = ex.find((x) => x.kind === 'terrain');
p.state.templates.push({ ...(terr || p.state.templates[0]), id: 'tp9', name: 'Topsoil', source: 'project' });
p.state.terrainTemplates = [{ id: 'tt1', name: 'Lawn', tpl: 'tp9', surface: 'eg', clip: null, params: {} }];
p.state.landscape = { palette: [], plants: [], beds: [], hedges: [], grading: [], hardscape: HS.cleanHardscape([
  { id: 'l1', kind: 'paving', name: 'Plaza', pts: [{ x: 20, y: -60 }, { x: 60, y: -60 }, { x: 60, y: -30 }, { x: 20, y: -30 }] },
  { id: 'l2', kind: 'path', name: 'Path', pts: [{ x: 10, y: -80 }, { x: 50, y: -70 }, { x: 90, y: -90 }], width: 2 },
  { id: 'l3', kind: 'ramp', name: 'Ramp', pts: [{ x: 120, y: -60 }, { x: 150, y: -60 }], width: 2 },
  { id: 'l4', kind: 'wall', name: 'Wall', pts: [{ x: 120, y: -90 }, { x: 160, y: -90 }] },
], 'm'), show: 'mature', label: '{name}', labels: true };
p.state.network = { name: 'Net', type: 'storm', rules: {}, structures: [{ id: 's1', x: 30, y: 100, rim: 100, inv: 97, dia: 1.2, type: 'ty1' }, { id: 's2', x: 80, y: 100, rim: 100, inv: 96.5, dia: 1.2 }], pipes: [{ id: 'p1', from: 's1', to: 's2', dia: 0.3, n: 0.013 }], types: [{ id: 'ty1', name: 'Box', shape: 'rect', wall: 0.15, w: 1.2, l: 1.2 }] };
p.h.reset(p.state);
const inp = S3.siteInput(p);
const sc = S3.buildSite3D(inp, {});
const num = (v) => (Number.isFinite(v) ? v : 0);
const sumA = (a) => { let s = 0; for (const v of a) s += num(v); return s; };
const sumObj = (v) => (typeof v === 'number' ? num(v) : Array.isArray(v) ? v.reduce((a, x) => a + sumObj(x), 0) : v && typeof v === 'object' ? Object.values(v).reduce((a, x) => a + sumObj(x), 0) : 0);
const out = {
  state: cp({ units: p.state.units, alignments: p.state.alignments, offsetAlignments: p.state.offsetAlignments, curveReturns: p.state.curveReturns, features: p.state.features, templates: p.state.templates, featureTemplates: p.state.featureTemplates, terrainTemplates: p.state.terrainTemplates, landscape: p.state.landscape, network: p.state.network }),
  corridors: inp.corridors.map((c) => ({ id: c.id, name: c.name, n: c.sections.length, det: c.sections.filter((s) => s.det).length, comps: c.sections.filter((s) => s.comps).length, region: c.sections.filter((s) => s.region !== undefined).length, sumL: sumObj(c.sections.map((s) => [s.L, s.R])), sumDet: sumObj(c.sections.map((s) => s.det || null)), sumComps: sumObj(c.sections.map((s) => s.comps || null)), before: c.sections.filter((s) => s.compsBefore !== undefined).length, tie: c.sections.filter((s) => s.tie !== undefined).length, clip: c.clip ? c.clip.length : null, warnings: c.warnings.length, fill: c.cornerFill.length })),
  perBody: inp.corridors.map((c) => { const sc1 = S3.buildSite3D({ ...inp, corridors: [c], walls: [], terrainTpl: [], tracks: [], landscape: { ...inp.landscape, hard: [], plants: [] } }, {}); const m = sc1.meshes.find((x) => x.key === 'cbodies'); return { id: c.id, tris: m ? m.indices.length / 3 : 0, pos: m ? sumA(m.positions) : 0 }; }),
  walls: inp.walls.length,
  terrainTpl: inp.terrainTpl.map((x) => ({ name: x.name, shape: x.shape.length, holes: x.holes.length, layers: x.layers.length, owner: x.owner, skip: !!x.skip })),
  hard: cp(inp.landscape.hard.map((h) => ({ kind: h.kind, owner: h.owner, n: sumObj([h.top, h.left, h.right, h.pts, h.lay, h.el?.at]), th: h.th }))),
  plants: inp.landscape.plants.length, tracks: inp.tracks.length,
  scene: { meshes: sc.meshes.map((m) => ({ key: m.key, tris: m.indices.length / 3, pos: sumA(m.positions) })), lines: sc.lines.map((l) => ({ key: l.key, n: l.positions.length / 6 })), notes: sc.notes, counts: sc.counts, bbox: sc.bbox },
};
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
