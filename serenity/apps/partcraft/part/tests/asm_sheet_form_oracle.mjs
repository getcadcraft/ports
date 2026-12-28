// The Node oracle for sheet-form.js (the shape geometry) and sheet-forms-own.js of PartCraft 0.17.0. Private functions
// of sheet-form.js are reached through a copy of it with its imports made absolute and the names exported (the module
// under test is unchanged). Writes tests/data/sheet_form_oracle.json, which tests/sheet_form_oracle.rs replays.
//   node tests/asm_sheet_form_oracle.mjs <0.17.0 app dir> tests/data/sheet_form_oracle.json <manifold-3d/manifold.js>
import { setup, sum, withExports, meshOf } from './fp19b/common.mjs';
const { M, run, save, imp, appDir } = await setup(process.argv, { manifold: true });
const T = (x) => x;
const SF = await withExports(appDir, 'sheet-form.js', ['ownLoop', 'koSides', 'slitRuns', 'leanSolid', 'circLoop', 'tabAngles', 'chunk3']);
const SFO = await imp('sheet-forms-own.js'), P = await imp('sheet-punch.js');
const DEG = Math.PI / 180;
const shapes = ['dimple', 'louver', 'bridge', 'emboss', 'knockout', 'lance', 'flange', 'own', 'body'];
const cube = T(M.Manifold.cube([12, 6, 3], true).translate([1, 2, 5]));
const punch = P.capturePunch(meshOf(cube), 0).punch;
const lloop = [[-6, -3], [6, -3], [6, 0], [0, 0], [0, 3], [-6, 3]];
const ownF = (extra = {}) => ({ ...SF.formDefaults('own', 1), loops: [lloop], form: 'mine', ...extra });
const bodyF = (extra = {}) => ({ ...SF.formDefaults('body', 1), punch, form: 'b', ...extra });
const withShape = (shape, th = 1) => (shape === 'own' ? ownF() : shape === 'body' ? bodyF() : SF.formDefaults(shape, th));

run('bendPlaceDefaults', {}, () => SF.bendPlaceDefaults());
for (const s of shapes) for (const th of [1, 2.5]) run('formDefaults', { s, th }, () => SF.formDefaults(s, th));
for (const s of shapes) { const f = withShape(s); run('formNumbersOk', f, () => SF.formNumbersOk(f)); }
for (const f of [{ ...SF.formDefaults('dimple'), diameter: 0 }, { ...SF.formDefaults('knockout'), tabs: 7 }, { ...SF.formDefaults('knockout'), tabs: 3, tabWidth: 0 }, ownF({ lean: 70 }), ownF({ open: 'x' }), ownF({ loops: [] }), ownF({ form: 'x'.repeat(41) }), ownF({ outline: 5 }), bodyF({ form: 7 }), bodyF({ punch: null }), bodyF({ punch: { v: [] } }), { ...SF.formDefaults('weird'), shape: 'weird' }, { ...SF.formDefaults('dimple'), angle: 400 }])
  run('formNumbersOkEdge', f, () => SF.formNumbersOk(f));
