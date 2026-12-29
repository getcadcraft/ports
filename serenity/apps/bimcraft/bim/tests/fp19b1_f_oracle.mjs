// Node oracle for the model half of model-grids.js (BimCraft 0.17.0): placeGrid, changeGridAxis, moveGridAxes, removeGridAxes, changeGrid,
// mergeGridAxesIn, run through the real `op` on data/fp19f4_ops_base.ifc; the grid read back (world and storey plan) after every step.
//   node tests/fp19b1_f_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const s = await session(REL, fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8'));
await s.imp('res-foundation.js');
const G = await s.imp('model-grids.js'), ML = await s.imp('model-levels.js'), OPS = await s.imp('model-ops.js');
let lv; s.writer().run((w) => { lv = ML.readLevels(w)[0]; return null; });
const state = () => {
  const o = {};
  s.writer().run((w) => {
    const gs = G.readGrids(w); o.grids = clean(gs.map(({ id, axes, ...r }) => ({ ...r, axes: axes.map(({ axisId, ...a }) => a) })));
    o.plan = clean(G.toPlan(w, lv.id, gs).map(({ id, axes, ...r }) => ({ ...r, axes: axes.map(({ axisId, ...a }) => a) })));
    return null;
  });
  return o;
};
const steps = [];
const step = (fn, args, make) => { const r = attempt(() => make(...args)(s.ctx)); steps.push({ fn, args: clean(args), ...r, state: state() }); return r; };
const L = G.gridLayout({ origin: [0, 0], u: { count: 4, spacing: [3000, 4000, 3500] }, v: { count: 3, spacing: 5000 } });
step('changeGrid', [{ bubbles: 'start' }], (a) => G.changeGrid(a));
step('removeGridAxes', [['1']], (a) => G.removeGridAxes(a));
step('placeGrid', [{ storey: lv.guid, axes: [{ tag: '1', a: [0, 0], b: [0, 9000] }] }], (a) => G.placeGrid(a));
step('placeGrid', [{ storey: lv.guid, axes: [{ tag: 'A', a: [-1000, 0], b: [12000, 0], fam: 'v' }] }], (a) => G.placeGrid(a));
step('removeGridAxes', [['A', '1']], (a) => G.removeGridAxes(a));
step('placeGrid', [{ storey: lv.guid, axes: L.map(({ tag, a, b, fam }) => ({ tag, a, b, fam })) }], (a) => G.placeGrid(a));
step('placeGrid', [{ storey: lv.guid, axes: [{ a: [0, 0], b: [5, 5] }] }], (a) => G.placeGrid(a));
step('placeGrid', [{ axes: [{ tag: '1', a: [20000, 0], b: [20000, 9000] }, { a: [0, 20000], b: [9000, 20000] }, { tag: ' Z ', a: [0, 0], b: [100, 100] }] }], (a) => G.placeGrid(a));
step('changeGrid', [{ bubbles: 'none', dims: true, jog: false }], (a) => G.changeGrid(a));
step('changeGrid', [{ bubbles: 'weird' }], (a) => G.changeGrid(a));
step('changeGrid', [{ jog: true }], (a) => G.changeGrid(a));
step('changeGridAxis', ['2', { tag: ' 7 ' }], (t, c) => G.changeGridAxis(t, c));
step('changeGridAxis', ['3', { tag: '1' }], (t, c) => G.changeGridAxis(t, c));
step('changeGridAxis', ['3', { tag: '  ' }], (t, c) => G.changeGridAxis(t, c));
step('changeGridAxis', ['3', { a: [3000, -500], b: [3000, 9500], storey: lv.guid }], (t, c) => G.changeGridAxis(t, c));
step('changeGridAxis', ['3', { a: [3000, -500], b: [3000, -499] }], (t, c) => G.changeGridAxis(t, c));
step('changeGridAxis', ['nope', {}], (t, c) => G.changeGridAxis(t, c));
step('moveGridAxes', [[{ tag: 'B', d: [0, 250] }, { tag: '7', d: [-100, 0] }], { storey: lv.guid }], (m, o) => G.moveGridAxes(m, o));
step('moveGridAxes', [[{ tag: 'B', d: [0, 1000] }], { storey: lv.guid, copy: true }], (m, o) => G.moveGridAxes(m, o));
step('moveGridAxes', [[{ tag: '7', d: [500, 0] }], { copy: true }], (m, o) => G.moveGridAxes(m, o));
step('moveGridAxes', [[{ tag: 'zzz', d: [1, 1] }], {}], (m, o) => G.moveGridAxes(m, o));
step('removeGridAxes', [['B', 'nope']], (a) => G.removeGridAxes(a));
s.writer().run((w) => { return null; });
const merged = OPS.op((w) => { const made = G.mergeGridAxesIn(w, lv.id, { remove: ['C'], add: [{ a: [0, 0], b: [0, 5000] }, { tag: '1', a: [1, 1], b: [1, 3000] }, { a: [5, 5], b: [6, 6] }] }); return { id: null, ids: [], made }; })(s.ctx);
steps.push({ fn: 'mergeGridAxesIn', args: [{ remove: ['C'], add: [{ a: [0, 0], b: [0, 5000] }, { tag: '1', a: [1, 1], b: [1, 3000] }, { a: [5, 5], b: [6, 6] }] }], out: clean({ made: merged.made }), state: state() });
step('removeGridAxes', [['1', '2', '4', '5', '6', '7', '8', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'Z', 'B1', '9', '10', '11', '12']], (a) => G.removeGridAxes(a));
let all; s.writer().run((w) => { all = G.readGrids(w).flatMap((g) => g.axes.map((x) => x.tag)); return null; });
step('removeGridAxes', [all], (a) => G.removeGridAxes(a));
step('removeGridAxes', [['x']], (a) => G.removeGridAxes(a));
step('changeGrid', [{ bubbles: 'both' }], (a) => G.changeGrid(a));
fs.writeFileSync(path.join(OUT, 'fp19b1_f_oracle.json'), JSON.stringify({ steps }));
console.log('steps', steps.length, steps.map((x, i) => i + ':' + (x.throws || 'ok')).join(' '));
