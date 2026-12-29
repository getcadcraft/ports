// Node oracle for struct-types.js and model-columns.js (BimCraft 0.17.0): the section catalogue and member specs (read only), then writer steps
// on the base model (tests/data/fp21b3_base.ifc, made by tests/fp21b3_bases.mjs) run in ONE change each: the real functions, with the
// model-ops `op` replaced by "run the body in this writer" (no follow-ups; they are not in the Rust).
//   node tests/fp21b3_cols_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8'), info = JSON.parse(fs.readFileSync(path.join(OUT, 'fp21b3_base_info.json'), 'utf8'));
const ST = await B.imp('struct-types.js');
const COL = await modWith(B, SCR, 'model-columns.js', ['writeColumn', 'heightOf', 'typeSet', 'columnTypeShows', 'showRows'], true);
const out = { info, read: [], pure: {}, ops: [] };
// ---- pure: the catalogue
const ukName = (n) => /^(UB|UC|PFC|UEA|EA|CFSHS|CFRHS|CFCHS|SHS|RHS|CHS|HFSHS|HFRHS|HFCHS|L\d)|(UB|UC|PFC|SHS|RHS|CHS)$/i.test(String(n || '').replace(/\s|×/g, ''));
const names = ['W12X26', 'w12x26', ' W12X26 ', 'HEB200', 'UC203x203x46', '203x203x46UC', '203x203x46 UC', 'UB305x165x40', '305×165×40UB', 'L100x100x10', 'L100x75x8', 'SHS100x5', 'HFSHS100x5', 'CFSHS100x5', 'RHS200x100x8', 'HFRHS200x100x8',
  '200x100x8RHS', 'CHS114.3x6.3', 'UPN200', 'IPE300', 'HSS6X6X3/8', 'PIPE4STD', 'nope', '', 'W', 'EA', 'EA100x100x10', 'UEA100x75x8', 'PFC200x75x23', 'UB', '305X165X40 UB', 'SHS100X100X5', 'SHS100X5.0', 'RHS200X100X8.0'];
out.pure.fam = clean(ST.sectionFamilies());
const UK = new Set(['UB', 'UC', 'PFC', 'EA', 'UEA', 'SHS', 'RHS', 'CHS', 'CFSHS', 'CFRHS', 'CFCHS']);
out.pure.names = Object.fromEntries(ST.sectionFamilies().filter((f) => !UK.has(f.id)).map((f) => { const n = ST.sectionNames(f.id); return [f.id, { n: n.length, first: n[0], last: n.at(-1), mid: n[n.length >> 1] }]; }));
out.pure.nameNone = clean(ST.sectionNames('nothing'));
out.pure.labels = Object.fromEntries(['W12X26', 'UB305X165X40', 'HSS6X6X3/8', 'L4X4X1/2', '', 'X1', '2X', 'ab', 'PIPE4STD', '5.5X5.5', 'A/2X3'].map((n) => [n, ST.sectionLabel(n)]));
out.pure.records = names.filter((n) => !ukName(n)).map((n) => [n, clean(ST.sectionRecord(n))]);
const sp = (s, w) => { try { return clean(ST.memberSpec(s, w)); } catch (e) { return { threw: thrown(e) }; } };
const specs = [{ shape: 'rect', width: 300, depth: 500 }, { shape: 'rect', width: 300.5, depth: 500.25, material: 'timber' }, { shape: 'rect', width: 300, depth: 500, material: 'steel' }, { shape: 'round', width: 400 }, { shape: 'round', width: 400, material: 'steel' },
  { shape: 'steel', section: 'W12X26' }, { shape: 'steel', section: 'HEB200', material: 'timber' }, { shape: 'steel', section: 'L100x75x8' }, { shape: 'steel', section: 'SHS100x5' }, { shape: 'steel', section: 'CHS114.3x6.3' }, { shape: 'steel', section: 'PFC200x75x23' }, { shape: 'steel', section: 'UB305x165x40' }, { shape: 'steel', section: 'Pipe4STD' }, { shape: 'steel', section: 'bad' }, { shape: 'steel' },
  { shape: 'rect', width: NaN, depth: 5 }, { shape: 'rect', width: '300', depth: '400' }, { shape: 'profile', profileId: info.profile }, { shape: 'profile', profileId: info.profile, material: 'timber' }, { shape: 'profile', profileId: 'zz' }, { shape: 'x', width: 100, depth: 100 }];
