// The Node oracle for the pens kept in the file (pens.js, BimCraft 0.17.0): penText, readViewPens, readView, readViewHands and the rows the writers make.
//   node tests/fp19f2_j_oracle.mjs <out-file> <bimcraft-0.17.0 release folder> <scratch dir>
// pens.js reads and writes through the ModelWriter: a copy of the unchanged source is written into the scratch dir with its imports made
// absolute, `op`, `ids` and `projectOf` replaced by stubs that hand the function a plain object `w = { project, ps, written }`.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const url = (f) => pathToFileURL(path.join(APP, f)).href;
let src = fs.readFileSync(path.join(APP, 'pens.js'), 'utf8');
src = src.replace("import { op } from './model-ops.js';", 'const op = (fn) => (ed) => fn(ed);').replace("import { ids } from './ifc-util.js';", '')
  .replace("import { normHand } from './hand-lines.js';", `import { normHand } from '${url('hand-lines.js')}';`).replace("from './pen-colors.js'", `from '${url('pen-colors.js')}'`)
  .replace(/^const projectOf = .*$/m, 'const projectOf = (w) => w.project;').replace('const penText', 'export const penText').replace('const readView ', 'export const readView ').replace('export function setHandIn', 'export function setHandIn');
const copy = path.join(path.resolve(process.argv[4]), 'pens-x.mjs');
fs.writeFileSync(copy, src);
const P = await import(pathToFileURL(copy).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const FX = new Map();   // big shared arguments are kept once, under `fixtures`, and named in the cases as { $fx: name }
const add = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args: args.map((a) => (a !== null && typeof a === 'object' && FX.has(a) ? { $fx: FX.get(a) } : a)), out }); };
const mkW = (ps) => ({ project: 7, readPset: () => ps, ps, rows: null, upsertPset(id, name, rows) { this.rows = [id, name, rows]; } });
const G = 'ABCDEFGHIJKLMNOPQRSTUV'; // 22 characters
const K1 = 'plan:' + G, K2 = 'rcp:' + G.toLowerCase(), K3 = 'callout:callout-12', K4 = 'elevation:north', K5 = 'drafting:drafting-3', K6 = 'section:' + G;
const pen = (by, value, o = {}) => ({ id: 'p1', scope: { by, value }, weight: 2, dash: 'solid', color: '', ...o });
const LIST = [pen('category', 'wall'), pen('type', 'T1', { weight: 0, dash: 'dash' }), pen('element', 'abc', { weight: 9, color: '--ink' }), pen('category', 'IfcSlab', { color: '--layer-red', dash: 'dot' }), pen('category', 'bogus'), pen('category', 'door', { weight: 0, dash: 'solid', color: '' }), pen('wrong', 'x'), { id: 5, scope: null }, null, pen('category', 'wall', { weight: 0.1, color: '--nope', dash: 'zig' }), pen('type', 'x'.repeat(100), { weight: 1.5 })];
const txt = (list, hand) => P.penText(list.map((o) => (o && o.scope ? o : o)).filter(Boolean).filter((o) => o.scope), hand);
const HANDS = [undefined, null, { hand: 'ruled', strength: 0 }, { hand: 'sketch', strength: 50 }, { hand: 'sketch', strength: 120 }, { hand: 'pencil', strength: 'x' }, { hand: 'loose', strength: 0.3 }, 'x', 5];
for (const hnd of HANDS) { add('penText', [LIST.slice(0, 4), hnd ?? null], (l, h) => P.penText(l, h ?? undefined)); add('penText', [[], hnd ?? null], (l, h) => P.penText(l, h ?? undefined)); }
const T = (list, hand) => P.penText(list, hand);
const PS = {
  [K1]: T([pen('category', 'wall'), pen('element', 'g1', { color: '--ink' })], { hand: 'sketch', strength: 40 }), [K2]: T([pen('type', 't')]), [K3]: T([], { hand: 'loose', strength: 30 }), [K4]: T([pen('category', 'IfcRoof', { dash: 'dot' })]), [K5]: T([]), [K6]: JSON.stringify({ format: 'other', pens: [pen('category', 'wall')] }),
  'plan:short': T([pen('category', 'wall')]), junk: '{}', [`callout:callout-x`]: T([pen('category', 'wall')]), 'drafting:drafting-9': 'not json', ['section:' + G.toLowerCase() + 'x']: T([pen('category', 'wall')]), 'elevation:west': JSON.stringify({ format: 'cadcraft-viewpens', pens: 'x' }), 'elevation:east': JSON.stringify({ format: 'cadcraft-viewpens', version: 1, pens: Array.from({ length: 503 }, (_, i) => pen('category', 'wall', { id: 'p' + i })) }), 'elevation:south': '', 'callout:callout-5': 0, 'drafting:drafting-1': JSON.stringify({ format: 'cadcraft-viewpens', pens: [], hand: { hand: 'sketch', strength: 20 } }), 'drafting:drafting-2': 'null',
};
FX.set(PS, 'PS');
const PSS = [PS, {}, null, { [K1]: T([pen('category', 'wall')]) }];
for (const ps of PSS) {
  add('readViewPens', [ps], (p) => [...P.readViewPens(mkW(p))]);
  add('readViewHands', [ps], (p) => [...P.readViewHands(mkW(p))]);
  for (const k of [K1, K2, K3, K4, K5, K6, 'plan:short', 'drafting:drafting-1', 'drafting:drafting-2', 'elevation:west', 'nope']) add('readView', [ps, k], (p, key) => P.readView(mkW(p), key));
  for (const k of [K1, K3, K5, 'bad', K4]) for (const list of [[], LIST.slice(0, 3), LIST]) {
    for (const hnd of [null, { hand: 'sketch', strength: 25 }]) {
      add('setViewPens', [ps, k, list], (p, key, l) => { const w = mkW(p); P.setViewPens(key, l)(w); return w.rows; });
      add('setPensIn', [ps, k, list], (p, key, l) => { const w = mkW(p); P.setPensIn(w, key, l); return w.rows; });
      add('setHandIn', [ps, k, hnd], (p, key, h) => { const w = mkW(p); P.setHandIn(w, key, h); return w.rows; });
      add('setViewHand', [ps, k, hnd], (p, key, h) => { const w = mkW(p); P.setViewHand(key, h)(w); return w.rows; });
    }
  }
  for (const [from, to] of [[K1, K2], [K3, K5], [K5, K1], [K4, 'bad'], ['nope', K1], [K1, K1], ['drafting:drafting-1', K2]]) for (const inh of [null, { hand: 'sketch', strength: 10 }]) add('copyViewPensIn', [ps, from, to, inh], (p, f, t, i) => { const w = mkW(p); const n = P.copyViewPensIn(w, f, t, i ?? undefined); return [n, w.rows]; });
}
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_j_oracle.mjs', fixtures: { PS }, cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
