// APP=<0.17.0 app folder> node --import ./loader.mjs ix_oracle.mjs > ../data/intersection_project_oracle.json   (APP defaults to ./app)
// intersection-corridor.js installIntersections (lineRef, curveReturn, placeOn, pointOn, refLine, lineAsFeature, ixParts, syncRuled) and
// createRuledSync, run on a small project (a main road, a cross road, a curved road, offset alignments, curve returns, ruled lines).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse((await import('node:fs')).readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), OA = await imp('offset-alignment.js'), CR = await imp('curve-return.js'), IX = await imp('intersection-corridor.js'), LL = await imp('line-limits.js');
const al = (id, name, pis, z0, z1, L) => ({ id, name, pis, start: 0, pvis: z0 === null ? [] : [{ sta: 0, z: z0 }, { sta: L, z: z1 }] });
const mk = () => {
  const p = new PJ.Project();
  const s = p.state;
  s.units = 'm';
  s.alignments = [
    al('al1', 'Main', [{ x: 0, y: 0 }, { x: 200, y: 0 }], 100, 104, 200),
    al('al2', 'Cross', [{ x: 100, y: -100 }, { x: 100, y: 100 }], 101, 99, 200),
    al('al3', 'Curved', [{ x: 0, y: 50 }, { x: 120, y: 50, r: 40 }, { x: 180, y: 120 }], 98, 102, 170),
    al('al4', 'Flat', [{ x: 20, y: 30 }, { x: 180, y: 30 }], null, null, 0),
  ];
  const oa = [
    { id: 'oa1', name: 'Main edge', parent: 'al1', hz: [{ sta: 0, off: 5 }, { sta: 200, off: 8 }], vt: [{ sta: 0, z: 100.5 }, { sta: 100, z: 102.4 }, { sta: 200, z: 104.5 }], from: 20, to: 180 },
    { id: 'oa2', name: 'Curved edge', parent: 'al3', hz: [{ sta: 0, off: -4 }] },
    { id: 'oa3', name: 'Ruled edge', parent: 'al1', hz: [{ sta: 0, off: -6 }, { sta: 200, off: -6 }], lim: { from: { x: 'al2', d: -20 }, to: { x: 'al2', d: 20 } }, tie: { x: 'al2', sta: 100 } },
    { id: 'oa4', name: 'Slope edge', parent: 'al1', hz: [{ sta: 0, off: 3 }, { sta: 200, off: 3 }], vt: [{ sta: 0, slope: -0.02 }] },
    { id: 'oa5', name: 'Orphan', parent: 'al9', hz: [{ sta: 0, off: 3 }] },
  ].map((o) => OA.cleanOffsetAlignment(o));
  s.offsetAlignments = oa;
  s.curveReturns = [
    { id: 'rt1', name: 'NE corner', a: 'al1', sa: 'R', b: 'al2', sb: 'L', kind: 1, r: [20] },
    { id: 'rt2', name: 'Edge corner', a: 'oa1', sa: 'R', b: 'al2', sb: 'L', kind: 1, r: [12] },
    { id: 'rt3', name: 'Three arcs', a: 'al1', sa: 'L', b: 'al2', sb: 'R', kind: 3, r: [30, 15, 30], o: [6, 6] },
    { id: 'rt4', name: 'Bad', a: 'al1', sa: 'R', b: 'al4', sb: 'L', kind: 1, r: [5] },
    { id: 'rt5', name: 'Gone', a: 'al1', sa: 'R', b: 'al77', sb: 'L', kind: 1, r: [5] },
  ].map((o) => CR.cleanCurveReturn(o));
  s.features = [
    { id: 'f1', name: 'Ruled a', pts: [{ x: 50, y: 3, z: 1 }, { x: 60, y: 8, z: 2 }, { x: 70, y: 9, z: 3 }], closed: false, use: 'off', ruled: { a: { on: 'al1', at: { sta: 30 } }, b: { on: 'al2', at: 'end' } } },
    { id: 'f2', name: 'Ruled x', pts: [{ x: 90, y: 1, z: 1 }, { x: 95, y: 5, z: 1 }], closed: false, use: 'off', ruled: { a: { on: 'al1', at: { x: 'al2' } }, b: { on: 'rt1', at: 'start' } } },
    { id: 'f3', name: 'Ruled d', pts: [{ x: 90, y: 1, z: 1 }, { x: 95, y: 5, z: 1 }], closed: false, use: 'off', ruled: { a: { on: 'oa3', at: { sta: 120 } }, b: { on: 'al1', at: { d: 15, x: 'al2' } } } },
    { id: 'f4', name: 'Plain', pts: [{ x: 0, y: 0, z: 1 }, { x: 10, y: 0, z: 1 }], closed: false, use: 'off' },
    { id: 'f5', name: 'Construction', pts: [{ x: 90, y: 20, z: 1 }, { x: 110, y: 20, z: 1 }], closed: false, use: 'off', construction: true },
    { id: 'f6', name: 'Island', pts: [{ x: 120, y: 10, z: 1 }, { x: 130, y: 10, z: 1 }, { x: 130, y: 20, z: 1 }], closed: true, use: 'off' },
  ];
  p.h.reset(p.state);
  return p;
};
const num = (v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v);
const zs = (r, L) => L.map((s) => num(r.z(s)));
const refSum = (r, probes) => r && ({ id: r.id, name: r.name, stroke: r.stroke, ok: r.ok, errors: r.errors, start: r.start, end: r.end, hasAl: !!r.al, hasProfile: !!r.profile, pvis: r.pvis ? r.pvis.map((q) => q.sta) : null,
  z: zs(r, probes), toParent: probes.map((s) => num(r.toParent(s))), ofParent: probes.map((s) => num(r.ofParent(s))), parentLen: r.parentAl ? r.parentAl.length : null, alLen: r.al ? r.al.length : null,
  pt: r.ok ? probes.map((s) => { const q = r.al.pointAt(Math.min(r.end, Math.max(r.start, s))); return [q.x, q.y, q.dir]; }) : null });
