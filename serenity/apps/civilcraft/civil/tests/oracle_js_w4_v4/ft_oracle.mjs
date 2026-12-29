// APP=<0.17.0 app folder> node --import ./loader.mjs ft_oracle.mjs > ../data/feature_templates_17_project_oracle.json   (APP defaults to ./app)
// feature-templates.js installFeatureTemplates (refPoints, featureTemplateRig, featureTemplateLines) and feature-groups.js groupBuilt with a
// feature template and an intersection grading, run on the project of ix_oracle.mjs plus a ground of points and templates.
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
p.state.featureGroups = [
  { id: 'fg1', name: 'Group with template', on: true, members: [{ kind: 'line', id: 'f1' }, { kind: 'template', id: 'ft2' }, { kind: 'template', id: 'ft16' }, { kind: 'template', id: 'ft13' }], boundary: null },
  { id: 'fg2', name: 'Intersection', on: true, ix: true, members: [{ kind: 'offset', id: 'oa1' }, { kind: 'curve', id: 'rt1' }, { kind: 'offset', id: 'oa4', meet: 'a2' }], holes: [] },
  { id: 'fg3', name: 'Boxed', on: true, ixg: true, members: [{ kind: 'line', id: 'f7' }, { kind: 'line', id: 'f8' }], holes: [] },
];
p.state.features.push({ id: 'f7', name: 'Box a', pts: [{ x: 0, y: 40, z: 100 }, { x: 40, y: 40, z: 100 }], closed: false, use: 'off' }, { id: 'f8', name: 'Box b', pts: [{ x: 40, y: 40.8, z: 100 }, { x: 40, y: 80, z: 100 }, { x: 0, y: 80, z: 100 }, { x: 0, y: 40.4, z: 100 }], closed: false, use: 'off' });
p.h.reset(p.state);
const cp = (x) => JSON.parse(JSON.stringify(x));
const sumPts = (pts) => ({ n: pts.length, first: pts.slice(0, 2), last: pts.slice(-2), sum: pts.reduce((s, q) => s + q.x * 1.3 + q.y * 0.7 + (q.z ?? 0) * 2.1, 0) });
const out = { state: cp({ units: p.state.units, alignments: p.state.alignments, offsetAlignments: p.state.offsetAlignments, curveReturns: p.state.curveReturns, features: p.state.features, templates: p.state.templates, featureTemplates: p.state.featureTemplates, featureGroups: p.state.featureGroups }), ground: { n: ground.length } };
out.applied = p.ftApplied().map((x) => x.id);
out.rigs = p.state.featureTemplates.map((ft) => {
  const r = p.featureTemplateRig(ft);
  if (!r.ok) return { id: ft.id, ok: false, problems: r.problems };
  const a = r.asm;
  return { id: ft.id, ok: true, problems: r.problems, length: r.length, alLen: r.al.length, alStart: r.al.start, pvis: r.prof.pvis.length, profStart: r.prof.start, profEnd: r.prof.end, line: r.line,
    asm: { cut: a.cut, fill: a.fill, step: a.step, stationStep: a.stationStep, extraStations: a.extraStations, from: a.from ?? null, to: a.to ?? null, regions: a.regions, templates: [...a.templates.keys()],
      ranges: a.ranges.map((q) => ({ ...q, line: q.line ? sumPts(q.line) : undefined })), lane: a.lane, shoulder: a.shoulder } };
});
out.refPoints = ['f1', 'f4', 'f6', 'f9', 'a1', 'oa1', 'rt1', 'rt3', 'a77', 'f99'].map((id) => ({ id, pts: sumPts(p.refPoints(id)) }));
out.lines = p.state.featureTemplates.map((ft) => ({ id: ft.id, lines: p.featureTemplateLines(ft).map((b) => ({ name: b.name, pts: sumPts(b.pts) })) }));
out.groups = p.state.featureGroups.map((g) => { const B = p.groupBuilt(g); return { id: g.id, problems: B.problems, notes: B.notes, hasSurface: !!B.surface, tris: B.surface ? B.surface.tris?.length ?? null : null, stats: B.stats, outer: B.outer ? sumPts(B.outer) : null, holes: (B.holes || []).length, counts: B.counts }; });
out.deps = { ft: p.featureTemplateDeps().length > 0 };
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