const loops = { square: [[0, 0], [4, 0], [4, 4], [0, 4]], cw: [[0, 0], [0, 4], [4, 4], [4, 0]], bow: [[0, 0], [4, 4], [4, 0], [0, 4]], dup: [[0, 0], [0, 0], [4, 0], [4, 4], [0, 4]], two: [[0, 0], [1, 1]], l: lloop, tiny: [[0, 0], [1e-12, 0], [0, 1e-12]], star: Array.from({ length: 10 }, (_, i) => [Math.cos(i * 36 * DEG) * (i % 2 ? 2 : 5), Math.sin(i * 36 * DEG) * (i % 2 ? 2 : 5)]) };
for (const [k, l] of Object.entries(loops)) { run('simpleLoop', { k, l }, () => SF.simpleLoop(l)); run('ownLoopsOk', { k, l }, () => SF.ownLoopsOk([l])); }
for (const l of [[], [loops.square, loops.square], 'x', null]) run('ownLoopsOkEdge', { l }, () => SF.ownLoopsOk(l));
for (const [r, h, th] of [[3, 2, 1], [1, 5, 1], [4, 0.5, 2], [0.5, 1, 1]]) run('prePunch', { r, h, th }, () => SF.prePunch(r, h, th));
for (const th of [0.5, 1, 2]) run('slitWidth', { th }, () => SF.slitWidth(th));
for (const res of [undefined, 0, 10, 64, 100, 200, NaN]) { run('circleSegs', { res }, () => SF.circleSegs(res)); run('koSides', { res }, () => SF.koSides(res)); }
// formSizeProblem: every shape at a spread of sizes
const variants = {
  dimple: [{}, { diameter: 1 }, { depth: 0.1 }, { depth: 6 }], emboss: [{}, { top: 7.9 }, { top: -1 }, { diameter: 1 }],
  louver: [{}, { height: 1 }, { width: 1 }, { height: 6, width: 4 }, { length: 8 }], bridge: [{}, { height: 1 }, { length: 5 }, { width: 1.5 }],
  knockout: [{}, { diameter: 3 }, { offset: 2 }, { offset: 0.01 }, { tabWidth: 0.5 }, { tabs: 6, tabWidth: 20 }], lance: [{}, { width: 1 }, { length: 2 }, { height: 1 }, { height: 12 }],
  flange: [{}, { diameter: 1 }, { height: 0.5 }, { height: 50 }], own: [{}, { loops: [] }, { loops: [loops.bow] }, { depth: 0.1 }, { loops: [[[0, 0], [1, 0], [1, 1], [0, 1]]] }],
  body: [{}, { punch: null }, { punch: { ...punch, rest: 3 } }],
};
for (const s of shapes) for (const v of variants[s]) for (const th of [1, 2]) { const f = { ...withShape(s), ...v }; run('formSizeProblem', { f, th }, () => SF.formSizeProblem(f, th)); }
run('formSizeProblemShape', {}, () => SF.formSizeProblem({ shape: 'nope' }, 1));
// the footprints
for (const s of shapes) for (const v of (variants[s].slice(0, 1))) for (const [angle, res, th] of [[0, 64, 1], [30, 24, 2], [-45, 100, 0.5]]) {
  const f = { ...withShape(s), ...v, angle }; const c = [3, -2];
  run('formFootprint', { f, c, res, th }, () => SF.formFootprint(f, c, res, th));
}
for (const f of [{ ...SF.formDefaults('knockout'), tabs: 3, tabWidth: 4 }, { ...SF.formDefaults('knockout'), tabs: 1, diameter: 12 }, { ...SF.formDefaults('knockout'), tabs: 6, tabWidth: 1 }]) {
  for (const n of [48, 96]) run('slitRuns', { f, n }, () => SF.slitRuns(f, n));
  run('tabAngles', f, () => SF.tabAngles(f));
  run('formFootprintKo', { f, c: [0, 0], res: 64, th: 1.5 }, () => SF.formFootprint(f, [0, 0], 64, 1.5));
}
run('circLoop', { c: [1, 2], R: 3, n: 7 }, () => SF.circLoop([1, 2], 3, 7));
run('chunk3', {}, () => SF.chunk3([1, 2, 3, 4, 5, 6]));
// the tools
const toolSum = (t) => ({ add: sum(t.add), cut: sum(t.cut), ...(t.slit ? { slit: sum(t.slit) } : {}), ...(t.cut2 ? { cut2: sum(t.cut2) } : {}) });
for (const s of shapes) for (const th of [1, 2]) for (const res of [64, 24]) {
  const f = withShape(s, th); if (s === 'body' && th > 1.5) continue;
  run('formTools', { f, th, res }, () => toolSum(SF.formTools(M, T, f, th, res)));
}
for (const f of [{ ...SF.formDefaults('knockout'), tabs: 4, tabWidth: 3, diameter: 24 }, { ...SF.formDefaults('lance'), length: 16 }, ownF({ open: true }), { ...SF.formDefaults('emboss'), top: 0 }, { ...SF.formDefaults('bridge'), height: 4 }, { ...SF.formDefaults('dimple'), diameter: 12, depth: 6 }])
  run('formToolsMore', { f, th: 1.5, res: 48 }, () => toolSum(SF.formTools(M, T, f, 1.5, 48)));
