// Node oracle for the model reads and writes of views-model.js, pens.js and view-filters.js of BimCraft 0.17.0 (view_store.rs, views_model.rs).
// The ops run through the real `op` of model-ops.js on the model text this file writes to tests/data/fp19f4_c_model.ifc.
//   node tests/fp19f4_c_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt, extendModel } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const base = fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8');
const RAND = [0.1234, 0.8, 0.4999, 0.25, 0.9999];
let ri = 0; Math.random = () => RAND[ri++ % RAND.length];
const G = { l1: '2BZcAxAFjFDvARdcNdGZPs', l2: 'L2aaaaaaaaaaaaaaaaaaaa', l3: 'L3aaaaaaaaaaaaaaaaaaaa' };
const text = extendModel(base, ({ E, pset, guid, q, project }) => {
  const lvl = (g, name, z, h) => { const pl = E(`IFCLOCALPLACEMENT(#21,#24)`); const st = E(`IFCBUILDINGSTOREY('${g}',#5,${q(name)},$,$,#${pl},$,$,.ELEMENT.,${z}.)`); E(`IFCRELAGGREGATES('${guid()}',#5,$,$,#22,(#${st}))`); pset(st, 'CadCraft_Level', [['Height', 'IFCPOSITIVELENGTHMEASURE', `${h}.`]]); return st; };
  const l2 = lvl(G.l2, 'Level 2', 3000, 2800), l3 = lvl(G.l3, 'Level 3', 5800, 3000);
  const T = (v) => ['IFCTEXT', q(v)], L = (n) => ['IFCLENGTHMEASURE', `${n}.`];
  pset(26, 'CadCraft_PlanView', [['Cut', ...L(1100)], ['Top', ...L(200)], ['Bottom', ...L(-50)], ['Depth', ...L(80)], ['HiddenClasses', ...T('IfcWall, IfcSlab,,x')], ['HiddenElements', ...T('a1,b2 , ')], ['Template', 'IFCLABEL', q('Tpl A')], ['Detail', 'IFCLABEL', q('medium')], ['Scale', 'IFCINTEGER', '100'],
    ['CropX0', ...L(0)], ['CropY0', ...L(0)], ['CropX1', ...L(5000)], ['CropY1', ...L(4000)], ['Underlay', 'IFCLABEL', q(G.l2)], ['StairDetail', 'IFCLABEL', q('full')], ['StairText', 'IFCBOOLEAN', '.T.'], ['StairNumbers', 'IFCLABEL', q('fifth')], ['StairBreak', 'IFCBOOLEAN', '.F.'],
    ['Display', ...T(JSON.stringify({ byCategory: { IfcWall: { color: '#ff0000' } }, byElement: { a1: { color: '#00ff00' } } }))], ['DesignOptions', ...T(JSON.stringify({ Phase: 'A', '': 'x', Q: 3 }))], ['TurnBy', 'IFCLABEL', q('angle')], ['Turn', 'IFCREAL', '33.'],
    ['Regions', ...T(JSON.stringify([{ id: 'r1', name: 'North', pts: [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], base: 0, top: 2000 }]))], ['SheetRef', 'IFCLABEL', q('off')]]);
  pset(l2, 'CadCraft_PlanView', [['Cut', ...L(900)], ['Scale', 'IFCINTEGER', '50'], ['Detail', 'IFCLABEL', q('zzz')], ['Display', ...T('not json')]]);
  pset(l2, 'CadCraft_CeilingPlan', [['Cut', ...L(2200)], ['Depth', ...L(10)], ['CropX0', ...L(0)], ['CropY0', ...L(0)], ['CropX1', ...L(50)], ['CropY1', ...L(50)]]);
  pset(l3, 'CadCraft_PlanView', [['Cut', 'IFCLABEL', q('x')]]);
  const tp = (o) => ['IFCTEXT', q(JSON.stringify(o))];
  pset(project, 'CadCraft_ViewTemplates', [['Tpl A', ...tp({ cut: 1000, top: 100, bottom: 0, depth: 60, hidden: ['IfcWall', 'x'], scale: 100, detail: 'fine', stairs: { detail: 'simple' }, hand: { hand: 'sketch', strength: 4 }, turnBy: 'north' })], ['Tpl B', ...tp({ cut: 'x' })], ['Bad', 'IFCTEXT', q('{')], ['Old', ...tp({ cut: 700, noSheetRef: true, phase: 'demo', pale: true })]]);
  pset(project, 'CadCraft_ViewTemplateRefs', [['rcp:' + G.l2, 'IFCTEXT', q('Cx')]]);
  pset(project, 'CadCraft_KindTemplates', [['Cx', ...tp({ kind: 'rcp', settings: { cut: 2400, scale: 50 } })]]);
  pset(project, 'CadCraft_ViewFilters', [['plan:' + G.l1, ...tp([{ name: 'r1', field: 'class', op: 'is', value: 'IfcWall', hide: true }])], ['tpl:Tpl A', ...tp([{ name: 'r2', field: 'class', op: 'is', value: 'IfcSlab', hide: true }])], ['ref:3d', 'IFCTEXT', q('Tpl A')]]);
  pset(project, 'CadCraft_ViewPens', [['plan:' + G.l1, ...tp({ format: 'cadcraft-viewpens', pens: [{ key: 'IfcWall', color: '#ff0000', weight: 0.5 }], hand: { hand: 'sketch', strength: 2 } })], ['plan:' + G.l2, ...tp({ format: 'cadcraft-viewpens', pens: [], hand: { hand: 'sketch', strength: 5 } })]]);
  pset(project, 'CadCraft_NoteSets', [['notes-2', ...tp({ name: 'Zed', text: 'z' })], ['notes-1', ...tp({ name: 'Alpha', text: 'a' })], ['notes-x', ...tp({ name: 'Bad', text: '' })], ['notes-7', ...tp({ name: 'Mine', text: 'm', privateTo: 'u1' })]]);
  pset(project, 'CadCraft_CalcSets', [['calc-1', ...tp({ name: 'Calc', text: 'a=1' })], ['calc-2', ...tp({ name: 'Alt', text: 'b=2' })]]);
  pset(project, 'CadCraft_ViewportTypes', [['type-1', ...tp({ name: 'Zeta', scale: 0 })], ['type-2', ...tp({ name: 'Alpha', scale: 0 })], ['bad', ...tp({ name: 'N' })]]);
  const sh = (o) => ['IFCTEXT', q(JSON.stringify(o))];
  pset(project, 'CadCraft_Sheets', [['sheet-1', ...sh({ number: 'A-101', title: 'Plans', paper: 'A1', titleBlock: 'strip', fields: { 'drawn-by': 'me', 'Bad Key': 'x', '@a.b': 'y' }, legend: [{ kind: 'keynote', key: 'K1', text: 'one', count: 2 }, { key: '' }, { kind: 'classification', key: 'IfcWall' }],
      views: [{ kind: 'plan', ref: G.l1, x: 10.123, y: 20, ratio: 0.5004 }, { kind: 'view3d', ref: 'v3', x: 0, y: 0, w: 3000, h: 5, draw: 'lines', turn: 90, locked: true }, { kind: 'nope', ref: 'z' }, { kind: 'plan', ref: 5 }, { kind: 'elevation', ref: 'north', type: 'Zeta' }], ownNotes: [{ set: 'notes-1', x: 1, y: 2 }, { set: 'notes-2', x: 3, y: 4 }], calcBlocks: [{ set: 'calc-1', x: 1, y: 1 }] })],
    ['sheet-2', ...sh({ number: 'A-100', title: 'Cover', paper: 'A3', views: [{ kind: 'callout', ref: 'callout-1', x: 0, y: 0 }] })], ['sheet-x', ...sh({ number: 'Z' })], ['sheet-3', ...sh({ number: 'A-101', title: 'Dup' })], ['order', ...sh({ by: 'number' })], ['positions', ...sh({ list: [{ id: 'pos-1', name: 'P1', x: 1, y: 2 }] })]]);
  pset(project, 'CadCraft_CalloutViews', [['callout-1', ...tp({ name: 'Detail 1', parent: 'plan:' + G.l1, crop: [0, 0, 500, 400], scale: 20 })], ['callout-2', ...tp({ name: 'Inner', parent: 'callout:callout-1', crop: [10, 10, 300, 300] })], ['callout-3', ...tp({ name: 'Bad', parent: 'plan:' + G.l1, crop: [0, 0, 5, 5] })], ['callout-4', ...tp({ name: '', parent: 'elevation:north', crop: [0, 0, 400, 400], copy: 'x' })], ['callout-9', ...tp({ name: 'Nine', parent: 'plan:nolevel', crop: [0, 0, 900, 900] })], ['callout-5', ...tp({ name: 'Five', parent: 'rcp:' + G.l2, crop: [0, 0, 400, 400] })]]);
  pset(project, 'CadCraft_ViewNotes', [['n1', ...tp({ view: 'callout:callout-1', text: 'x' })], ['n2', ...tp({ view: 'plan:' + G.l1, text: 'y' })]]);
});
fs.writeFileSync(path.join(OUT, 'fp19f4_c_model.ifc'), text);
const s = await session(REL, text);
const VM = await s.imp('views-model.js'), PN = await s.imp('pens.js'), VF = await s.imp('view-filters.js');
const w = s.writer();
const pj = Number(/#(\d+)=IFCPROJECT\(/.exec(text)[1]);
const mapOut = (m) => clean([...m].map(([k, v]) => [k, v]));
const out = {};
const reads = () => ({ plan: mapOut(VM.readPlanViews(w, 'plan')), rcp: mapOut(VM.readPlanViews(w, 'rcp')), templates: clean(VM.readTemplates(w)), north: clean(VM.readTrueNorth(w)), northPlaced: clean(VM.readTrueNorth(w, true)),
  notes: clean(VM.readNoteSets(w)), calcs: clean(VM.readCalcSets(w)), types: clean(VM.readViewportTypes(w)), sheets: clean(VM.readSheets(w)), order: clean(VM.readSheetOrder(w)), positions: clean(VM.readSheetPositions(w)), callouts: clean(VM.readCallouts(w)), nextId: VM.nextViewId(w),
  pens: clean([...PN.readViewPens(w)]), hands: clean([...PN.readViewHands(w)]), filters: clean([...VF.readViewFilters(w)]) });
out.initial = reads();
const steps = [];
const sets = ['CadCraft_PlanView', 'CadCraft_CeilingPlan', 'CadCraft_ViewTemplates', 'CadCraft_Sheets', 'CadCraft_CalloutViews', 'CadCraft_NoteSets', 'CadCraft_CalcSets', 'CadCraft_ViewportTypes', 'CadCraft_ViewFilters', 'CadCraft_ViewPens', 'CadCraft_ViewNotes'];
const state = () => ({ rows: sets.map((n) => clean(w.readPset(pj, n))) });
const run = (fn, args, make) => { const r = attempt(() => make(...args)(s.ctx)); steps.push({ fn, args, ...r, state: state() }); };
const wr = (fn, args, f) => { const r = attempt(() => s.writer().run((ww) => f(ww, ...args))); steps.push({ fn, args, ...r, state: state() }); };
const V = (fn, name) => run(name ?? 'x', [], () => fn);
// plan views
run('setPlanView', [G.l1, { cut: 1300, scale: 200 }, 'plan'], VM.setPlanView); run('setPlanView', [G.l1, { cut: 1300, top: 5000 }, 'plan'], VM.setPlanView); run('setPlanView', [G.l1, { template: 'Nope' }, 'plan'], VM.setPlanView); run('setPlanView', [G.l1, { template: 'Tpl A' }, 'rcp'], VM.setPlanView);
run('setPlanView', [G.l2, { cut: 2300, hiddenClasses: ['IfcWall', 'IfcWall', 'bad', 'IfcDoor'], hiddenGuids: ['g', 'g', 'h'] }, 'rcp'], VM.setPlanView); run('setPlanView', [G.l2, { cut: 0 }, 'rcp'], VM.setPlanView); run('setPlanView', ['nolevel', {}, 'plan'], VM.setPlanView);
run('setPlanView', [G.l2, { detail: 'zz' }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { detail: 'fine', stairs: { detail: 'full', text: true } }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { stairs: null }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { crop: [0, 0, 10, 10] }, 'plan'], VM.setPlanView);
run('setPlanView', [G.l2, { crop: [0, 0, 1000, 800], scale: 75.4 }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { scale: -1 }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { scale: 'x' }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { underlay: G.l2 }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { underlay: 'nope' }, 'plan'], VM.setPlanView); run('setPlanView', [G.l2, { underlay: G.l1 }, 'plan'], VM.setPlanView);
run('setPlanView', [G.l3, { turnBy: 'north', turnDeg: 10, designChoice: { Phase: 'B' }, noSheetRef: true, display: { byCategory: { IfcWall: { color: '#123456' } } } }, 'plan'], VM.setPlanView); run('setPlanView', [G.l3, { regions: [{ id: 'r1', name: 'a', pts: [[0, 0], [1000, 0], [0, 1000]], base: 0, top: 1000 }] }, 'plan'], VM.setPlanView); run('setPlanView', [G.l3, { regions: [{ id: 'r1', pts: [[0, 0]] }] }, 'plan'], VM.setPlanView);
run('setPlanView', [G.l1, { noSheetRef: false, designChoice: {} }, 'plan'], VM.setPlanView); run('setPlanView', [G.l1, { cut: 'x' }, 'plan'], VM.setPlanView);
run('copyPlanRegions', [[{ id: 'q', name: 'copy', pts: [[0, 0], [1000, 0], [1000, 1000]], base: 0, top: 1500 }], [G.l1, G.l3]], VM.copyPlanRegions); run('copyPlanRegions', [[], []], VM.copyPlanRegions); run('copyPlanRegions', [[], ['nope']], VM.copyPlanRegions);
run('setTrueNorth', [30], VM.setTrueNorth); run('setTrueNorth', ['x'], VM.setTrueNorth); run('setTrueNorth', [-725], VM.setTrueNorth); run('setTrueNorth', [0], VM.setTrueNorth);
// templates
run('saveTemplate', [{ name: '  New  Tpl ', cut: 1500, hidden: ['IfcWall', 'no'], scale: 50, stairs: { detail: 'outline' }, hand: { hand: 'ruled' }, turnBy: 'angle', turnDeg: 45, phase: 'result', pale: true, display: { byCategory: { IfcSlab: { color: '#00ff00' } } }, noSheetRef: true }, null], VM.saveTemplate);
run('saveTemplate', [{ name: 'New Tpl', cut: 1600 }, null], VM.saveTemplate); run('saveTemplate', [{ name: '', cut: 1 }, null], VM.saveTemplate); run('saveTemplate', [{ name: 'Cx', cut: 1 }, null], VM.saveTemplate); run('saveTemplate', [{ name: 'Q', detail: 'weird' }, null], VM.saveTemplate); run('saveTemplate', [{ name: 'Q', cut: -5, top: 3 }, null], VM.saveTemplate);
run('saveTemplate', [{ name: 'Tpl Renamed', cut: 1000 }, 'Tpl A'], VM.saveTemplate); run('saveTemplate', [{ name: 'Tpl Renamed', cut: 1000 }, 'Tpl A'], VM.saveTemplate);
run('setPlanView', [G.l2, { template: 'Tpl Renamed' }, 'plan'], VM.setPlanView);
run('deleteTemplate', ['Tpl Renamed'], VM.deleteTemplate); run('deleteTemplate', ['Tpl Renamed'], VM.deleteTemplate); run('deleteTemplate', ['Old'], VM.deleteTemplate);
// pens + filters
run('setViewPens', ['plan:' + G.l3, [{ key: 'IfcWall', color: '#00ff00', weight: 0.25 }, { bad: 1 }]], PN.setViewPens); run('setViewPens', ['nokey', []], PN.setViewPens); run('setViewPens', ['plan:' + G.l1, []], PN.setViewPens);
run('setViewHand', ['plan:' + G.l3, { hand: 'sketch', strength: 3 }], PN.setViewHand); run('setViewHand', ['plan:' + G.l3, null], PN.setViewHand); run('setViewHand', ['zz', null], PN.setViewHand);
run('setViewFilters', ['plan:' + G.l2, [{ name: 'n', field: 'class', op: 'is', value: 'IfcDoor', hide: true }]], VF.setViewFilters); run('setViewFilters', ['plan:' + G.l2, null], VF.setViewFilters); run('setViewFilters', ['bad key', []], VF.setViewFilters);
wr('setHandIn', ['plan:' + G.l2, { hand: 'sketch', strength: 1 }], (ww, k, h) => PN.setHandIn(ww, k, h)); wr('setPensIn', ['plan:' + G.l2, [{ key: 'IfcSlab', color: '#0000ff', weight: 1 }]], (ww, k, l) => PN.setPensIn(ww, k, l));
wr('copyViewPensIn', ['plan:' + G.l2, 'plan:' + G.l3, null], (ww, a, b, c) => PN.copyViewPensIn(ww, a, b, c)); wr('copyViewPensIn', ['nope', 'plan:' + G.l3, { hand: 'sketch', strength: 2 }], (ww, a, b, c) => PN.copyViewPensIn(ww, a, b, c)); wr('copyViewPensIn', ['nope', 'plan:' + G.l3, null], (ww, a, b, c) => PN.copyViewPensIn(ww, a, b, c));
wr('copyFiltersIn', ['plan:' + G.l1, 'plan:' + G.l3], (ww, a, b) => VF.copyFiltersIn(ww, a, b)); wr('copyFiltersIn', ['plan:nope', 'plan:' + G.l3], (ww, a, b) => VF.copyFiltersIn(ww, a, b));
wr('setFollow3dIn', ['Tpl B'], (ww, n) => VF.setFollow3dIn(ww, n)); wr('setFollow3dIn', [''], (ww, n) => VF.setFollow3dIn(ww, n)); wr('saveTemplateFiltersIn', ['Tpl B', [{ name: 'n', field: 'class', op: 'is', value: 'IfcDoor', hide: true }]], (ww, n, r) => VF.saveTemplateFiltersIn(ww, n, r)); wr('saveTemplateFiltersIn', ['Tpl B', null], (ww, n, r) => VF.saveTemplateFiltersIn(ww, n, r));
// note sets, calc sets, viewport types
run('saveNoteSet', [{ name: 'New set', text: 'hello' }], VM.saveNoteSet); run('saveNoteSet', [{ id: 'notes-1', name: 'Alpha 2', text: 'b' }], VM.saveNoteSet); run('saveNoteSet', [{ name: '', text: 'x' }], VM.saveNoteSet); run('saveNoteSet', [{ id: 'notes-1', name: 'Alpha', text: 'p', privateTo: 'u9' }], VM.saveNoteSet); run('saveNoteSet', [{ name: 'Priv', text: 'p', privateTo: 'u2' }], VM.saveNoteSet); run('saveNoteSet', [{ id: 'notes-9', name: 'Nine' }], VM.saveNoteSet);
run('deleteNoteSet', ['notes-2'], VM.deleteNoteSet); run('deleteNoteSet', ['notes-2'], VM.deleteNoteSet);
run('saveCalcSet', [{ name: 'New calc', text: 'c=3' }], VM.saveCalcSet); run('saveCalcSet', [{ name: '' }], VM.saveCalcSet); run('saveCalcSet', [{ id: 'calc-1', name: 'Renamed', text: 'z' }], VM.saveCalcSet); run('deleteCalcSet', ['calc-1'], VM.deleteCalcSet); run('deleteCalcSet', ['calc-1'], VM.deleteCalcSet);
run('saveViewportType', [{ name: 'Gamma', scale: 25 }, null], VM.saveViewportType); run('saveViewportType', [{ name: 'gamma', scale: 25 }, null], VM.saveViewportType); run('saveViewportType', [{ name: 'Zeta2', scale: 10 }, 'Zeta'], VM.saveViewportType); run('saveViewportType', [{ name: '' }, null], VM.saveViewportType);
run('deleteViewportType', ['Zeta2'], VM.deleteViewportType); run('deleteViewportType', ['Gamma'], VM.deleteViewportType); run('deleteViewportType', ['Gamma'], VM.deleteViewportType);
// sheets
run('saveSheet', [{ number: 'B-1', title: 'New', paper: 'A2', views: [{ kind: 'plan', ref: G.l1, x: 1.234, y: 2.345, ratio: 1.5 }, { kind: 'view3d', ref: 'q', x: 0, y: 0, w: 1, h: 5000, draw: 'lines' }, { kind: 'zz', ref: 'x' }], fields: { a: 'b', c: '' }, legend: [{ kind: 'layer', key: 'L', text: 'T', count: 3.6 }], titleBlock: 'side' }], VM.saveSheet);
run('saveSheet', [{ id: 'sheet-2', number: 'A-100', title: 'Cover 2', paper: 'A3', views: [] }], VM.saveSheet); run('saveSheet', [{}], VM.saveSheet);
run('saveSheetOrder', [{ by: 'title' }], VM.saveSheetOrder); run('saveSheetOrder', [{ by: 'manual', list: ['sheet-2', 'sheet-1', 'x'] }], VM.saveSheetOrder); run('saveSheetOrder', [null], VM.saveSheetOrder);
run('saveSheetPositions', [[{ name: 'P2', x: 5, y: 6 }, { id: 'pos-1', name: 'P1b', x: 1, y: 1 }]], VM.saveSheetPositions); run('saveSheetPositions', [[]], VM.saveSheetPositions);
run('moveSheetViews', [[{ sheet: 'sheet-1', i: 0, dx: 5.555, dy: -2 }, { sheet: 'sheet-1', i: 9, dx: 1, dy: 1 }, { sheet: 'nope', i: 0, dx: 1, dy: 1 }], [{ sheet: 'sheet-1', i: 1, locked: false }, { sheet: 'sheet-1', i: 0, locked: true }]], VM.moveSheetViews); run('moveSheetViews', [[], []], VM.moveSheetViews);
run('deleteSheet', ['sheet-3'], VM.deleteSheet); run('deleteSheet', ['sheet-3'], VM.deleteSheet);
// callouts
run('saveCallout', [{ name: 'New callout', parent: 'plan:' + G.l1, crop: [0, 0, 300, 300], scale: 10 }], VM.saveCallout); run('saveCallout', [{ name: 'Child', parent: 'callout:callout-1', crop: [0, 0, 200, 200] }], VM.saveCallout); run('saveCallout', [{ id: 'callout-1', name: 'Detail 1b', parent: 'callout:callout-2' }], VM.saveCallout);
run('saveCallout', [{ id: 'callout-1', name: 'Detail 1c' }], VM.saveCallout); run('saveCallout', [{ name: '', parent: 'plan:' + G.l1, crop: [0, 0, 300, 300] }], VM.saveCallout); run('saveCallout', [{ name: 'x', parent: 'plan:nope', crop: [0, 0, 300, 300] }], VM.saveCallout); run('saveCallout', [{ name: 'x', parent: 'plan:' + G.l1, crop: [0, 0, 3, 3] }], VM.saveCallout);
run('saveCallout', [{ name: 'x', parent: 'plan:' + G.l1, crop: [0, 0, 300, 300], scale: 'q' }], VM.saveCallout); run('saveCallout', [{ id: 'callout-77', name: 'x' }], VM.saveCallout); run('saveCallout', [{ name: 'x', parent: 'elevation:east', crop: [1.234, 2, 300, 300] }], VM.saveCallout); run('saveCallout', [{ name: 'x', parent: 'bogus', crop: [0, 0, 300, 300] }], VM.saveCallout);
run('deleteCallout', ['callout-1'], VM.deleteCallout); run('deleteCallout', ['callout-1'], VM.deleteCallout);
wr('removeCalloutsOf', [['plan:' + G.l1, 'rcp:' + G.l2]], (ww, k) => VM.removeCalloutsOf(ww, new Set(k)));
out.final = reads(); out.steps = steps; out.rand = RAND;
fs.writeFileSync(path.join(OUT, 'fp19f4_c_oracle.json'), JSON.stringify({ generator: 'fp19f4_c_oracle.mjs', levels: G, ...out }));
console.log('steps', steps.length, 'refused', steps.filter((x) => x.throws).length, 'size', JSON.stringify(out).length);