const out = { scenes: {} };
const p = mk();
out.state = JSON.parse(JSON.stringify({ units: p.state.units, alignments: p.state.alignments, offsetAlignments: p.state.offsetAlignments, curveReturns: p.state.curveReturns, features: p.state.features }));
const ids = ['al1', 'al2', 'al3', 'al4', 'oa1', 'oa2', 'oa3', 'oa4', 'oa5', 'rt1', 'rt2', 'rt3', 'rt4', 'rt5', 'al99', 'f1', '', 'zz'];
const probes = [-10, 0, 17.5, 60, 100, 130, 199, 250];
out.lineRef = ids.map((id) => ({ id, a: refSum(p.lineRef(id), probes), full: refSum(p.lineRef(id, { full: true }), probes) }));
out.curveReturns = p.curveReturns().map(({ rec, cr }) => ({ id: rec.id, ok: cr.ok, errors: cr.errors, notes: cr.notes, length: cr.length, start: cr.start, end: cr.end, arcs: cr.arcs, side: cr.side, auto: cr.auto, z: [cr.start, (cr.start + cr.end) / 2, cr.end].map((s) => num(cr.z(s))) }));
const places = [['al1', 'start'], ['al1', 'end'], ['al1', { sta: 55 }], ['al1', { sta: 999 }], ['al1', { x: 'al2' }], ['al1', { x: 'al2', near: { x: 100, y: 0 } }], ['al1', { x: 'al3' }], ['al1', { x: 'al4' }], ['al1', { x: 'al2', d: 12 }], ['al1', { x: 'al2', d: 0 }], ['al2', { x: 'al1' }], ['oa1', 'start'], ['oa1', { sta: 40 }], ['oa1', { x: 'al2' }], ['oa1', { x: 'al2', d: -15 }], ['oa3', { x: 'al2', d: 20 }], ['al1', { opp: [['rt1', 'start']] }], ['al1', { opp: [['rt1', 'start'], ['rt1', 'end']], pick: 'max', d: 3 }], ['al1', { opp: [['rt1', 'start'], ['rt3', 'end']], pick: 'min' }], ['al1', { opp: [['rt5', 'start']] }], ['rt1', 'end'], ['rt1', { sta: 1 }], ['al1', null], ['al1', 'middle'], ['al1', { x: 'zz9' }], ['al77', 'start'], ['al3', { x: 'rt1' }], ['al4', 'end'], ['oa5', 'start']];
out.placeOn = places.map(([id, pl]) => ({ id, place: pl, v: num(p.placeOn(p.lineRef(id, { full: pl && typeof pl === 'object' }), pl)), pt: (() => { const q = p.pointOn(id, pl); return q && { x: q.x, y: q.y, z: q.z, sta: q.sta }; })() }));
out.crossingOn = [['al1', 'al2', null], ['al1', 'al2', { x: 0, y: 0 }], ['al2', 'al1', null], ['al3', 'al1', null], ['al1', 'rt1', null], ['oa1', 'al2', null], ['al1', 'al4', null], ['al4', 'al1', null], ['al1', 'al1', null], ['al3', 'al2', { x: 100, y: 120 }]].map(([a, b, n]) => { const k = p.crossingOn(p.lineRef(a), b, n); return { a, b, k }; });
const cases = [['al1', {}], ['al2', {}], ['al3', {}], ['al4', {}], ['oa1', {}], ['oa2', {}], ['oa4', {}], ['rt1', {}], ['rt2', {}], ['rt3', {}], ['rt4', {}], ['rt5', {}], ['al9', {}],
  ['al1', { from: { sta: 30 }, to: { sta: 90 } }], ['al1', { from: { sta: 90 }, to: { sta: 30 } }], ['al1', { from: { sta: 30 }, to: { sta: 30 } }], ['al1', { from: { x: 'al2', d: -20 }, to: { x: 'al2', d: 20 } }], ['al1', { from: { x: 'zz' } }],
  ['oa1', { from: { sta: 10 }, to: 'end' }], ['oa3', { from: { x: 'al2', d: -20 }, to: { x: 'al2', d: 20 } }], ['oa1', { meet: 'al2' }], ['al1', { meet: 'al2' }], ['al1', { meet: 'al2', flat: true }], ['rt1', { meet: 'al1' }], ['al1', { meet: 'al4' }], ['oa3', { meet: 'al2' }], ['al3', { meet: 'al1' }], ['al1', { flat: true }], ['rt3', { flat: true }]];