run('formToolsLift', {}, () => { const f = SF.formDefaults('lance'); return toolSum(SF.formTools(M, T, f, 1, 64, 2.5)); });
for (const [name, loop] of Object.entries({ square: loops.square, l: lloop, star: loops.star })) for (const [z0, z1, foot, tanL, grow] of [[-0.3, 1.5, 0, 0.5, 0], [0.7, 3, 1, 0.58, -1.2], [0, 2, 0, 3, 0]]) {
  const l = SF.simpleLoop(loop);
  run('leanSolid', { name, l, z0, z1, foot, tanL, grow }, () => sum(SF.leanSolid(M, T, l, z0, z1, foot, tanL, grow, 64)));
}
// sheet-forms-own: a fake store, the list, the part's forms
const mkStore = (text, blocked) => { const st = { text, blocked }; globalThis.localStorage = { getItem: () => st.text ?? null, setItem: (k, v) => { if (st.blocked) throw new Error('blocked'); st.text = v; } }; return st; };
const own = (name, extra = {}) => ({ name, loops: [lloop], depth: 1.5, lean: 30, open: false, note: 'n', ...extra });
const raws = [own('A'), own(' B  b '), own(''), own('x'.repeat(41)), own('C', { loops: [] }), own('D', { loops: [loops.bow] }), own('E', { depth: 0 }), own('F', { lean: 90 }), own('G', { open: 1 }), own('H', { note: 'x'.repeat(121) }), own('I', { note: undefined }), own('J', { loops: [[[0, 0], [1, 1]]] }),
  own('K', { loops: [Array.from({ length: 401 }, (_, i) => [i, i % 2])] }), own('L', { loops: [[[0, 0], [1e6, 0], [0, 1]]] }), own('M\u0001<x>"y'), 5, null, [], { name: 'P', punch: punch, note: 'pn\u0001' }, { name: 'Q', punch: { ...punch, rest: 99 }, note: '' }, { name: 'R', punch: null }, { name: 'S', punch: { v: [] } }, own('T', { loops: [lloop.map(([x, y]) => [x + 10.1234567, y - 3.25])] })];
