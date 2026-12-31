// Node oracle for folder-scan.js (BimCraft 0.17.0). Writes data/fp22_b4_folder_oracle.json. The two file readers and the words are replaced by
// small stand-ins that read the test's own tables (file.id -> infos / health), and the day is written in UTC:
//   TZ=UTC node tests/oracle_js/fp22_b4_folder.mjs tests/data <bimcraft-0.17.0 release folder>
import { run, save } from '../fp22_b2_lib.mjs';
import { impPatched } from './fp22_b4_lib.mjs';
const F = await impPatched('folder-scan.js', ['fmtDay', 'extOf', 'dirOf', 'baseOf'], [
  ["import { readRevit, checkCompoundFile } from './rvt-reader.js';", "const checkCompoundFile = async (f) => globalThis.__fs.check(f), readRevit = async (f) => globalThis.__fs.read(f);"],
  ['import { t } from "./i18n.js";', "const t = (k, f) => (f ? k + '|' + Object.entries(f).map(([a, b]) => a + '=' + b).join(',') : k);"],
]);
const INFOS = {};
globalThis.__fs = {
  check: (f) => { if (f.health === 'ok') return { ok: true }; if (f.health === 'truncated') return { ok: false, code: 'truncated', message: 'cut off', expectedAtLeast: 1234 }; if (f.health === 'throw') throw new Error('boom'); return { ok: false, code: 'not_ole', message: 'bad file' }; },
  read: (f) => { if (f.read === 'truncated') throw Object.assign(new Error('cut short'), { code: 'truncated' }); if (f.read === 'error') throw new Error('bad read'); return INFOS[f.id] ?? { basic: {}, references: [] }; },
};
const DAY = 86400000, T0 = Date.UTC(2025, 2, 4, 5, 6, 7);
const mk = (path, o = {}) => ({ path, file: { id: path, size: o.size ?? 1000, lastModified: o.t ?? T0, health: o.health ?? 'ok', read: o.read ?? 'ok' } });
// ---- plain functions
const norms = ['a/b/../c', 'a\\b\\..\\c', '../x', 'a/../..', './a/./b//c/', '', '/', '//server/share/x', 'C:/x/y', 'a/b/c/../../..', 'a/b/c/../../../..', '...', 'a/.../b', '.hidden/x', 'a b/c d', 'é/ü'];
for (const p of norms) run('normalizePath', [p], F.normalizePath);
for (const n of ['x.ccbundle', 'x.ccbundle.zip', 'X.CCBUNDLE.ZIP', 'x.zip', 'ccbundle', '.ccbundle', 'x.ccbundle.zip.bak', 'a.ccbundlezip', '', 'x.CcBundle', 'x.ccbundle\n']) run('isBundleName', [n], F.isBundleName);
const hk = ['a/b/c.rvt', 'Tower_backup/x.rvt', 'Tower_BACKUP/x.rvt', 'a/Tower_log/x', 'Revit_Temp/x', 'revit_temp2/x', 'a/.git/x', '.x', '__MACOSX/a', '__macosx_/a', 'x_backup_/a', 'a//b', '/a/_log/x', '_backup/x', 'my_backupx/y', 'a/b_log', 'a/b_log/', 'a.rvt', '', 'a/ /b', 'Ünï_backup/x'];
for (const p of hk) run('isHousekeepingPath', [p], F.isHousekeepingPath);
for (const d of ['x_backup', 'X_LOG', 'revit_temp', 'REVIT_TEMP', '.a', '', '__macosx', 'a_backup\n', 'backup', '_log']) run('housekeepingDir', [d], (x) => F.HOUSEKEEPING_DIR.test(x));
for (const ms of [0, T0, T0 + DAY * 400, -DAY, Date.UTC(1999, 11, 31, 23, 59, 59), Date.UTC(2000, 1, 29), Date.UTC(2024, 1, 29, 12), Date.UTC(2100, 2, 1), 1e12, 8.64e15, 8.64e15 + 1, NaN, Infinity, -1, Date.UTC(1969, 11, 31), Date.UTC(1900, 0, 1), Date.UTC(9999, 11, 31)]) run('fmtDay', [Number.isNaN(ms) ? 'NaN' : ms === Infinity ? 'Infinity' : ms], (x) => F.fmtDay(x === 'NaN' ? NaN : x === 'Infinity' ? Infinity : x));
// ---- index and resolve
const folder1 = ['Tower.rvt', 'Arch/Site.rvt', 'X-Refs/a.dwg', 'Cad/X-Refs/a.dwg', 'a.dwg', 'deep/er/a.dwg', 'Keynotes.txt', 'Docs/plan.ifc', 'docs/PLAN.IFC', 'ex/same.dwg', 'ex/sub/dir/same.dwg', 'ex/long/long/same.dwg', 'Model/m.rvt', 'Space Name/b.dwg'].map((p) => mk(p));
const ix1 = F.indexFiles(folder1);
const refs = [
  { type: 'Revit', path: 'Arch/Site.rvt' }, { type: 'Revit', path: 'arch\\site.rvt' }, { type: 'CAD', path: '\\\\server\\share\\Proj\\Cad\\X-Refs\\a.dwg' }, { type: 'CAD', absolute: 'C:\\Users\\x\\Proj\\X-Refs\\a.dwg' }, { type: 'CAD', path: 'q\\a.dwg' }, { type: 'CAD', path: 'deep/er/a.dwg' },
  { type: 'Keynote', absolute: 'C:\\Users\\x\\AppData\\Keynotes.txt' }, { type: 'Keynote table', path: 'nope.txt' }, { type: 'Assembly Code', path: 'gone.txt' }, { type: 'IFC', absolute: 'D:/q/plan.ifc' }, { type: 'CAD', path: 'missing.dwg' }, { type: 'x' }, { path: '' }, { path: '   ' }, { path: '../up.dwg' }, { path: '../../a/../b.dwg' }, { path: './Arch/./Site.rvt' },
  { type: 'CAD', path: 'same.dwg' }, { type: 'CAD', absolute: '/other/same.dwg' }, { path: 'Space Name\\b.dwg' }, { path: 'C:/x/Model/m.rvt' }, { path: '/Arch/Site.rvt' }, { path: 'C:Arch/Site.rvt' }, { path: 'c:/arch/site.rvt' }, { path: 'a.dwg', absolute: 'Z:/other/place/nothing.dwg' }, { path: 'zzz.dwg', absolute: 'Z:/Arch/Site.rvt' }, { type: 'Keynote', path: 'x/Keynotes.txt' },
  { path: 5 }, { absolute: ['a'] }, { path: true }, { path: 'Tower.rvt', type: 5 }, { path: 'nothing.txt', type: 'KEYNOTES' }, { path: 'nothing.txt', type: ['assembly code'] }, {}, null, 'str',
];
for (const dir of ['', 'Arch', 'ex', 'ex/sub/dir', 'Cad', 'ARCH']) for (const [i, r] of refs.entries()) run('resolveLink', [dir, i], (d, k) => { const x = F.resolveLink(refs[k], d, ix1); return { ...x, match: x.match?.path ?? null }; });
run('indexFiles', ['folder1'], () => ({ paths: [...ix1.byPath.keys()], names: Object.fromEntries([...ix1.byName].map(([k, v]) => [k, v.map((f) => f.path)])) }));
run('indexFiles', ['dups'], () => { const i = F.indexFiles([mk('A/x.rvt'), mk('a/X.rvt'), mk('b/x.rvt', { size: 5 })]); return { paths: [...i.byPath].map(([k, v]) => [k, v.path, v.file.size]), names: Object.fromEntries([...i.byName].map(([k, v]) => [k, v.map((f) => f.path)])) }; });
// ---- groupModels
const gm = ['Tower.rvt', 'Tower.0004.rvt', 'Tower.0010.rvt', 'Tower.0002.rvt', 'tower.rvt', 'sub/Tower.rvt', 'Family.rfa', 'Family.0001.rfa', 'T.rte', 'T.rft', 'x.rvt.0001.rvt', 'Hello.World.rvt', 'Hello.World.0001.rvt', 'Plain.12345.rvt', 'Plain.123.rvt', 'Plain.00a1.rvt', 'a.0001.rvt', '.0001.rvt', 'noext', 'x.dwg', 'ü.rvt', 'Ü.0003.rvt', 'B/c.rvt', 'a/c.rvt', 'a.rvt', 'B.rvt', 'b.rvt', 'Tower.0004.rvt', 'weird.0001.0002.rvt', 'new\nline.0001.rvt', 'x.RVT', 'y.Rvt.0007.RVT', 'a_b.rvt', 'a-b.rvt', 'A B.rvt', 'a10.rvt', 'a9.rvt', 'a2.rvt'];
run('groupModels', ['all'], () => F.groupModels(gm.map((p) => mk(p))));
for (const [i, sub] of [[0, gm.slice(0, 6)], [1, gm.slice(6, 12)], [2, gm.slice(12, 20)], [3, gm.slice(20)], [4, []]]) run('groupModels', ['part' + i], () => F.groupModels(sub.map((p) => mk(p))));
run('groupModels', ['nopath'], () => F.groupModels([{ file: {} }]));
// ---- scanFolder
const mkInfo = (o = {}) => ({ basic: { worksharing: o.ws ?? 'Not enabled' }, references: o.refs ?? [] });
const scen = {
  basic: {
    files: [mk('Tower.rvt', { t: T0 + DAY * 5, size: 9000 }), mk('Tower.0001.rvt', { t: T0 }), mk('Tower.0002.rvt', { t: T0 + DAY }), mk('Arch/Site.rvt', { t: T0 + DAY * 9 }), mk('Blank.rvt'), mk('Family.rfa'), mk('X-Refs/a.dwg'), mk('x/plan.ifc'), mk('Tower_backup/Tower.0003.rvt'), mk('Tower_backup/Tower.0004.rvt'), mk('Tower_log/x.log'), mk('Revit_temp/a.tmp'), mk('notes.txt'), mk('a.dwl'), mk('b.BAK'), mk('c.sv$'), mk('p.ccbundle.zip'), mk('b.ccbundle'), mk('Cad/x.dxf'), mk('Cad/y.DGN'), mk('__MACOSX/y'), mk('.hidden/z'), mk('A.zip'), mk('z.ifc'), mk('b/a.ifc')],
    skipped: ['Skipped_backup', 'Tower_backup'],
    infos: { 'Tower.rvt': mkInfo({ refs: [{ type: 'Revit', path: 'Arch/Site.rvt' }, { type: 'CAD', absolute: '\\\\srv\\Proj\\X-Refs\\a.dwg' }, { type: 'Keynote', absolute: 'C:\\k.txt' }, { type: 'CAD', path: 'missing.dwg' }, { type: 'x' }, { type: 'IFC', path: 'plan.ifc' }, { type: 'CAD', path: 'Cad/x.dxf' }] }), 'Arch/Site.rvt': mkInfo({ refs: [{ type: 'CAD', path: '../X-Refs/a.dwg' }, { type: 'Revit', path: 'Family.rfa' }] }), 'Family.rfa': mkInfo(), 'Blank.rvt': mkInfo() },
  },
  damagedMain: { files: [mk('Tower - 2014.rvt', { health: 'truncated', t: T0 + DAY * 3 }), mk('Tower - 2014.0001.rvt', { t: T0 }), mk('Tower - 2014_KA.rvt', { health: 'bad', t: T0 + DAY * 9 }), mk('Tower - 2014_KA.0003.rvt', { health: 'bad' }), mk('Other.rvt', { health: 'throw' })], infos: { 'Tower - 2014.0001.rvt': mkInfo() } },
  siblings: { files: [mk('Villa.rvt', { health: 'bad' }), mk('Villa.0002.rvt', { t: T0 + DAY * 2 }), mk('Villa_KA.rvt', { t: T0 + DAY * 8, health: 'ok' }), mk('Villa2.rvt', { health: 'truncated' }), mk('V.rvt', { health: 'bad' })], infos: { 'Villa_KA.rvt': mkInfo(), 'Villa.0002.rvt': mkInfo() } },
  allBad: { files: [mk('A.rvt', { health: 'bad' }), mk('B.rvt', { health: 'truncated' }), mk('C.0001.rvt', { health: 'throw' })], infos: {} },
  readFails: { files: [mk('A.rvt', { read: 'truncated' }), mk('B.rvt', { read: 'error' }), mk('B.0001.rvt'), mk('C.rvt')], infos: { 'C.rvt': mkInfo() } },
  central: { files: [mk('Hospital_Central.rvt', { t: T0 + DAY * 20 }), mk('Hospital_Local.rvt', { t: T0 + DAY * 2 }), mk('Mid.rvt', { t: T0 + DAY * 10 }), mk('Ws.rvt', { t: T0 + DAY * 30 })], infos: { 'Hospital_Central.rvt': mkInfo(), 'Hospital_Local.rvt': mkInfo(), 'Mid.rvt': mkInfo(), 'Ws.rvt': mkInfo({ ws: 'Central model' }) } },
  centralOnly: { files: [mk('X_central.rvt'), mk('Y.rvt', { t: 0 })], infos: { 'X_central.rvt': mkInfo(), 'Y.rvt': mkInfo({ ws: 'Workshared Central' }) } },
  backupsOnly: { files: [mk('Q.0001.rvt', { t: T0 + DAY }), mk('Q.0002.rvt', { t: T0 + DAY * 2 }), mk('R.0001.rvt', { t: T0 })], infos: { 'Q.0002.rvt': mkInfo(), 'R.0001.rvt': mkInfo() } },
  backupsAndCentral: { files: [mk('Q.0001.rvt', { t: T0 + DAY }), mk('P_central.rvt')], infos: { 'Q.0001.rvt': mkInfo(), 'P_central.rvt': mkInfo() } },
  starters: { files: [mk('Blank.rvt'), mk('Template.rte'), mk('Project1.rvt'), mk('Project.rvt'), mk('Project12x.rvt'), mk('Untitled.rvt'), mk('default.rvt'), mk('DefaultX.rvt')], infos: Object.fromEntries(['Blank.rvt', 'Template.rte', 'Project1.rvt', 'Project.rvt', 'Project12x.rvt', 'Untitled.rvt', 'default.rvt', 'DefaultX.rvt'].map((k) => [k, mkInfo()])) },
  families: { files: [mk('a.rfa'), mk('b.rft')], infos: { 'a.rfa': mkInfo(), 'b.rft': mkInfo() } },
  empty: { files: [], skipped: [] }, skippedOnly: { files: [], skipped: ['A_backup', 'B_log', 'A_backup'] },
  ties: { files: [mk('A.rvt', { t: T0, size: 10 }), mk('B.rvt', { t: T0, size: 30 }), mk('C.rvt', { t: T0, size: 20 }), mk('D.rvt', { t: 0, size: 99 })], infos: { 'A.rvt': mkInfo(), 'B.rvt': mkInfo(), 'C.rvt': mkInfo(), 'D.rvt': mkInfo() } },
  noTimes: { files: [mk('A.rvt', { t: 0 }), mk('B.rvt', { t: 0 })], infos: { 'A.rvt': mkInfo(), 'B.rvt': mkInfo() } },
  linkChain: { files: [mk('Main.rvt', { t: T0 + DAY * 3 }), mk('Struct.rvt', { t: T0 + DAY * 2 }), mk('MEP.rvt', { t: T0 + DAY }), mk('Sub/x.dwg'), mk('Sub/y.dwg')], infos: { 'Main.rvt': mkInfo({ refs: [{ type: 'Revit', path: 'Struct.rvt' }, { type: 'Revit', path: 'MEP.rvt' }, { type: 'Revit', path: 'Main.rvt' }, { type: 'CAD', path: 'Sub/x.dwg' }] }), 'Struct.rvt': mkInfo({ refs: [{ type: 'Revit', path: 'MEP.rvt' }, { type: 'CAD', path: 'Sub/x.dwg' }, { type: 'CAD', path: 'Sub/y.dwg' }, { type: 'CAD', path: 'gone.dwg' }] }), 'MEP.rvt': mkInfo({ refs: [{ type: 'Keynote', path: 'k.txt' }, { type: 'CAD', absolute: 'Q:/zz/gone.dwg' }, { type: 'CAD', path: 'GONE.dwg' }] }) } },
  linkAll: { files: [mk('Main.rvt'), mk('Other.rvt', { t: T0 + 5 })], infos: { 'Main.rvt': mkInfo({ refs: [{ type: 'Revit', path: 'Other.rvt' }] }), 'Other.rvt': mkInfo({ refs: [{ type: 'Revit', path: 'Main.rvt' }] }) } },
  hkNested: { files: [mk('a/Revit_temp/x.rvt'), mk('a/b/c_backup/d/e.rvt'), mk('a/b/c_backup/f.rvt'), mk('.git/config'), mk('ok/y.rvt')], infos: { 'ok/y.rvt': mkInfo() } },
  sizes: { files: [{ path: 'a.rvt', file: { id: 'a.rvt', size: 5, lastModified: T0, health: 'ok' } }, { path: 'b.txt', file: { size: 7 } }, { path: 'c.txt', file: {} }], infos: { 'a.rvt': mkInfo() } },
  noRefs: { files: [mk('a.rvt')], infos: { 'a.rvt': { basic: {} } } }, nullRef: { files: [mk('a.rvt')], infos: { 'a.rvt': { basic: {}, references: [null] } } },
  refExtra: { files: [mk('a.rvt'), mk('b.dwg')], infos: { 'a.rvt': mkInfo({ refs: [{ type: 'CAD', path: 'b.dwg', extra: { x: 1 }, status: 'old' }] }) } },
  manyBackups: { files: [mk('M.rvt', { health: 'bad' }), ...Array.from({ length: 12 }, (_, i) => mk('M.' + String(i * 7).padStart(4, '0') + '.rvt', { health: i === 11 ? 'ok' : 'bad', t: T0 + i * DAY })), mk('M.9999.rvt', { health: 'truncated' })], infos: { 'M.0077.rvt': mkInfo() } },
};
for (const [name, s] of Object.entries(scen)) {
  run('scanFolder', [name], async () => 0);
}
// scanFolder is async: run it here and put the results in the oracle by hand
import fs from 'node:fs';
const done = [];
for (const [name, s] of Object.entries(scen)) {
  Object.keys(INFOS).forEach((k) => delete INFOS[k]); Object.assign(INFOS, s.infos || {});
  const events = [];
  let out;
  try {
    const r = await F.scanFolder({ name: 'Proj', files: s.files, skipped: s.skipped || [] }, { onProgress: (e) => events.push(e) });
    out = { ok: JSON.parse(JSON.stringify({ ...r, index: { byPath: Object.fromEntries(r.index.byPath), byName: Object.fromEntries(r.index.byName) }, progress: { total: events[0]?.total ?? null, count: events.length, labels: events.map((e) => e.label).sort() } })) };
  } catch (e) { out = { throws: String(e.message) }; }
  done.push({ fn: 'scanFolder', args: [name], out });
}
// the cases of run() were placeholders: replace them by the awaited ones
import { cases } from '../fp22_b2_lib.mjs';
for (const c of cases.filter((x) => x.fn === 'scanFolder')) { const d = done.find((x) => x.args[0] === c.args[0]); c.out = d.out; }
save('fp22_b4_folder_oracle.json', { scen: Object.fromEntries(Object.entries(scen).map(([k, v]) => [k, { files: v.files, skipped: v.skipped || [], infos: v.infos || {} }])), refs, folder1: folder1.map((f) => f.path), gm });