out.refLine = cases.map(([id, o]) => { const L = p.refLine(id, o); return { id, o, L: L && (L.pts ? { id: L.id, name: L.name, eased: L.eased, n: L.pts.length, pts: L.pts.length > 40 ? [...L.pts.slice(0, 20), ...L.pts.slice(-20)] : L.pts, sum: L.pts.reduce((s, q) => s + q.x * 1.3 + q.y * 0.7 + q.z * 2.1, 0) } : L) }; });
out.lineAsFeature = ['al1', 'oa1', 'rt1', 'al4', 'zz', 'oa5'].map((id) => { const f = p.lineAsFeature(id); return { id, f: f && { ...f, pts: f.pts.length > 40 ? [...f.pts.slice(0, 20), ...f.pts.slice(-20)] : f.pts, n: f.pts.length } }; });
const sq = (x0, y0, x1, y1) => [{ x: x0, y: y0, z: 1 }, { x: x1, y: y0, z: 1 }, { x: x1, y: y1, z: 1 }, { x: x0, y: y1, z: 1 }, { x: x0, y: y0, z: 1 }];
p.state.features.push({ id: 'f7', name: 'Box a', pts: [{ x: 0, y: 40, z: 1 }, { x: 40, y: 40, z: 1 }], closed: false, use: 'off' }, { id: 'f8', name: 'Box b', pts: [{ x: 40, y: 40.8, z: 1 }, { x: 40, y: 80, z: 1 }, { x: 0, y: 80, z: 1 }, { x: 0, y: 40.4, z: 1 }], closed: false, use: 'off' });
const groups = [
  { name: 'Four roads', members: [{ kind: 'offset', id: 'oa1' }, { kind: 'curve', id: 'rt1' }, { kind: 'offset', id: 'oa2' }] },
  { name: 'Eased', members: [{ kind: 'offset', id: 'oa1', meet: 'al2' }, { kind: 'offset', id: 'oa4', from: { sta: 20 }, to: { sta: 100 } }, { kind: 'curve', id: 'rt2' }] },
  { name: 'Lines', members: [{ kind: 'line', id: 'f1' }, { kind: 'line', id: 'f2' }, { kind: 'line', id: 'f5' }, { kind: 'line', id: 'f6' }, { kind: 'line', id: 'f9' }], holes: ['f6'] },
  { name: 'Plan only', plan: true, members: [{ kind: 'offset', id: 'oa1' }, { kind: 'offset', id: 'oa4', plan: true }, { kind: 'curve', id: 'rt3' }] },
  { name: 'Problems', members: [{ kind: 'offset', id: 'oa5' }, { kind: 'curve', id: 'rt5' }, { kind: 'curve', id: 'rt4' }, { kind: 'offset', id: 'oa1', from: { x: 'zz9' } }, { kind: 'offset', id: 'oa77' }] },
  { name: 'Boxed', members: [{ kind: 'line', id: 'f7' }, { kind: 'line', id: 'f8' }] },
  { name: 'Own edge', boundary: 'f6', members: [{ kind: 'offset', id: 'oa1' }, { kind: 'offset', id: 'oa4' }] },
  { name: 'Empty', members: [] },
];
const sumPts = (pts) => ({ n: pts.length, first: pts.slice(0, 3), last: pts.slice(-2), sum: pts.reduce((s, q) => s + q.x * 1.3 + q.y * 0.7 + (q.z ?? 0) * 2.1, 0) });
out.groups = groups; out.stateAfterBoxes = JSON.parse(JSON.stringify({ features: p.state.features }));
out.ixParts = groups.map((g) => { const r = p.ixParts(g); return { name: g.name, lines: r.lines, edge: r.edge, notes: r.notes, problems: r.problems, extra: r.extra.map((e) => ({ ...e, pts: sumPts(e.pts) })) }; });
// ixDeps / refLine of a missing project piece
// syncRuled: move the cross road, the main road; ruled ends, ruled limits and ties follow
const q = mk();
q.state.features.forEach((f) => { if (f.ruled) f.pts = f.pts.map((x) => ({ ...x })); });
q.state.alignments[1].pis = [{ x: 112, y: -100 }, { x: 112, y: 100 }];
const ch1 = q.syncRuled();
const cp = (x) => JSON.parse(JSON.stringify(x));
out.sync1 = { changed: ch1, offsetAlignments: cp(q.state.offsetAlignments), features: cp(q.state.features) };
q.state.alignments[0].pvis = [{ sta: 0, z: 101 }, { sta: 200, z: 106 }];
q.state.alignments[0].pis = [{ x: 0, y: 2 }, { x: 200, y: 2 }];
const ch2 = q.syncRuled();
out.sync2 = { changed: ch2, features: cp(q.state.features), offsetAlignments: cp(q.state.offsetAlignments) };
out.sync3 = { changed: q.syncRuled() };
out.stateSync = { alignments: q.state.alignments };
// createRuledSync: the listener runs inside the change that moved the line
const w = mk();
const seen = [];
const rs = IX.createRuledSync({ after: (k) => seen.push(k) });
rs.watch(w);
w.change('move cross', (s) => { s.alignments[1].pis = [{ x: 112, y: -100 }, { x: 112, y: 100 }]; });
const afterChange = { features: cp(w.state.features), offsetAlignments: cp(w.state.offsetAlignments), undo: w.undoStack.length };
w.undo(); const afterUndo = { features: cp(w.state.features), offsetAlignments: cp(w.state.offsetAlignments) };
w.redo(); const afterRedo = { features: cp(w.state.features) };
out.ruledSync = { seen, afterChange, afterUndo, afterRedo, stateBefore: { alignments: mk().state.alignments } };
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
