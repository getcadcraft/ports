// Oracle for doc.rs Doc::subscribe / poll / unsubscribe (doc.js doc.on, CadCraft 0.17.0):
//   node tests/oracle_js/doc_events_oracle.mjs <0.17.0 app dir> > tests/data/doc_events_oracle.json
// A listener is hung on a drawing and every call of a script writes the kinds it heard ('change', 'layers', 'load', 'space').
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const { Doc } = await import(pathToFileURL(path.join(APP, 'doc.js')).href);
const doc = new Doc();
let heard = [];
const off = doc.on((k) => heard.push(k));
const out = [];
const step = (name, fn) => { heard = []; fn(); out.push({ name, heard: [...heard] }); };
const line = { type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1 };
step('load', () => doc.load({ layers: [{ name: '0', color: 7 }], entities: [{ ...line }] }));
step('add', () => doc.change('ADD', () => { doc.add({ ...line }); }));
step('add_two', () => doc.change('ADD', () => { doc.add({ ...line }); doc.add({ ...line }); }));
step('layer', () => doc.setLayer('A', { color: 3 }));
step('layer_current', () => doc.setLayer('A', {}, { current: true }));
step('undo', () => doc.undo());
step('redo', () => doc.redo());
step('mark_saved', () => doc.markSaved());
step('nested', () => doc.change('OUT', () => { doc.change('IN', () => { doc.add({ ...line }); }); doc.add({ ...line }); }));
step('rollback', () => { try { doc.change('BAD', () => { doc.add({ ...line }); throw new Error('no'); }); } catch { /* refused */ } });
step('empty_change', () => doc.change('NOTHING', () => {}));
off();
step('after_off', () => doc.change('ADD', () => { doc.add({ ...line }); }));
console.log(JSON.stringify(out));