out.pure.specs = [];
const specs0 = specs;
const mkW = async (t) => (await B.load(t)).api;
const ed0 = await B.load(text), { ModelWriter } = B;
const w0 = new ModelWriter(B.WebIFC, ed0.api, ed0.mid);
for (const s of specs.filter((x) => !ukName(x.section))) {
  const r = { s: clean(s), noW: sp(s, null), withW: sp(s, w0) };
  try { const spec = ST.memberSpec(s, w0); r.loops = clean(ST.sectionLoops(spec)); r.key = spec.profile ? ST.profileKey(spec.profile) : null; } catch (e) { r.loops = null; }
  out.pure.specs.push(r);
}
out.pure.sizeText = [[0, 100.4], [0, 100.5], [0, 12.7], [304.8, 304.8], [25.4, 12.7], [25.4, 1], [25.4, 3.175], [1, 100], [304.8, 0]].map(([u, mm]) => [u, mm, ST.sizeText({ unitMm: u }, mm), ST.sizeText(null, mm)]);
out.pure.profiles = clean(ST.memberProfiles(w0).map((p) => [p.id, ST.profileKey(p)]));
// ---- read
const rd = (name, f) => out.read.push({ name, ...(() => { const w = new ModelWriter(B.WebIFC, ed0.api, ed0.mid); try { return { r: clean(f(w)) }; } catch (e) { return { threw: thrown(e) }; } })() });
rd('all', (w) => COL.readColumns(w)); rd('l1', (w) => COL.readColumns(w, info.levels[0].id)); rd('l2', (w) => COL.readColumns(w, info.levels[1].id)); rd('none', (w) => COL.readColumns(w, 99999));
rd('shows', (w) => [...COL.columnTypeShows(w)]);
rd('heights', (w) => { const lv = w.api && null; return COL.readColumns(w).map((c) => COL.heightOf([{ id: info.levels[0].id, guid: info.levels[0].guid, elevation: 0 }, { id: info.levels[1].id, guid: info.levels[1].guid, elevation: 3000 }], c)); });
// ---- writer steps
const C = (w) => COL.readColumns(w);
const lvl = (i) => info.levels[i].id;
const run = (w, s) => {
  switch (s.fn) {
    case 'profileDef': { const spec = ST.memberSpec(s.spec, w); const id = ST.profileDef(w, spec); return { id }; }
    case 'typeFor': { const spec = s.spec ? ST.memberSpec(s.spec, w) : null; return ST.typeFor(w, { cls: s.cls, predefined: s.predefined, name: s.name, spec, material: s.material ?? null }); }
    case 'setTyping': { const c = C(w)[s.col]; const spec = s.spec ? ST.memberSpec(s.spec, w) : null; ST.setTyping(w, c.id, { cls: s.cls, predefined: s.predefined, name: s.name, spec, material: s.material, ...(s.cardinal ? { cardinal: s.cardinal } : {}) }); return {}; }
    case 'setWeight': { const c = C(w)[s.col]; ST.setWeight(w, c.id, s.qto, s.kg); return {}; }
    case 'writeColumn': {
      const base = s.col === undefined ? { ...COL_DEF, storey: lvl(s.lv ?? 0) } : { ...C(w)[s.col] };
      const c = { ...base, ...s.over }; if (s.fresh) c.id = null;
      return { id: COL.writeColumn(w, c) };
    }
    case 'remake': { const c = { ...C(w)[s.col], ...s.over }; return { id: COL.remakeColumn(w, c) }; }
    case 'raise': { const c = C(w)[s.col]; return { id: COL.raiseColumnIn(w, c, s.dz) }; }
    case 'copy': { const c = C(w)[s.col]; return { id: COL.copyColumn(w, c, s.dx, s.dy, s.guid) }; }
    case 'place': { const r = COL.placeColumns({ ...s.spec, storey: info.levels[s.lv ?? 0].guid })(w); return { id: r.id, ids: r.ids, n: r.made.size }; }
    case 'change': { const r = COL.changeColumn(C(w)[s.col].guid, s.ch)(w); return { id: r.id, ids: r.ids }; }
    case 'remove': { COL.removeColumns(s.cols.map((i) => C(w)[i].guid))(w); return {}; }
    case 'sync': return { n: COL.syncColumns(w, s.lv === undefined ? null : lvl(s.lv)) };
    case 'ground': return { n: COL.rebuildColumnsOnGround(w) };
    case 'show': { const r = COL.setColumnShow(s.cols.map((i) => C(w)[i].guid), s.ch)(w); return { id: r.id, ids: r.ids }; }
    case 'typeShow': { const r = COL.setColumnTypeShow(s.name, s.ch)(w); return { id: r.id }; }
    case 'typeShowFix': return {};
    default: throw new Error('step ' + s.fn);
  }
};
const COL_DEF = { shape: 'rect', width: 12 * 25.4, depth: 12 * 25.4, angle: 0, topLevel: '', topOffset: 0, height: 3000, baseOffset: 0, onGround: false, section: '', material: 'concrete', at: [100, 200], id: null };
const sc = async (name, steps) => { const r = await scenario(B, name, text, steps, run); out.ops.push(r); };
const L2G = info.levels[1].guid, L3G = info.levels[2].guid;
await sc('profileDef.all', specs.filter((s) => !ukName(s.section)).filter((s) => !['bad', 'zz'].includes(s.section) && s.profileId !== 'zz' && s.shape !== 'x' && !(s.shape === 'steel' && !s.section) && Number.isFinite(s.width ?? 1)).map((spec) => ({ fn: 'profileDef', spec })));
for (const s of [{ fn: 'profileDef', spec: { shape: 'steel', section: 'bad' } }, { fn: 'profileDef', spec: { shape: 'profile', profileId: 'zz' } }]) await sc('profileDef.err ' + s.spec.section, [s]);
await sc('typeFor', [{ fn: 'typeFor', cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'Concrete 300 x 500', spec: { shape: 'rect', width: 300, depth: 500 } }, { fn: 'typeFor', cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'Concrete 300 x 500', spec: { shape: 'rect', width: 300, depth: 500 } },
  { fn: 'typeFor', cls: 'IFCBEAMTYPE', predefined: 'BEAM', name: 'HEB200', spec: { shape: 'steel', section: 'HEB200' }, material: 'steel' }, { fn: 'typeFor', cls: 'IFCFOOTINGTYPE', predefined: 'PAD_FOOTING', name: 'F1' },
  { fn: 'typeFor', cls: 'IFCPILETYPE', predefined: 'BORED', name: 'P1', spec: { shape: 'round', width: 300 }, material: 'timber' }, { fn: 'typeFor', cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'Existing', spec: null }]);
