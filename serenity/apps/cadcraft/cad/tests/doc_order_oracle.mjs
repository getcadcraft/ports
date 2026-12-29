// Oracle for Doc undo of an erase (doc.js 0.17.0 noteRemoval / settleRemovals / placeRestored, ORS.4): the draw order after each step.
//   node doc_order_oracle.mjs <0.17.0 app dir> > data/doc_order_oracle.json
import path from 'node:path';
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const { Doc } = await import(pathToFileURL(path.join(APP, 'doc.js')).href);
const I18n = await import(pathToFileURL(path.join(APP, 'i18n.js')).href);
I18n.init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const line = (i) => ({ type: 'line', layer: '0', x1: i, y1: 0, x2: i, y2: 1 });
const scripts = {
  one: [['add', 6], ['erase', [3]], ['undo'], ['redo'], ['undo']],
  several: [['add', 8], ['erase', [2, 5, 6]], ['undo'], ['erase', [1]], ['erase', [8]], ['undo'], ['undo'], ['redo'], ['redo'], ['undo']],
  last: [['add', 5], ['erase', [5]], ['undo'], ['erase', [4, 5]], ['undo']],
  all: [['add', 4], ['erase', [1, 2, 3, 4]], ['undo'], ['erase', [2]], ['add1'], ['undo'], ['undo']],
  neighbours: [['add', 7], ['erase', [3]], ['erase', [4]], ['undo'], ['undo'], ['erase', [3, 4]], ['undo']],
  squash: [['add', 6], ['mark'], ['erase', [2]], ['erase', [4]], ['squash'], ['undo'], ['redo'], ['undo']],
};
const out = {};
for (const [name, steps] of Object.entries(scripts)) {
  const doc = new Doc(), rec = []; let mk = 0;
  for (const [op, a] of steps) {
    if (op === 'add') doc.change('add', () => { for (let i = 1; i <= a; i++) doc.add(line(i)); });
    else if (op === 'add1') doc.change('add1', () => { doc.add(line(99)); });
    else if (op === 'erase') doc.change('erase', () => { for (const id of a) doc.remove(id); });
    else if (op === 'undo') doc.undo();
    else if (op === 'redo') doc.redo();
    else if (op === 'mark') mk = doc.mark();
    else if (op === 'squash') doc.squash(mk, 'sq');
    rec.push({ op, a: a ?? null, order: [...doc.model.keys()] });
  }
  out[name] = rec;
}
process.stdout.write(JSON.stringify(out));
