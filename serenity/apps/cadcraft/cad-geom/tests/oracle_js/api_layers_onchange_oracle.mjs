// Oracle for api_layers.rs LayersWatcher (addons/api-layers.js onChange, CadCraft 0.17.0):
//   node tests/oracle_js/api_layers_onchange_oracle.mjs <0.17.0 app dir> > tests/data/api_layers_onchange_oracle.json
// A listener is added with api.layers.onChange and every step of a script writes what it was called with.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2] || '../../apps-src/cadcraft-0.17.0/app';
const imp = (f) => import(pathToFileURL(path.resolve(APP, f)).href);
const I = await imp('i18n.js');
I.init({ locale: 'en', strings: {} });
const { Doc } = await imp('doc.js');
const { makeLayersApi } = await imp('addons/api-layers.js');
const line = (id, layer, y) => ({ id, type: 'line', layer, x1: 0, y1: y, x2: 5, y2: y });
const doc = new Doc();
doc.load({ layers: [{ name: '0', color: 7 }, { name: 'Walls', color: 1 }, { name: 'Doors', color: 3 }], entities: [line(1, '0', 0), line(2, 'Walls', 1), line(3, 'Doors', 2)] });
const tracked = [];
const api = makeLayersApi({ doc, print: () => {} }, (off) => tracked.push(off));
let calls = [];
const off = api.onChange((k, all) => calls.push([k, all]));
const out = [];
const step = (name, fn) => { calls = []; fn(); out.push({ name, calls: calls.map((c) => c) }); };
const ent = (layer, y) => ({ type: 'line', layer, x1: 0, y1: y, x2: 5, y2: y });
step('color', () => doc.setLayer('Walls', { color: 5 }));
step('current', () => doc.setLayer('Doors', {}, { current: true }));
step('add_object', () => doc.change('ADD', () => { doc.add(ent('Doors', 9)); }));
step('undo', () => doc.undo());
step('move_object', () => doc.change('MOVE', () => { doc.update(2, { ...doc.get(2), layer: 'Doors' }); }));
step('geometry_only', () => doc.change('GEO', () => { doc.update(2, { ...doc.get(2), x2: 7 }); }));
step('add_and_remove', () => doc.change('NOP', () => { const e = doc.add(ent('Doors', 9)); doc.remove(e.id); }));
step('layer_and_object', () => doc.change('BOTH', () => { doc.add(ent('Walls', 4)); doc.setLayer('Walls', { on: false }); }));
step('api_add_layer', () => api.add({ name: 'New', color: 4 }));
step('load', () => doc.load({ layers: [{ name: '0', color: 7 }], entities: [line(1, '0', 0)] }));
step('after_load', () => doc.change('ADD', () => { doc.add(ent('0', 5)); }));
off();
step('after_off', () => doc.change('ADD', () => { doc.add(ent('0', 6)); }));
console.log(JSON.stringify(out));
