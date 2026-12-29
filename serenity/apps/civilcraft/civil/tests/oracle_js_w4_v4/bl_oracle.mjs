// APP=<0.17.0 app folder> node --import ./loader.mjs bl_oracle.mjs > ../data/breakline_item_oracle.json   (APP defaults to ./app)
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


const p = new PJ.Project();
const ground = []; let nn = 1;
for (let x = 0; x <= 200; x += 10) for (let y = 0; y <= 160; y += 10) ground.push({ n: String(nn++), x, y, z: 100, d: 'G' });
p.setPoints(ground, 'ground');
p.state.units = 'ft';
p.state.pads = [{ id: 'pd1', name: 'Pad A', pts: [{ x: 40, y: 40, z: 110 }, { x: 80, y: 40, z: 110 }, { x: 80, y: 80, z: 110 }, { x: 40, y: 80, z: 110 }], z: 110, cut: 2, fill: 3 }];
const L = (id, name, pts, use, closed = false) => ({ id, name, pts: pts.map(([x, y, z]) => ({ x, y, z })), closed, use });
p.state.features = [
  L('f1', 'Swale across the pad', [[20, 60, 104], [60, 60, 106], [100, 60, 104]], 'design'),
  L('f2', 'Ridge off the ground', [[300, 10, 120], [320, 20, 120]], 'design'),
  L('f3', 'Ramp half on', [[150, 100, 101], [190, 100, 103], [230, 100, 105]], 'design'),
  L('f4', 'Existing line', [[10, 10, 100], [50, 10, 100]], 'eg'),
  L('f5', 'Closed design', [[110, 110, 108], [130, 110, 108], [130, 130, 108]], 'design', true),
  L('f6', 'Single', [[5, 5, 100]], 'design'),
];
p.state.features[5].pts.push({ x: 6, y: 5, z: 100 });
p.h.reset(p.state);
const g = p.graded();
const probes = [[20, 60], [40, 60], [60, 60], [80, 60], [100, 60], [150, 100], [170, 100], [190, 100], [60, 45], [60, 75], [120, 120], [10, 10], [60, 20]];
const out = { state: { units: p.state.units, pads: p.state.pads, features: p.state.features }, items: g.items.map((it) => ({ id: it.id, kind: it.kind, name: it.name, problems: it.problems })), z: probes.map(([x, y]) => g.surface ? g.surface.elevationAt(x, y) : null), notes: g.report?.notes, errors: g.report?.errors,
  tris: g.surface ? g.surface.tris.length / 3 : null, regions: g.regions?.length ?? null };
console.log(JSON.stringify(out));