for (const r of raws) { run('checkForm', r, () => SFO.checkForm(r, [])); run('checkFormTaken', r, () => SFO.checkForm(r, ['A', 'B b'])); }
run('centred', {}, () => SFO.centred([[0, 0], [10, 0], [10, 4.123456789], [0, 4]]));
const names = (l) => l.map((e) => e.name);
const fresh = (init = [], stored = null, blocked = false) => { const st = mkStore(stored, blocked); SFO.resetForms(); SFO.setList(init, { store: false }); return st; };
{
  const ops = [['save', own('Zed'), -1], ['save', own('Amy', { open: true }), -1], ['save', own('Zed'), -1], ['save', own('Bob'), 0], ['save', own('Bob2'), 99], ['save', { name: 'bad' }, -1], ['save', { name: 'Body', punch, note: 'from a body' }, -1], ['remove', 1], ['remove', 99], ['remove', -1]];
  const incoming = [own('Zed'), own('Q2')];
  run('formsSequence', { ops, incoming }, () => {
    const st = fresh(); const log = [];
    for (const [op, a, i] of ops) { if (op === 'save') log.push(SFO.saveForm(a, i)); else { SFO.removeForm(a); log.push(names(SFO.getList())); } }
    return { log, list: SFO.getList(), store: st.text, text: SFO.listText(), clashes: SFO.clashes(incoming), all: SFO.allForms(), one: SFO.getForm(SFO.getList()[0]?.name), none: SFO.getForm('nope') };
  });
  const init = [own('Zed'), own('Amy')];
  for (const [inc, replace] of [[[own('Zed', { depth: 9 }), own('New')], false], [[own('Zed', { depth: 9 }), own('New2')], true], [[], false], [Array.from({ length: 100 }, (_, i) => own('n' + i)), false]])
    run('mergeForms', { init, inc, replace }, () => { const st = fresh(init); const r = SFO.mergeForms(inc, replace); return { r, list: SFO.getList(), store: st.text }; });
  const part = { features: [{ type: 'sheetform', shape: 'own', form: 'Zed', loops: [lloop], depth: 2, lean: 20, open: true }, { type: 'sheetform', shape: 'own', form: 'Zed', loops: [lloop] }, { type: 'sheetform', shape: 'body', form: 'Body', punch }, { type: 'sheetform', shape: 'own', form: 'NoLoops', loops: [] }, { type: 'sheetform', shape: 'dimple', form: 'x' }, { type: 'sheetform', shape: 'body', form: 'NoPunch' }, { type: 'sheetbase' }, { type: 'sheetform', shape: 'own', form: '' }] };
  run('usedForms', { part, init }, () => { fresh(init); return SFO.usedForms(part); });
  run('usedFormsNoFeatures', {}, () => SFO.usedForms({}));
  const adopt = [undefined, null, 'x', new Array(101).fill(0), [own('PA'), own('PB')], [own('PA'), own('PA')], [own('PA'), { name: 'Bad', loops: [] }], [5], [{ name: 7 }], [own('Zed', { depth: 3 })]];
  for (const raw of adopt) run('adoptPartForms', { raw, init }, () => { fresh(init); let r = 'ok'; try { SFO.adoptPartForms(raw); } catch (e) { r = e.message; } return { r, all: SFO.allForms(), list: SFO.getList() }; });
  const pics = [own('p'), { name: 'b', punch }, { name: 'b2', punch: { ...punch, rest: 77 } }];
  run('formPicture', { pics }, () => pics.map((e) => SFO.formPicture(e)));
  run('punchSize', { pics }, () => pics.slice(1).map((e) => SFO.punchSize(e)));
}
// the file text
const fileText = (o) => JSON.stringify(o);
const goodList = { format: 'partcraft-sheet-forms', version: 1, forms: [own('A'), own('B')] };
const tests = [fileText(goodList), '{bad', fileText({ ...goodList, format: 'x' }), fileText({ ...goodList, version: 0 }), fileText({ ...goodList, version: 1.5 }), fileText({ ...goodList, version: 3 }), fileText({ ...goodList, forms: 5 }), fileText({ ...goodList, forms: new Array(101).fill(own('Z')) }), fileText({ ...goodList, forms: [own('A'), own('A')] }), fileText({ ...goodList, forms: [own('A'), own('B', { depth: -1 })] }), fileText({ ...goodList, version: 2, forms: [own('A'), { name: 'Bd', punch, note: '' }] }), '[]', 'null', fileText({ ...goodList, forms: [{ name: 'x'.repeat(50) }] }), fileText({ ...goodList, forms: [{ name: 9 }] })];
for (const t of tests) run('readListText', { t }, () => SFO.readListText(t));
for (const [stored, blocked] of [[fileText(goodList), false], ['{bad', false], [null, false], [fileText({ ...goodList, version: 2, forms: [own('A'), { name: 'Bd', punch, note: '' }] }), false]])
  run('loadList', { stored }, () => { const st = mkStore(stored, blocked); SFO.resetForms(); const list = SFO.loadList(); return { list, store: st.text }; });
run('saveBlocked', {}, () => { const st = fresh([], null, true); return { r: SFO.saveForm(own('X'), -1), list: SFO.getList(), store: st.text }; });
run('saveStored', {}, () => { const st = fresh([], null, false); const r = SFO.saveForm(own('X'), -1); return { r, store: st.text }; });
save();
