// Node oracle for drawing-set.js (0.17.0): sequences of operations on an owner, the owner shown after each.
//   node tests/oracle_js/drawing_set.mjs <partcraft-0.17.0>/app > tests/data/drawing_set_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const D = await imp('drawing-set.js');
const out = { names: [], runs: [], max: D.MAX_DRAWINGS };
for (const s of [undefined, null, '', '  a  b\t\tc ', 'x'.repeat(61), 'x'.repeat(60), '\u00a0 a\u2003b\ufeff', 5, 0, false, true, {}, [], ['a', 'b'], 'a\nb', '\ud83d\ude00'.repeat(31), ' \u2028 ']) out.names.push({ s: jn(s ?? null), undef: s === undefined, r: D.cleanName(s) });
const seqs = [
  [['list']], [['add', 'Second', { id: 2 }], ['list'], ['add', '', { id: 3 }], ['list'], ['add', '   ', { id: 4 }], ['add', '2', { id: 5 }]],
  [['rename', 'New'], ['list'], ['rename', ''], ['rename', '  x  y  ']], [['remove']], [['add', 'B', { id: 2 }], ['open', 0], ['open', 0], ['open', 5], ['open', -1], ['open', 1], ['remove'], ['remove']],
  [['add', 'B', { id: 2 }], ['add', 'C', { id: 3 }], ['open', 1], ['rename', 'Bee'], ['remove'], ['open', 0], ['remove'], ['list']],
  [['add', 'Drawing 2', { id: 2 }], ['add', '', { id: 3 }], ['add', '', { id: 4 }], ['list']], [['open', 0], ['rename', 'A'], ['open', 0]],
  [['fill', 20], ['add', 'x', { id: 99 }], ['list'], ['remove'], ['add', 'x', { id: 98 }]], [['add', 'B', null], ['open', 0], ['open', 1]], [['add', 'B', 0], ['open', 0], ['list']],
];
for (const seq of seqs) for (const start of [{ drawing: { id: 1 } }, {}, { drawing: { id: 1 }, drawingSet: { at: 0, list: [{ name: 'One' }, { name: 'Two', drawing: { id: 2 } }] } }, { drawingSet: { at: 1, list: [{ name: 'One', drawing: { id: 1 } }, { name: 'Two' }] }, drawing: { id: 2 } }]) {
  const owner = JSON.parse(JSON.stringify(start)), steps = [];
  for (const [op, a, b] of seq) {
    let r;
    if (op === 'list') r = D.drawingList(owner, 'Drawing');
    else if (op === 'add') r = D.addDrawing(owner, 'Drawing', a, b);
    else if (op === 'rename') r = D.renameDrawing(owner, 'Drawing', a);
    else if (op === 'remove') r = D.removeDrawing(owner);
    else if (op === 'open') r = D.openDrawing(owner, a);
    else if (op === 'fill') { while ((owner.drawingSet?.list.length || 0) < a) D.addDrawing(owner, 'Drawing', '', { n: 1 }); r = null; }
    steps.push({ op, a: jn(a ?? null), b: jn(b ?? null), r: jn(r), owner: jn(owner), keys: Object.keys(owner), free: D.freeName(owner, 'Base') });
  }
  out.runs.push({ seq: jn(seq), start, steps });
}
console.log(JSON.stringify(out));