const typeName = (c) => c; void typeName;
await sc('typing', [{ fn: 'setTyping', col: 0, cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'T2', spec: { shape: 'rect', width: 111, depth: 222 }, material: 'timber' }, { fn: 'setTyping', col: 0, cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'T2', spec: { shape: 'rect', width: 111, depth: 222 }, material: 'timber' },
  { fn: 'setTyping', col: 1, cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'T3', spec: null, material: 'steel' }, { fn: 'setTyping', col: 2, cls: 'IFCCOLUMNTYPE', predefined: 'COLUMN', name: 'T4', spec: null, material: 'concrete', cardinal: 8 }]);
await sc('weight', [{ fn: 'setWeight', col: 2, qto: 'Qto_ColumnBaseQuantities', kg: 123.4567 }, { fn: 'setWeight', col: 2, qto: 'Qto_ColumnBaseQuantities', kg: 1.00049 }, { fn: 'setWeight', col: 0, qto: 'Qto_ColumnBaseQuantities', kg: 5 }, { fn: 'setWeight', col: 0, qto: 'Nope', kg: 5 }]);
const wc = [
  ['rect', { shape: 'rect', width: 300, depth: 400 }], ['round', { shape: 'round', width: 350 }], ['steel', { shape: 'steel', section: 'W12X26' }], ['steel uk', { shape: 'steel', section: 'IPE300', material: 'concrete' }], ['profile', { shape: 'profile', profileId: info.profile }],
  ['timber turned', { shape: 'rect', width: 200, depth: 300, material: 'timber', angle: 45.123456789 }], ['top level', { topLevel: L2G, topOffset: 150 }], ['top level 3', { topLevel: L3G }], ['top below', { topLevel: info.levels[0].guid, height: 2500 }], ['base', { baseOffset: -600, height: 2600 }],
  ['show', { showOn: 'all', showAs: 'solid' }], ['show list', { showOn: [L2G, L3G], showAs: 'x' }], ['show home', { showOn: '' }],
  ['small', { width: 9 }], ['small d', { depth: 5 }], ['round small d', { shape: 'round', width: 50, depth: 1 }], ['short', { height: 5 }], ['base high', { baseOffset: 2995 }], ['nan base', { baseOffset: NaN }], ['bad steel', { shape: 'steel', section: 'zzz' }], ['bad profile', { shape: 'profile', profileId: 'q' }],
];
for (const [n, over] of wc) await sc('write.new ' + n, [{ fn: 'writeColumn', lv: 0, over, fresh: true }]);
for (const [n, over] of wc.slice(0, 13)) for (const col of [0, 2, 5]) await sc('write.old ' + col + ' ' + n, [{ fn: 'writeColumn', col, over }]);
await sc('remake', [{ fn: 'remake', col: 0, over: { width: 450 } }, { fn: 'remake', col: 1, over: { at: [3100, 2100], angle: 10 } }, { fn: 'remake', col: 3, over: {} }]);
await sc('raise', [{ fn: 'raise', col: 0, dz: 150 }, { fn: 'raise', col: 1, dz: -50 }, { fn: 'raise', col: 2, dz: 100 }, { fn: 'raise', col: 5, dz: 100 }]);
await sc('copy', [{ fn: 'copy', col: 0, dx: 500, dy: 600 }, { fn: 'copy', col: 2, dx: -1000, dy: 0, guid: '0AAAAAAAAAAAAAAAAAAAAA' }]);
await sc('place', [{ fn: 'place', lv: 0, spec: { points: [[1000, 1000], [2000, 1000], [3000, 1000]], shape: 'rect', width: 300, depth: 300 } }, { fn: 'place', lv: 1, spec: { points: [[0, 0]], shape: 'round', width: 300, topLevel: L3G } }]);
await sc('place.empty', [{ fn: 'place', lv: 0, spec: { points: [] } }]);
await sc('place.bad', [{ fn: 'place', lv: 0, spec: { points: [[1, 1]], width: 5 } }]);
await sc('place.nolevel', [{ fn: 'place', lv: 0, spec: { points: [[1, 1]] }, bogus: 1 }].map((s) => ({ ...s, lv: 0 })));
for (const [n, ch] of [['move', { at: [10, 20] }], ['turn', { angle: 33 }], ['size', { width: 500, depth: 600 }], ['top', { topLevel: L3G }], ['base', { baseOffset: -250 }], ['height', { height: 2900 }], ['topoff', { topOffset: 200 }], ['steel', { shape: 'steel', section: 'HEB200' }], ['mat', { material: 'timber' }], ['same', {}]])
  for (const col of [0, 1, 2]) await sc('change ' + col + ' ' + n, [{ fn: 'change', col, ch }]);
