// Node oracle for tray.js (0.17.0): the tables, trayShows, isTraySource, trayProblem, readTray and usesTray. (trayStrings and TRAY_EN are UI words.)
//   node tests/tray_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/tray_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const T = await import(url('tray.js'));
const plain = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : plain(v) }; } catch (e) { return { err: String(e.message) }; } };
const C = (op, f, fn) => cases.push({ op, f: plain(f), out: run(fn) });
const base = { ...T.TRAY_DEFAULTS, trFor: 'f3', type: 'hardware', kind: 'tray' };
const junk = [undefined, null, 0, 1, 2, 12, 13, -1, 0.5, 1.5, 1e9, 1e10, 'x', '', '3', [], {}, true, false, 4294967297, -4294967295, 3.9];
for (const k of [...T.TRAY_NUMBERS, 'trFor', 'trNotch', 'trShow', 'trRim', 'trRimAt', 'op']) for (const v of junk) {
  const f = { ...base, [k]: v };
  C('trayProblem', f, () => T.trayProblem(f));
  C('trayShows', f, () => Object.fromEntries([...T.TRAY_NUMBERS, 'x'].map((n) => [n, T.trayShows(f, n)])));
  C('readTray', f, () => { const out = {}; T.readTray(f, out, (ok) => { if (!ok) throw new Error('need'); }, (v) => typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1e4); return out; });
}
const rims = [{ name: 'f2.top', at: [1, 2, 3] }, { name: '', at: [1, 2, 3] }, { name: 'f2.top' }, { name: 'f2.top', at: [1, 2] }, { name: 'f2.top', at: [1, 2, 1e10] }, { name: 'n'.repeat(200), at: [0, 0, 0] }, { name: 'n'.repeat(201), at: [0, 0, 0] }, { name: 5, at: [0, 0, 0] }, 5, 'x', [], true];
for (const rim of rims) for (const f of [{ ...base, trFor: 'rim', trRim: rim }, { ...base, trFor: 'rim', trRim: rim, trRimAt: [1, 2, 3] }, { ...base, trRim: rim }]) {
  C('trayProblem', f, () => T.trayProblem(f));
  C('readTray', f, () => { const out = {}; T.readTray(f, out, (ok) => { if (!ok) throw new Error('need'); }, (v) => typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1e4); return out; });
}
for (const trFor of ['', 'f3', 'rim', 'x'.repeat(60), 'x'.repeat(61), '😀'.repeat(30), '😀'.repeat(31)]) C('readTray', { ...base, trFor }, () => { const out = {}; T.readTray({ ...base, trFor }, out, (ok) => { if (!ok) throw new Error('need'); }, (v) => typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1e4); return out; });
C('readTray', { type: 'hardware', kind: 'tray' }, () => { const out = {}; T.readTray({}, out, (ok) => { if (!ok) throw new Error('need'); }, (v) => typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1e4); return out; });
for (const g of [undefined, null, 5, {}, { type: 'hardware', kind: 'openbox' }, { type: 'hardware', kind: 'drawerbox' }, { type: 'hardware', kind: 'openbox', op: 'cut' }, { type: 'hardware', kind: 'drawerbox', op: 'add' }, { type: 'hardware', kind: 'tray' }, { type: 'boxlid', mode: 'sizes' }, { type: 'boxlid', mode: 'other' }, { type: 'boxlid' }, { type: 'extrude', kind: 'openbox' }]) C('isTraySource', { g: g === undefined ? '$undefined' : g }, () => T.isTraySource(g));
C('consts', {}, () => ({ TRAY_NOTCHES: T.TRAY_NOTCHES, TRAY_CELLS_MAX: T.TRAY_CELLS_MAX, TRAY_DEFAULTS: T.TRAY_DEFAULTS, TRAY_NUMBERS: T.TRAY_NUMBERS, TRAY_ZERO_OK: T.TRAY_ZERO_OK, TRAY_COUNTS: T.TRAY_COUNTS }));
for (const part of [{ features: [] }, { features: [{ type: 'hardware', kind: 'tray' }] }, { features: [{ type: 'hardware', kind: 'knob' }] }]) C('usesTray', part, () => T.usesTray(part));
console.log(JSON.stringify({ cases }));
