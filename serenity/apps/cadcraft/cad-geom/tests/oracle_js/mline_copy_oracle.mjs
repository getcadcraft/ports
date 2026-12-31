// Oracle for mline_copy.rs (mledit-cmd.js mlineCopyHook, CadCraft 0.17.0):
//   node tests/oracle_js/mline_copy_oracle.mjs <0.17.0 app dir> > tests/data/mline_copy_oracle.json
// A drawing with two multilines (ids ml_a: 2 lines, ml_b: 3 lines, one line of ml_a also in ml_b's corner); scenarios copy, erase, trim and
// move objects in one change. Math.random is a fixed sequence so the new ids repeat; every object's marks and the undo steps are written.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
let seed = 12345;
Math.random = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const { Doc } = await imp('doc.js');
await imp('mledit-cmd.js');
const E = await imp('mline-edit.js');
const line = (y, marks) => E.withMarks({ type: 'line', layer: '0', x1: 0, y1: y, x2: 5, y2: y }, marks);
const mk = () => {
  const doc = new Doc();
  doc.load({ layers: [{ name: '0', color: 7 }], entities: [
    line(1, [{ id: 'ml_a', n: 2 }]), line(2, [{ id: 'ml_a', n: 2 }]),
    line(10, [{ id: 'ml_b', n: 3 }]), line(11, [{ id: 'ml_b', n: 3 }]), line(12, [{ id: 'ml_b', n: 3 }, { id: 'ml_a', n: 2 }]),
    { type: 'line', layer: '0', x1: 0, y1: 50, x2: 5, y2: 50 },
    line(20, [{ id: 'ml_solo', n: 1 }]),
  ] });
  doc.undoStack.length = 0;
  return doc;
};
const cp = (doc, id, dx = 0) => { const e = { ...doc.get(id) }; delete e.id; e.x1 += dx; e.x2 += dx; return e; };
const scenarios = {
  whole_set: (d) => { for (const id of [1, 2]) d.add(cp(d, id, 100)); },
  two_sets: (d) => { for (const k of [1, 2]) for (const id of [1, 2]) d.add(cp(d, id, 100 * k)); },
  other_multiline: (d) => { for (const id of [3, 4, 5]) d.add(cp(d, id, 100)); },
  lone_member: (d) => { d.add(cp(d, 1, 100)); },
  odd_count: (d) => { for (const id of [3, 4]) d.add(cp(d, id, 100)); },
  solo: (d) => { d.add(cp(d, 7, 100)); },
  unmarked: (d) => { d.add(cp(d, 6, 100)); },
  copy_and_erase: (d) => { for (const id of [1, 2]) d.add(cp(d, id, 100)); d.remove(2); },
  copy_and_alter: (d) => { for (const id of [1, 2]) d.add(cp(d, id, 100)); d.update(1, { ...d.get(1), x2: 3 }); },
  copy_then_move: (d) => { const a = d.add(cp(d, 1, 100)); const b = d.add(cp(d, 2, 100)); d.update(b.id, { ...d.get(b.id), y1: 9 }); },
  both: (d) => { for (const id of [1, 2, 3, 4, 5]) d.add(cp(d, id, 100)); },
};
const out = {};
for (const [name, fn] of Object.entries(scenarios)) {
  seed = 12345;
  const doc = mk();
  seed = 12345;
  doc.change('copy', () => fn(doc));
  out[name] = { marks: doc.all().map((e) => [e.id, e.xd?.CADCRAFT_MLINE ?? null]), steps: doc.undoStack.length };
}
console.log(JSON.stringify(out));