await sc('remove', [{ fn: 'remove', cols: [0, 3] }]); await sc('remove.none', [{ fn: 'remove', cols: [] }]);
await sc('sync', [{ fn: 'sync' }]); await sc('ground', [{ fn: 'ground' }]);
await sc('sync after change', [{ fn: 'writeColumn', col: 0, over: { topLevel: L2G } }, { fn: 'sync', lv: 0 }, { fn: 'sync' }]);
await sc('show', [{ fn: 'show', cols: [0, 1], ch: { showOn: 'all', showAs: 'solid' } }, { fn: 'show', cols: [0], ch: { showOn: '' } }]);
await sc('show.none', [{ fn: 'show', cols: [], ch: { showOn: 'all' } }]);
await sc('typeShow', [{ fn: 'typeShow', name: C0NAME(), ch: { showOn: 'all' } }, { fn: 'typeShow', name: C0NAME(), ch: { showOn: 'home', showAs: 'solid' } }]);
await sc('typeShow.none', [{ fn: 'typeShow', name: 'No such type', ch: { showOn: 'all' } }]);
function C0NAME() { return 'Concrete 300 x 300'; }
fs.writeFileSync(path.join(OUT, 'fp21b3_cols_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out).length, out.ops.filter((o) => o.threw).length, 'threw of', out.ops.length);
