// Node oracle for looks3d.js, design-option-read.js, design-options.js, kind-template-store.js and cloud-crop.js (model parts) of BimCraft 0.17.0.
// The model reads and the ops run on one model text written to tests/data/fp19f4_b_model.ifc; the ops run through the real `op` of model-ops.js.
//   node tests/fp19f4_b_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt, extendModel } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const base = fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8');
const guids = { w1: 'W1aaaaaaaaaaaaaaaaaaaa', w2: 'W2aaaaaaaaaaaaaaaaaaaa', w3: 'W3aaaaaaaaaaaaaaaaaaaa', w4: 'W4aaaaaaaaaaaaaaaaaaaa', w5: 'W5aaaaaaaaaaaaaaaaaaaa' };
const text = extendModel(base, ({ E, pset, guid, q, project }) => {
  const wall = (g, name) => E(`IFCWALL('${g}',#5,${q(name)},$,$,$,$,$,$)`);
  const w1 = wall(guids.w1, 'W1'), w2 = wall(guids.w2, 'W2'), w3 = wall(guids.w3, 'W3'), w4 = wall(guids.w4, 'W4'); wall(guids.w5, 'W5');
  const wt = E(`IFCWALLTYPE('${guid()}',#5,'T',$,$,$,$,$,$,.STANDARD.)`);
  const mem = (id, set, opt) => pset(id, 'CadCraft_DesignOption', [['Set', 'IFCLABEL', q(set)], ['Option', 'IFCLABEL', q(opt)]]);
  mem(w1, 'Phase', 'A'); mem(w2, 'Phase', 'B'); mem(w3, 'Phase', 'B'); mem(w4, 'Ghost', 'X'); mem(wt, 'Phase', 'A');
  const sets = (o) => ['IFCTEXT', q(JSON.stringify(o))];
  pset(project, 'CadCraft_DesignOptions', [['Phase', ...sets({ options: ['A', 'B', ' B ', '', 'C\u0001d'], primary: 'B' })], ['2', ...sets({ options: ['x'], primary: 'zz' })], ['Bad', 'IFCTEXT', q('not json')], ['Empty', ...sets({ options: [] })], ['Gone', 'IFCTEXT', q('')], ['1', ...sets({ options: ['p', 'q'], primary: 'q' })]]);
  const tpl = (kind, settings) => ['IFCTEXT', q(JSON.stringify({ kind, settings }))];
  pset(project, 'CadCraft_KindTemplates', [
    ['Ceil', ...tpl('rcp', { cut: '2400', top: -5, scale: 99999, detail: 'fine', hidden: ['IfcWall', 'IfcWall', 'Wall', 'IfcSpace_x', 7], display: { byCategory: { IfcWall: { color: '#ff0000' } }, byElement: { x: { color: '#00ff00' } } }, underlay: 'u'.repeat(80), turn: { turnBy: 'north', turnDeg: 30 }, hand: { hand: 'ruled' }, look: { look: 'white', keepGlass: false } })],
    ['Elev', ...tpl('elevation', { detail: 'bogus', scale: 50, crop: [0, 0, 10, 10], depthCue: { near: 1000, far: 5000, faint: 40 }, designChoice: { Phase: 'A', '': 'x', Q: 5 }, phase: { view: 'demo', pale: true }, hand: { hand: 'sketch', strength: 3 }, look: { look: 'off' }, noSheetRef: true })],
    ['Sect', ...tpl('section', { crop: [5, 5, 1, 1], cutPriority: false, depthCue: { on: false }, phase: { view: 'nope', pale: true } })],
    ['View3', ...tpl('3d', { look: { look: 'toon', time: '17.26', soft: true }, phase: { view: 'existing' }, explode: { pct: 50, gap: 2, by: 'trade', off: ['mep'] }, designChoice: { Phase: 'B' }, crop: { on: true, center: [1, 2, 3], size: [4, 5, 6], angle: 400 }, services: { storey: 'S1', hidden: ['a b', '', '-x'] } })],
    ['View3b', ...tpl('3d', { look: { look: 'weird', time: 'x' }, explode: { pct: 0 }, crop: { size: [0, 0, 0] } })],
    ['Odd', 'IFCTEXT', q('{"kind":"plan","settings":{}}')], ['Broken', 'IFCTEXT', q('{')], ['Zed', ...tpl('rcp', null)]]);
  pset(project, 'CadCraft_ViewTemplateRefs', [['rcp:LVL1', 'IFCTEXT', q('Ceil')], ['rcp:LVL2', 'IFCTEXT', q('Elev')], ['elevation:north', 'IFCTEXT', q('Elev')], ['section:SEC1', 'IFCTEXT', q('Sect')], ['section:SEC2', 'IFCTEXT', q('Gone')], ['plan:x', 'IFCTEXT', q('Ceil')], ['elevation:east', 'IFCTEXT', q('')], ['section:', 'IFCTEXT', q('Sect')]]);
  pset(project, 'CadCraft_CloudCrop', [['Crop: scan', 'IFCTEXT', q('0 0 0 1 1 1 0 1 0')], ['Crop: scan#abcd1234', 'IFCTEXT', q('1 2 3 4 5 6 90 1 1')], ['Crop: other', 'IFCTEXT', q('none')], ['Crop: other#ffff0000', 'IFCTEXT', q('garbage')], ['Crop: old', 'IFCTEXT', q('5 5 5 2 2 2 0 0 0')], ['Crop: gone#11112222', 'IFCTEXT', q('none')], ['Crop: gone', 'IFCTEXT', q('1 1 1 1 1 1 0 1 1')]]);
});
fs.writeFileSync(path.join(OUT, 'fp19f4_b_model.ifc'), text);
const s = await session(REL, text);
const L3 = await s.imp('looks3d.js'), DO = await s.imp('design-options.js'), KT = await s.imp('kind-template-store.js'), CC = await s.imp('cloud-crop.js'), DR = await s.imp('design-option-read.js');
const w = s.writer();
const out = {};
// ---- looks3d
const timeIn = [12, '17.26', 'x', null, -3, 30, 5.55, '', true, [], '9', 24.04, 0.04];
out.looks = {
  clean: [...L3.LOOKS3D, 'nope', null, 5, undefined].map((x) => [x ?? null, L3.cleanLook(x)]), mood: ['day', 'night', 'x', null].map((x) => [x, L3.cleanMood(x)]),
  time: timeIn.map((x) => [clean(x), L3.cleanTime(x)]), moodOf: [0, 5, 5.1, 7.9, 8, 15.9, 16, 20.4, 20.5, 23, 24, 'x'].map((h) => [h, L3.moodOfTime(h)]),
  sun: [[12, 48, 80], [6, 48, 80], [18, 48, 172], [0, -33, 355], [9.5, 70, 1], [15, 0, 200], [3, 89, 100], ['x', 40, 40]].map(([h, lat, doy]) => ({ h, lat, doy, out: clean(L3.sunAt(h, { lat, doy })) })),
  doy: ['2026-12-17', '2024-02-29', '2025-02-29', '2026-13-01', ' 2026-01-01 ', '2026-1-1', null, 'x', '2026-04-31', '0000-01-01', '2026-02-30'].map((d) => [d, L3.doyOf(d)]),
  place: [{ lat: 48, north: [1, 1] }, { lat: 91 }, { lat: null }, null, { lat: '40', north: [0, 0] }, { lat: 10, north: ['a', 1] }, { lat: -20, north: [-1, 0] }, { lat: 10, north: [] }, { lat: 0 }].map((x) => [x, clean(L3.placeOf(x))]),
  dir: [[0, 0], [45, 90], [90, 180], [-10, 270]].map(([e, a]) => [e, a, clean(L3.sunDir(e, a))]),
  mood_light: [[12, 48, 80, 0], [18, 48, 80, 20], [20, 48, 80, 0], [23, 48, 355, -30], [3, 10, 100, 400], [6.5, 60, 172, 0], [17, 0, 80, 0]].map((a) => ({ a, out: clean(L3.moodLight(...a)) })),
  toon: [['#ff0000', 3], ['00ff00', 3], ['#0000ff', 5], ['#000000', 3], ['#808080', 2], ['#ffffff', 9], ['#123456', 1], ['zz', 3], ['#abc', 3], ['#a1b2c3', 4.7]].map(([h, n]) => [h, n, L3.toonQuant(h, n)]),
  encode: [{ look: 'toon', time: 17 }, { look: 'shaded', time: 12 }, { look: 'shaded' }, { look: 'x', time: 3.33 }, null, { time: 5 }, { look: 'clay', time: null }].map((x) => [x, L3.encodeLook(x)]),
  decode: ['toon 17', 'shaded 12', 'shaded 12.0', 'x y', ' clay  3 ', 'clay', '', null, 'a b c', 'water 99'].map((x) => [x, clean(L3.decodeLook(x))]),
};
// ---- design options reads
const ro = (r) => [...r].map(([k, v]) => [k, clean(v)]);
out.do = { raw: clean([...DO.readSets(w)]), choice: [undefined, {}, { Phase: 'A' }, { Phase: 'zzz', 2: 'x', 1: 'p' }, null].map((c) => ({ c: c ?? null, out: clean([...DO.choiceOf(DO.readSets(w), c)]) })),
  clean: [{ Phase: 'A', '': 'b', X: '', Y: 3, Z: 'z' }, [], null, 'x', {}, Object.fromEntries(Array.from({ length: 60 }, (_, i) => ['k' + i, 'v'])), { 5: 'a', b: 'c', 2: 'd' }].map((o) => [clean(o), clean(DO.cleanChoice(o))]),
  hiddenFor: [undefined, {}, { Phase: 'A' }, { Phase: 'B', Ghost: 'X' }, { 2: 'x' }].map((c) => ({ c: c ?? null, out: clean([...DO.hiddenFor(w, c ?? {})].sort()) })),
  notPrimary: DO.countNotPrimary(w), roomWalls: [clean([...DO.roomWallsHidden(w, {})].sort()), clean([...DO.roomWallsHidden(w, { Phase: 'A' })].sort())],
  hiddenIn: clean([...DO.hiddenInModel(w, [guids.w1, guids.w2, 'nope'], 100000)]),
  itemHidden: [[{ guid: guids.w1 }, [guids.w1]], [{ refs: [guids.w1, { a: guids.w2 }] }, [guids.w2]], [{ ref: guids.w3 }, [guids.w3]], [{ walls: [guids.w4] }, [guids.w1]], [{}, [guids.w1]], [{ guid: 'x' }, []], [{ refs: [5, null, { z: 1 }] }, [guids.w1]]].map(([d, g]) => [d, g, DO.itemHidden(d, new Set(g))]),
  without: (() => { const model = { walls: [{ id: 1, guid: guids.w1 }, { id: 2, guid: guids.w2 }, { id: 3, guid: 'q' }], openings: [{ guid: 'o1', wall: 1 }, { guid: 'o2', wall: 3 }, { guid: guids.w3, wall: 3 }], niches: [{ guid: 'n1', wall: 2 }, { guid: 'n2', wall: 3 }] }; return [[[], model], [[guids.w1], model], [[guids.w1, guids.w2, guids.w3], model], [[guids.w1], { walls: [{ id: 1, guid: guids.w1 }], openings: [] }]].map(([g, m]) => ({ g, m, out: clean(DO.withoutHidden(m, new Set(g))) })); })(),
  guidsOf: [['Phase', 'A'], ['Phase', 'B'], ['Ghost', 'X'], ['Phase', 'Z']].map(([a, b]) => [a, b, clean(DO.guidsOf(w, a, b))]),
  optionOf: [guids.w1, guids.w5, 'nope', guids.w4].map((g) => [g, clean(DO.optionOf(w, g))]),
};
// ---- kind templates reads
out.kt = { templates: clean(KT.readKindTemplates(w)), refs: clean([...KT.readTemplateRefs(w)]),
  followed: ['rcp:LVL1', 'rcp:LVL2', 'elevation:north', 'section:SEC1', 'section:SEC2', 'elevation:east', 'x', 'plan:x'].map((k) => [k, clean(KT.followed(w, k))]), all: clean([...KT.followedAll(w)]),
  sets: (() => { const t = KT.readKindTemplates(w), r = []; for (const x of t) for (const k of ['crop', 'hand', 'look', 'cut', 'phase', 'explode', 'x']) r.push([x.name, k, KT.sets(x, k)]); r.push([null, 'cut', KT.sets(null, 'cut')]); return r; })(),
  clean: [['rcp', { cut: 'x', top: '5', hidden: 'no' }], ['elevation', { crop: [0, 0, 1, 1], depthCue: 5, designChoice: [] }], ['3d', { crop: { size: [1, 1, 1] }, look: null, services: { storey: '', hidden: ['x y', '-'] } }], ['3d', { services: { hidden: [] } }], ['section', 5], ['nokind', {}], ['rcp', null], ['3d', { look: { look: 'clay', time: 99 }, explode: { pct: 5000 } }]].map(([k, s2]) => [k, clean(s2), clean(KT.cleanSettings(k, s2))]),
};
{
  const own = { detail: 'fine', scale: 100, cutPriority: true, crop: [0, 0, 5, 5], display: { byElement: { a: 1 }, byCategory: { IfcWall: 1 } }, phase: 'result', pale: false, depthCue: null };
  out.kt.overlayP = KT.readKindTemplates(w).map((t) => [t.name, clean(KT.overlayProjected(own, t))]).concat([['none', clean(KT.overlayProjected(own, null))]]);
  const views = [{ name: 'v', template: 'View3', look: 'wire', time: 3, soft: true, phase: 'demo', pale: true, explode: { pct: 1 }, designChoice: { Q: 'a' }, crop: { on: false } }, { name: 'v', template: 'View3b' }, { name: 'v', template: 'Ceil' }, { name: 'v' }, { name: 'v', template: 'nope' }];
  out.kt.overlay3 = views.map((v) => ({ v, out: clean(KT.overlayView3d(v, KT.readKindTemplates(w))) }));
}
// ---- cloud crop
const rc = (n, i) => { const r = CC.readCloudCrop(w, n, i); return r === undefined ? 'undefined' : r; };
out.cc = { read: [['scan', ''], ['scan', 'abcd1234'], ['scan', 'zzzz'], ['other', ''], ['other', 'ffff0000'], ['other', '00000001'], ['old', 'a1'], ['gone', '11112222'], ['gone', ''], ['nothing', ''], ['', ''], ['SCAN.las', ''], ['Scan.LAZ', 'abcd1234']].map(([n, i]) => [n, i, clean(rc(n, i))]),
  legacy: [['scan', 'abcd1234'], ['scan', 'new1'], ['old', 'a1'], ['old', ''], ['gone', '11112222'], ['other', 'ffff0000'], ['nothing', 'z']].map(([n, i]) => [n, i, CC.legacyCloudCrop(w, n, i)]),
  scan: [{ name: 'a.las', size: 100, min: [0, 0, 0], max: [1.234, 5, 6] }, { name: 'B.E57', size: 0, min: null, max: [1] }, { name: 'c', size: 'x', min: [NaN, 'a', 3.456, 9], max: new Float64Array([1, 2, 3]) }, null, { name: '', size: 5 }, { name: 'ünï.ply', size: 12345678901, min: [1e10, -0.004, 0.005], max: [] }].map((i) => [clean(i), CC.scanId(i)]),
};
// ---- the ops through the real op
const steps = [];
const state = () => ({ sets: clean(DO.readSets(w)), mem: clean([...DO.hiddenFor(w, {})].sort()), rows: clean(w.readPset(Number(/#(\d+)=IFCPROJECT\(/.exec(text)[1]), 'CadCraft_DesignOptions')), crops: clean(w.readPset(Number(/#(\d+)=IFCPROJECT\(/.exec(text)[1]), 'CadCraft_CloudCrop')) });
const run = (fn, args, make) => { const r = attempt(() => make(...args)(s.ctx)); steps.push({ fn, args, ...r, state: state() }); };
run('addSet', ['New', ''], (n, o) => DO.addSet(n, o)); run('addSet', ['New', 'x'], (n, o) => DO.addSet(n, o)); run('addSet', ['  ', ''], (n, o) => DO.addSet(n, o)); run('addSet', ['Second', 'Opt 1'], (n, o) => DO.addSet(n, o));
run('addOption', ['Phase', 'D'], (a, b) => DO.addOption(a, b)); run('addOption', ['Phase', 'A'], (a, b) => DO.addOption(a, b)); run('addOption', ['Nope', 'A'], (a, b) => DO.addOption(a, b)); run('addOption', ['Phase', ''], (a, b) => DO.addOption(a, b));
run('setPrimary', ['Phase', 'A'], (a, b) => DO.setPrimary(a, b)); run('setPrimary', ['Phase', 'Q'], (a, b) => DO.setPrimary(a, b)); run('setPrimary', ['Q', 'A'], (a, b) => DO.setPrimary(a, b));
run('assign', [[guids.w5, 'nope'], 'Phase', 'D'], (g, a, b) => DO.assign(g, a, b)); run('assign', [guids.w4, 'Phase', 'A'], (g, a, b) => DO.assign(g, a, b)); run('assign', [[guids.w1], 'Phase', 'zz'], (g, a, b) => DO.assign(g, a, b));
run('toMain', [[guids.w5, guids.w4, 'x']], (g) => DO.toMain(g)); run('toMain', [guids.w1], (g) => DO.toMain(g));
run('renameOption', ['Phase', 'D', 'Dee'], (a, b, c) => DO.renameOption(a, b, c)); run('renameOption', ['Phase', 'A', 'B'], (a, b, c) => DO.renameOption(a, b, c)); run('renameOption', ['Phase', 'Nope', 'z'], (a, b, c) => DO.renameOption(a, b, c)); run('renameOption', ['Phase', 'B', ' '], (a, b, c) => DO.renameOption(a, b, c)); run('renameOption', ['Phase', 'B', 'Bee'], (a, b, c) => DO.renameOption(a, b, c));
run('removeOption', ['Second', 'Opt 1'], (a, b) => DO.removeOption(a, b)); run('removeOption', ['Phase', 'Bee'], (a, b) => DO.removeOption(a, b)); run('removeOption', ['Phase', 'zzz'], (a, b) => DO.removeOption(a, b));
run('acceptPrimary', ['Phase'], (a) => DO.acceptPrimary(a)); run('acceptPrimary', ['Phase'], (a) => DO.acceptPrimary(a));
run('removeSet', ['New'], (a) => DO.removeSet(a)); run('removeSet', ['New'], (a) => DO.removeSet(a));
run('setCloudCrop', ['scan', { on: true, center: [1, 2, 3], size: [2, 2, 2], angle: 10 }, 'abcd1234'], (n, c, i) => CC.setCloudCrop(n, c, i)); run('setCloudCrop', ['other', null, ''], (n, c, i) => CC.setCloudCrop(n, c, i)); run('setCloudCrop', ['old', { on: true, size: [1, 1, 1] }, 'a1'], (n, c, i) => CC.setCloudCrop(n, c, i)); run('setCloudCrop', ['', null, ''], (n, c, i) => CC.setCloudCrop(n, c, i)); run('setCloudCrop', ['brand.las', { on: false }, ''], (n, c, i) => CC.setCloudCrop(n, c, i));
// markMade while editing
DO.setEditing('Second', 'Opt 1');
{ const wr = s.writer(); const r = attempt(() => wr.run((ww) => { DO.markMade(ww, [guids.w5, guids.w1, 'nope']); return null; })); steps.push({ fn: 'markMade', args: [[guids.w5, guids.w1, 'nope'], ['Second', 'Opt 1']], ...r, state: state() }); }
DO.setEditing(); out.editing = clean([DO.editOption(), DO.setEditing('S', 'O'), DO.editOption(), DO.setEditing('S', ''), DO.editOption()]);
DO.setEditing('S', 'O'); DR.followEditing('S', 'O', { set: 'S', option: 'P' }); const e1 = clean(DO.editOption()); DR.followEditing('S', null, null); out.editing2 = [e1, clean(DO.editOption())];
out.replay = clean((() => { DO.setEditing('S', 'O'); const seen = []; const r = DR.replayEditing({ set: 'T', option: 'U' }, () => { seen.push(DO.editOption()); return 5; }); const after = DO.editOption(); const r2 = DR.replayEditing(null, () => { seen.push(DO.editOption()); return 6; }); DO.setEditing(); return { r, r2, seen, after }; })());
out.steps = steps;
fs.writeFileSync(path.join(OUT, 'fp19f4_b_oracle.json'), JSON.stringify({ generator: 'fp19f4_b_oracle.mjs', ...out }));
console.log('steps', steps.length, 'refused', steps.filter((x) => x.throws).length, 'templates', out.kt.templates.length);
