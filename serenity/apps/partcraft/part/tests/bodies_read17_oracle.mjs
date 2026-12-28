// Node oracle for the file-reading pieces of bodies.js and fill-surfaces.js (0.17.0): the welding number tables and defaults,
// readSurfaceRef, readPanelSteps and readSketchTool. The last two are not exported, so their source is cut out of bodies.js as it is
// and run here with the module's own t, len and num.
//   node tests/bodies_read17_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/bodies_read17_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const B = await import(url('bodies.js'));
const FS = await import(url('fill-surfaces.js'));
const GV = await import(url('geom-vec.js'));
const src = readFileSync(path.join(appDir, 'bodies.js'), 'utf8');
const cut = (start) => { const i = src.indexOf(start); const j = src.indexOf('\n}\n', i); return src.slice(i, j + 3); };
const numLine = src.split('\n').find((l) => l.startsWith('const num = '));
const mod = new Function('t', 'len', `${numLine}\n${cut('function readSketchTool')}\n${cut('function readPanelSteps')}\nreturn { readSketchTool, readPanelSteps };`)(I18N.t, GV.len3);
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const U = '$undefined';
const un = (v) => (v === undefined ? U : v);

const refs = [undefined, null, 5, 'x', [], {}, { surface: 's1' }, { surface: 's1', key: 'abc123', name: 'Skin' }, { surface: '' }, { surface: 5 }, { surface: 's'.repeat(64) }, { surface: 's'.repeat(65) }, { surface: 's1', key: '' }, { surface: 's1', key: 'a-b' }, { surface: 's1', key: 'k'.repeat(40) }, { surface: 's1', key: 'k'.repeat(41) }, { surface: 's1', key: 5 }, { surface: 's1', key: null }, { surface: 's1', name: '' }, { surface: 's1', name: 5 }, { surface: 's1', name: null }, { surface: 's1', name: 'n'.repeat(200) }, { surface: 's1', name: 'n'.repeat(201) }, { surface: 's1', extra: 1 }, { surface: '😀'.repeat(32) }, { surface: '😀'.repeat(33) }];
refs.forEach((r) => C('readSurfaceRef', { r: un(r) }, () => FS.readSurfaceRef(r)));
const st = (o = {}) => ({ n: 1, dir: [1, 0, 0], d: 5, t: null, setback: 0, skip: false, ...o });
const steps = [[], [st()], [st(), st({ n: 2, dir: [0, 1, 0] })], [st(), st()], [st({ n: 0 })], [st({ n: 10000 })], [st({ n: 1.5 })], [st({ n: '1' })], [st({ n: 9999 })], [st({ dir: [1, 0] })], [st({ dir: [1, 0, 0, 0] })], [st({ dir: [0.6, 0.8, 0] })], [st({ dir: [1, 1, 0] })], [st({ dir: [1, 0, NaN] })], [st({ dir: 'x' })], [st({ dir: [1, 0, 1e-7] })], [st({ dir: [1, 0, 1e-5] })],
  [st({ d: null })], [st({ d: undefined })], [st({ d: 'x' })], [st({ d: -3.5 })], [st({ t: 2 })], [st({ t: undefined })], [st({ t: 0 })], [st({ t: 1e-7 })], [st({ t: 2e6 })], [st({ t: 'x' })], [st({ setback: 3 })], [st({ setback: undefined })], [st({ setback: null })], [st({ setback: -1 })], [st({ setback: 2e6 })], [st({ setback: 'x' })],
  [st({ skip: true })], [st({ skip: 1 })], [st({ name: 'Top' })], [st({ name: '' })], [st({ name: 5 })], [st({ name: 'n'.repeat(100) })], [null], [5], ['x'], [[]], [st(), null], [st({ extra: 1 })], [st({ n: 2 }), st({ n: 1 }), st({ n: 3, dir: [0, 0, -1], t: 1.5, setback: 0.5, skip: true, name: 'x' })]];
steps.forEach((v) => C('readPanelSteps', { v }, () => mod.readPanelSteps(v)));
const c = { ids: new Set(['f1', 'f2', 'f3']), types: new Map([['f1', 'sketch'], ['f2', 'extrude'], ['f3', 'sketch']]) };
for (const r of [{ kind: 'sketch', sketch: 'f1' }, { kind: 'sketch', sketch: 'f2' }, { kind: 'sketch', sketch: 'f9' }, { kind: 'sketch' }, { sketch: 'f3' }, { sketch: 5 }, { sketch: 'f1', extra: 1 }]) C('readSketchTool', { r }, () => mod.readSketchTool(r, c));
const pairs = (a) => a.map(([k, key, lo, hi]) => [k, key, lo, hi]);
C('consts', {}, () => ({ WELD_NUMBERS: pairs(B.WELD_NUMBERS), WELD_STITCH_NUMBERS: pairs(B.WELD_STITCH_NUMBERS), WELD_SPOT_NUMBERS: pairs(B.WELD_SPOT_NUMBERS), WELD_SEAM_NUMBERS: pairs(B.WELD_SEAM_NUMBERS), WELD_FLARE_NUMBERS: pairs(B.WELD_FLARE_NUMBERS), WELD_PROJ_NUMBERS: pairs(B.WELD_PROJ_NUMBERS), WELD_PROJ_SHAPES: B.WELD_PROJ_SHAPES, WELD_STUD_NUMBERS: pairs(B.WELD_STUD_NUMBERS), WELD_ALONG_NUMBERS: pairs(B.WELD_ALONG_NUMBERS),
  WELD_MAX_OFF: B.WELD_MAX_OFF, WELD_MAX_PICKS: B.WELD_MAX_PICKS, WELD_MAX_PASSES: B.WELD_MAX_PASSES, FILL_MAX_SURFACES: FS.FILL_MAX_SURFACES, WELD_PLUG_KEYS: B.WELD_PLUG_KEYS,
  WELD_STITCH_DEFAULTS: B.WELD_STITCH_DEFAULTS, WELD_SPOT_DEFAULTS: B.WELD_SPOT_DEFAULTS, WELD_SEAM_DEFAULTS: B.WELD_SEAM_DEFAULTS, WELD_FLARE_DEFAULTS: B.WELD_FLARE_DEFAULTS, WELD_PROJ_DEFAULTS: B.WELD_PROJ_DEFAULTS, WELD_PLUG_DEFAULTS: B.WELD_PLUG_DEFAULTS, WELD_PICK_DEFAULTS: B.WELD_PICK_DEFAULTS, WELD_ALONG_DEFAULTS: B.WELD_ALONG_DEFAULTS }));
for (const shape of ['round', 'ring', 'oval', 'x']) for (const k of ['projInto', 'projDiameter', 'projRing', 'projLength', 'projWidth', 'projTurn']) C('projUses', { shape, k }, () => B.projUses(shape, k));
console.log(JSON.stringify({ cases }));
