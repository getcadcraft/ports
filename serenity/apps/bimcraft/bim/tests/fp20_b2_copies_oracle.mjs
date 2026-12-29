// Node oracle for view-copies.js (BimCraft 0.17.0): readCopies, copyRoot, annotationKey, canDepend, isCopySource, projectedKind, and the
// range cleaners through readCopies. The copies are records of a project's CadCraft_CalloutViews set, written by the JavaScript's own
// ModelWriter into the adoption fixture, the model saved and its text recorded for the Rust test to read.
//   node tests/fp20_b2_copies_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const out = process.argv[2], B = await boot(process.argv[4]);
const VC = await B.imp('view-copies.js'), VM = await B.imp('views-model.js'), LV = await B.imp('model-levels.js');
const ed = await B.load(B.fixtures.adoptFixture());
const w0 = new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
const levels = quiet(() => LV.readLevels(w0)); const L1 = levels[0].guid, L2 = (levels[1] || levels[0]).guid;
const SEC = 'AbCdEfGhIjKlMnOpQrStUv', SEC2 = 'zzzzzzzzzzzzzzzzzzzz$_';
const rec = (o) => JSON.stringify(o);
const big = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const rows = [
  ['callout-1', { name: 'Detail 1', parent: 'plan:' + L1, crop: [0, 0, 500, 400], scale: 20 }],
  ['callout-2', { name: 'Inner', parent: 'callout:callout-1', crop: [10, 10, 300, 300] }],
  ['callout-3', { name: 'Own plan', copy: { of: 'plan:' + L1, base: 'plan:' + L1, mode: 'own' }, range: { cut: 1100, top: 3000, bottom: -5, depth: 'x', scale: 77.6, turnBy: 'angle', turnDeg: 725, detail: 'fine', stairs: { detail: 'simple' }, crop: [0, 0, 5000, 4000], underlay: 'abcdefghijklmnopqrstuvwxyz0123', hiddenClasses: ['IfcWall', 'x', 'IfcDoor', '', 3, null, 'Ifc'], hiddenGuids: ['g1', '', 'g2', 7], template: '  Tpl\n\tA  ', noSheetRef: true, display: { byElement: { g1: { halftone: true } } }, regions: [{ id: 'r1', name: 'N', pts: [[0, 0], [10, 0], [10, 10]] }], designChoice: { set1: 'optA', set2: 5, '': 'x' }, only: ['a', '', 3, 'b'], overall: true, axis: [1, 2] } }],
  ['callout-4', { name: 'Own rcp', copy: { of: 'rcp:' + L2, base: 'rcp:' + L2 }, range: { cut: null, top: '12', scale: 99999, detail: 'zzz', crop: [10, 10, 20, 20], only: 'abc', axis: [1, 'x'] } }],
  ['callout-5', { name: 'Linked', copy: { of: 'callout:callout-3', base: 'plan:' + L1, mode: 'linked' } }],
  ['callout-6', { name: 'Dependent', copy: { of: 'plan:' + L1, base: 'plan:' + L1, mode: 'dependent' }, range: { crop: [0, 0, 900, 900], scale: 5 } }],
  ['callout-7', { name: 'Own elevation', copy: { of: 'elevation:north', base: 'elevation:north', mode: 'own' }, range: { detail: 'medium', scale: 50.5, crop: [0, 0, 100, 100], cutPriority: false, floodLine: 0, depthCue: { near: 1000, far: 9000, faint: 30 }, display: { byCategory: { IfcWall: { seeThrough: 50 } } }, designChoice: { s: 'o' }, only: ['x1'], overall: 'yes' } }],
  ['callout-8', { name: 'Bad crop elev', copy: { of: 'section:' + SEC, base: 'section:' + SEC }, range: { crop: [0, 0, -5, 100], depthCue: { near: 5, far: 1, faint: 30 } } }],
  ['callout-9', { name: 'Copy of a callout base', copy: { of: 'callout:callout-1', base: 'callout:callout-1' } }],
  ['callout-10', { name: 'Bad of', copy: { of: 'plan:short', base: 'plan:' + L1 } }],
  ['callout-11', { name: 'Linked section', copy: { of: 'section:' + SEC2, base: 'section:' + SEC2, mode: 'linked' } }],
  ['callout-12', { name: 'Loop A', copy: { of: 'callout:callout-13', base: 'plan:' + L1, mode: 'linked' } }],
  ['callout-13', { name: 'Loop B', copy: { of: 'callout:callout-12', base: 'plan:' + L1, mode: 'linked' } }],
  ['callout-14', { name: '', copy: { of: 'elevation:east', base: 'elevation:east', mode: 'weird' } }],
  ['callout-15', { name: 'Linked chain', copy: { of: 'callout:callout-5', base: 'plan:' + L1, mode: 'linked' } }],
  ['callout-16', { name: 'Own on callout', copy: { of: 'callout:callout-2', base: 'plan:' + L1, mode: 'own' }, range: {} }],
  ['callout-17', { name: 'Elevation bad side', copy: { of: 'elevation:up', base: 'elevation:north' } }],
  ['callout-18', { name: 'Nine copy name \u0007 ctl  ' + 'x'.repeat(80), copy: { of: 'plan:' + L1, base: 'plan:' + L1 }, range: { hiddenClasses: big(6000, (i) => 'IfcX' + i), designChoice: Object.fromEntries(big(60, (i) => ['k' + i, 'v'])) } }],
  ['callout-x', { name: 'Bad id', copy: { of: 'plan:' + L1, base: 'plan:' + L1 } }],
  ['callout-19', { name: 'Copy is a string', copy: 'plan' }],
  ['callout-20', null], ['callout-21', { name: 'No copy' }],
];
const pj = Number(/#(\d+)=IFCPROJECT\(/.exec(B.fixtures.adoptFixture())[1]);
quiet(() => w0.run((w) => w.upsertPset(pj, 'CadCraft_CalloutViews', rows.map(([k, v]) => [k, 'IFCTEXT', typeof v === 'string' ? v : v === null ? 'not json{' : rec(v)]))));
const text = new TextDecoder().decode(quiet(() => ed.save()));
const ed2 = await B.load(text), w = new B.ModelWriter(B.WebIFC, ed2.api, ed2.mid);
const copies = quiet(() => VC.readCopies(w)), callouts = quiet(() => VM.readCallouts(w));
const lv = new Set(levels.map((l) => l.guid)), secs = new Set([SEC]);
const roots = [], keys = [], depend = [], src = [];
for (const c of [...copies, { id: 'callout-1' }, { id: 'callout-2' }, { id: 'callout-nope' }]) {
  roots.push({ id: c.id, any: clean(VC.copyRoot(copies, callouts, c.id, { levels: lv })), sec: clean(VC.copyRoot(copies, callouts, c.id, { levels: lv, sections: secs })), nolevels: clean(VC.copyRoot(copies, callouts, c.id, { levels: new Set() })) });
  keys.push({ id: c.id, v: VC.annotationKey(copies, c.id) });
}
const KS = ['plan:' + L1, 'rcp:' + L2, 'plan:nolevel', 'elevation:north', 'elevation:up', 'section:' + SEC, 'callout:callout-1', 'callout:callout-3', 'callout:callout-5', 'callout:callout-99', 'callout:x', 'view3d:x', '', 'plan:', 'x', 'plan:' + L1 + '\n', 'section:short', 'callout:callout-', 'callout:callout-1\n'];
for (const k of KS) { depend.push({ key: k, v: VC.canDepend(k, copies) }); src.push({ key: k, copy: VC.isCopySource(k), projected: VC.projectedKind(k) }); }
const rec2 = { text, levels: [L1, L2], rows: rows.length, copies: clean(copies), callouts: clean(callouts), roots, keys, depend, src, secs: [SEC] };
const f = path.join(out, 'fp20_b2_copies_oracle.json'); fs.writeFileSync(f, JSON.stringify(rec2));
console.log('bytes', fs.statSync(f).size, 'copies', copies.map((c) => c.id + ':' + c.mode).join(' '));
