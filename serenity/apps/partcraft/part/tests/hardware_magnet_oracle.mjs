// Node oracle for magnetGeometry / magnetFacts / hardwareProblem (kind magnetpocket) of hardware.js (0.17.0): the round and the
// six-sided pocket, the pocket's own turn plus the step's.
//   node tests/hardware_magnet_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/hardware_magnet_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const H = await import(url('hardware.js'));
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const MARK = (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '\uF8FF' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v);
const K = (op, args, fn) => cases.push({ op, args: JSON.parse(JSON.stringify(args, MARK)), out: run(fn) });
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const base = { kind: 'magnetpocket', wall: 2, gap: 0, magnetD: 6, magnetH: 3, clearance: 0.2, wellD: 0, wellH: 0, cover: 0.6 };
const variants = [{}, { wellD: 2, wellH: 1 }, { wellD: 7, wellH: 1 }, { wellD: 6.2, wellH: 1 }, { wellH: 2 }, { pocketShape: 'hex' }, { pocketShape: 'hex', pocketTurn: 15 }, { pocketShape: 'hex', pocketTurn: 15, angle: 30 }, { pocketShape: 'hex', wellD: 6.5, wellH: 1 }, { pocketShape: 'hex', wellD: 3, wellH: 1.5 }, { pocketShape: 'hex', pocketTurn: NaN }, { pocketShape: 'hex', pocketTurn: Infinity }, { pocketShape: 'round', pocketTurn: 20, angle: 5 }, { pocketShape: 'other', angle: 45 }, { pocketTurn: -360, angle: -10 }, { angle: 'x' }, { pocketTurn: null, angle: null }, { magnetD: 0 }, { magnetH: -1 }, { clearance: -0.1 }, { cover: -1 }, { wellD: -1 }, { pocketShape: 'hex', magnetD: 0 }, { wellD: 1e-12, wellH: 1 }];
variants.forEach((v, i) => {
  const f = { ...base, ...v };
  K('magnetGeometry', { i, f }, () => J(H.magnetGeometry(f)));
  K('magnetFacts', { i, f }, () => J(H.magnetFacts(f)));
  K('problem', { i, f }, () => J(H.hardwareProblem(f)));
});
process.stdout.write(JSON.stringify(cases));
