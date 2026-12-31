// Oracle for clip_cad.rs clip_copy_hook (clip-cad.js clipCopyHook, CadCraft 0.17.0):
//   node tests/oracle_js/clip_copy_oracle.mjs <0.17.0 app dir> > tests/data/clip_copy_oracle.json
// A drawing with one mask (a circle as the shape, two lines as members) and a lone-member mask; scenarios add copies in one change (whole
// sets, several sets, a lone member, a partial set, a copy in a layout space); Math.random is a fixed sequence so the new mask ids repeat.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
let seed = 12345;
Math.random = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const { Doc } = await imp('doc.js');
const C = await imp('clip-cad.js');
const circle = (cx, cy, r) => ({ type: 'circle', layer: '0', cx, cy, r });
const line = (y) => ({ type: 'line', layer: '0', x1: 0, y1: y, x2: 5, y2: y });
const mk = () => {
  const doc = new Doc();
  doc.load({ layers: [{ name: '0', color: 7 }], entities: [circle(0, 0, 10), circle(50, 0, 5), line(1), line(2), line(3), line(4)] });
  C.makeMask(doc, 1, [3, 4], {});
  C.makeMask(doc, 2, [5], {});
  doc.undoStack.length = 0;
  return doc;
};
const cp = (doc, id, dx = 0) => { const e = { ...doc.get(id) }; delete e.id; if (e.x1 !== undefined) { e.x1 += dx; e.x2 += dx; } if (e.cx !== undefined) e.cx += dx; return e; };
const scenarios = {
  whole_set: (d) => { for (const id of [1, 3, 4]) d.add(cp(d, id, 100)); },
  two_sets: (d) => { for (const k of [1, 2]) for (const id of [1, 3, 4]) d.add(cp(d, id, 100 * k)); },
  lone_member: (d) => { d.add(cp(d, 3, 100)); },
  partial_set: (d) => { d.add(cp(d, 1, 100)); d.add(cp(d, 3, 100)); },
  both_masks: (d) => { for (const id of [1, 3, 4, 2, 5]) d.add(cp(d, id, 100)); },
  member_pairs: (d) => { for (const k of [1, 2, 3]) { d.add(cp(d, 2, 100 * k)); d.add(cp(d, 5, 100 * k)); } },
  member_then_move: (d) => { const a = d.add(cp(d, 2, 100)); const b = d.add(cp(d, 5, 100)); d.update(b.id, { ...d.get(b.id), y1: 9 }); },
  not_a_copy: (d) => { d.add({ type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1 }); },
};
const out = {};
for (const [name, fn] of Object.entries(scenarios)) {
  seed = 12345;
  const doc = mk();
  seed = 12345;
  doc.change('copy', () => fn(doc));
  out[name] = { clips: doc.all().map((e) => [e.id, e.xd?.CADCRAFT_CLIP ?? null]), steps: doc.undoStack.length, ops: doc.undoStack.at(-1)?.ops?.length ?? 0 };
}
console.log(JSON.stringify(out));
