// The Node oracle for the model-free rules of `drawing-dims.js` (0.17.0) listed in tests/drawing_dims_oracle.rs. The functions drawing-dims.js does
// not export are reached through a copy of the module with one extra export line (in a temporary folder that links the other files of the app).
// Run from the crate directory:
//   node tests/drawing_dims_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_dims_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const appDir = path.resolve(process.argv[2] || '.');
const tmp = mkdtempSync(path.join(tmpdir(), 'dd-'));
for (const f of readdirSync(appDir)) if (f !== 'drawing-dims.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'drawing-dims.js'), readFileSync(path.join(appDir, 'drawing-dims.js'), 'utf8') + '\nexport const __hook = { signed, tolNum, textSize, placeText, placeLevel, vertexOf, footOn, inPlane, extrudeSpan };\n');
const D = await import(pathToFileURL(path.join(tmp, 'drawing-dims.js')).href);
const H = D.__hook;

const cases = [];
const clone = (x) => (x === undefined ? undefined : JSON.parse(JSON.stringify(x)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args: clone(args), out: run(fn) });
const nan = (x) => (typeof x === 'number' && !Number.isFinite(x) ? null : x);

// ---- figures
for (const v of [0, 1, -1, 5e-7, -5e-7, 4.9e-7, 0.1, 12.345, -12.345, 12.3449, 100, 1e-3, 0.005, 2.675, 1.005, 1234567.891, 0.00004999, -0.00005, 7]) {
  for (const dec of [undefined, 0, 1, 2, 3, 4, -1]) C('signed', { v, dec: dec === undefined ? null : dec }, () => D.__hook.signed(v, dec));
  C('tolNum', { v }, () => H.tolNum(v));
  C('fmtNum', { v, dec: null }, () => D.fmtNum(v));
  for (const dec of [0, 1, 2, 4]) C('fmtNum', { v, dec }, () => D.fmtNum(v, dec));
}
for (const s of ['', ' ', 'abc', 'Ø12.5 ±0.1', 'WWWW', 'iiii', '1234567890', '°×', '日本']) for (const size of [3.5, 2.5, 1, 0]) C('textWidth', { s, size }, () => D.textWidth(s, size));

// ---- dimensions as the drawing holds them
const ms = [{}, { basic: true }, { basic: true, paren: true }, { basic: 1 }, { basic: false }, { paren: true }];
const gs = [undefined, null, {}, { driven: true }, { mode: 'callout' }, { mode: 'x' }, { driven: false, mode: 'value' }];
for (const m of ms) for (const g of gs) C('isBasic', { m, g: g === undefined ? { $none: 1 } : g }, () => D.isBasic(m, g));
const tols = [{ kind: 'sym', v: 0.1 }, { kind: 'dev', plus: 0.2, minus: -0.1 }, { kind: 'fit', code: 'H7' }];
for (const m of [{ tol: tols[0] }, { type: 'model' }, { type: 'model', noTol: true }, { type: 'model', tol: tols[1] }, { type: 'h' }, {}, { tol: null, type: 'model' }]) for (const g of [undefined, null, {}, { tol: tols[2] }, { tol: null }]) C('tolOfDim', { m, g: g === undefined ? { $none: 1 } : g }, () => D.tolOfDim(m, g));
for (const x of [{ main: '12.5', upper: null, lower: null }, { main: '', upper: '+0.1', lower: '-0.1' }, { main: '12.5', upper: '+0.1', lower: '-0.1' }, { main: 'a\nb\nc', upper: null }, { main: '', upper: null }, { main: '(12)\nx', upper: null, lower: null }]) C('textLine', { x }, () => D.textLine(x));

// ---- boxed figures and their frames
const boxes = [{ before: '', figure: '12.5', after: '' }, { before: '4 X', figure: '12.5', after: '' }, { before: '', figure: '12.5', after: '(?) mm' }, { before: '4 X', figure: 'Ø8', after: '[0.315]' }, { before: '', figure: '', after: '' }];
for (const box of boxes) for (const size of [3.5, 2.5, 5, 1.2]) C('boxedRow', { box, size }, () => D.boxedRow(box, size));
for (const q of [{ x: 10, y: 20, w: 5, h: 3 }]) for (const rot of [undefined, 0, 30, 90, -45, 180, 270.5]) for (const x of [0, 10]) C('frameCorners', { q: { x, y: 5, rot: rot === undefined ? { $none: 1 } : rot, frame: q } }, () => D.frameCorners({ x, y: 5, ...(rot === undefined ? {} : { rot }), frame: q }));
C('frameSegs', { texts: [] }, () => D.frameSegs([]));
{ const texts = [{ x: 1, y: 2, text: 'a' }, { x: 1, y: 2, rot: 45, frame: { x: -1, y: -1, w: 4, h: 3 } }, { x: 0, y: 0, frame: { x: 0, y: 0, w: 1, h: 1 } }, { x: 3, y: 3, rot: 90, frame: { x: -0.5, y: -0.5, w: 2, h: 1 } }]; C('frameSegs', { texts }, () => D.frameSegs(texts)); }

// ---- text sizes and places
const words = [{ main: '12.5', upper: null, lower: null }, { main: '', upper: null, lower: null }, { main: '12.5', upper: '+0.1', lower: '-0.05' }, { main: '', upper: '+0.1', lower: '-0.0525' }, { main: 'Ø8 THRU\n4 X', upper: null, lower: null }, { main: 'a\nb\nc', upper: null, lower: null },
  { main: '12.5', upper: null, lower: null, box: boxes[0] }, { main: '4 X 12.5 (?)', upper: null, lower: null, box: boxes[1] }, { main: '', upper: null, lower: null, box: boxes[4] }, { main: '12.5 ±0.1', upper: null, lower: null }];
for (const x of words) for (const k of [1, 0.5, 2, 1.43, 0]) {
  C('textSize', { x, k }, () => H.textSize(x, k));
  for (const [p, rot] of [[[0, 0], 0], [[10, -5], 30], [[3, 4], 90], [[0, 0], -45], [[100, 50], 180]]) C('placeText', { x, p, rot, k }, () => H.placeText(x, p, rot, k));
  C('placeLevel', { x, c: [12, 7], k }, () => H.placeLevel(x, [12, 7], k));
}
for (const [a, b, bx] of [[[0, 0], [10, 0], [2, -1, 6, 1]], [[0, 0], [10, 0], [-1, -1, 11, 1]], [[0, 0], [10, 0], [2, 1, 6, 3]], [[0, 0], [10, 10], [2, 2, 8, 8]], [[0, 0], [10, 10], [4, 0, 6, 10]], [[0, 5], [10, 5], [0, 0, 10, 10]], [[0, 0], [0, 0], [-1, -1, 1, 1]], [[0, 0], [0, 10], [-1, 3, 1, 4]], [[0, 0], [0, 10], [1, 3, 2, 4]], [[10, 0], [0, 0], [2, -1, 6, 1]], [[0, 0], [10, 0], [5, -1, 5, 1]], [[0, 0], [10, 0], [9.9999999999, -1, 20, 1]], [[0, 0], [1e-10, 0], [-1, -1, 1, 1]]]) C('outsideBox', { a, b, box: bx }, () => D.outsideBox(a, b, bx));

// ---- angles
const lineSets = [[[[0, 0], [10, 0]], [[0, 0], [0, 10]]], [[[0, 0], [10, 0]], [[0, 0], [10, 10]]], [[[0, 0], [10, 0]], [[0, 5], [10, 5]]], [[[0, 0], [10, 0]], [[3, 4], [8, -1]]], [[[1, 1], [2, 1]], [[5, 5], [5, 6]]], [[[0, 0], [0, 0]], [[0, 0], [1, 1]]], [[[0, 0], [1, 0]], [[0, 0], [-1, 0]]], [[[0, 0], [10, 0]], [[0, 0], [-5, 5]]]];
for (const lines of lineSets) {
  C('vertexOf', { lines }, () => H.vertexOf(lines));
  for (const at of [[5, 5], [-5, 5], [-5, -5], [5, -5], [0, 0], [20, 1]]) C('angleOf', { lines, at }, () => D.angleOf(lines, at));
  for (const off of [[5, 5], [-5, 5], [-5, -5], [5, -5], [0, 0], [3, 0], [0.00003, 0.00004]]) C('flipAngle', { off, lines }, () => D.flipAngle({ off }, { lines }));
}
for (const [p, line] of [[[5, 3], [[0, 0], [10, 0]]], [[5, 3], [[0, 0], [0, 10]]], [[2, 2], [[0, 0], [1, 1]]], [[1, 1], [[3, 3], [3, 3]]], [[0, 7], [[1, 1], [4, 5]]]]) C('footOn', { p, line }, () => H.footOn(p, line));
for (const [dir, d] of [[[0, 0, 1], [1, 0, 0]], [[0, 0, 1], [0, 0, 1]], [[0, 0, 1], [1, 0, 1e-7]], [[0, 0, 1], [1, 0, 1e-5]], [[0, 0, 1], [0, 0, 3]], [[0, 1, 0], [0, 2, 0]], [[1, 0, 0], [0, 0, 0]], [null, [1, 0, 0]], [[0, 0, 1], [0, 0, 1 - 1e-7]], [[0, 0, 1], [1e-4, 0, 1]]]) {
  C('inPlane', { dir, d }, () => H.inPlane({ basis: dir ? { dir } : null }, d));
  C('facesPlane', { dir, d }, () => D.facesPlane({ basis: dir ? { dir } : null }, d));
}
for (const f of [{ depth: 10 }, { depth: 10, reverse: true }, { depth: 10, op: 'cut' }, { depth: 10, op: 'cut', reverse: true }, { depth: 10, end: 'mid' }, { depth: 10, end: 'blind' }, { depth: 10, end: 'through' }, { depth: 10, end: 'up' }, { depth: 7, end: 'mid', op: 'cut' }, {}, { depth: 5, end: undefined }, { depth: 5, end: null }]) C('extrudeSpan', { f }, () => { const r = H.extrudeSpan(f); return r && r.map(nan); });

process.stdout.write(JSON.stringify({ cases }));
