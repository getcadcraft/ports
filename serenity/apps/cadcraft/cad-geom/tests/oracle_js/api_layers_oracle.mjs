// Oracle for api_layers.rs (addons/api-layers.js, layermove.js, layernames.js; CadCraft 0.17.0):
//   node tests/oracle_js/api_layers_oracle.mjs <0.17.0 app dir> > tests/data/api_layers_oracle.json
// The catalog is a table of "key {var}" templates so a refusal can be compared as its key and variables.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2] || '../../apps-src/cadcraft-0.17.0/app';
const imp = (f) => import(pathToFileURL(path.resolve(APP, f)).href);
const I = await imp('i18n.js');
const keys = ['api.layers.none', 'api.layers.zero', 'api.layers.current', 'api.layers.busy', 'api.layers.locked', 'api.layers.taken', 'api.layers.badname',
  'cmd.rename.zero', 'cmd.layer.none', 'layermove.badname', 'layermove.same', 'layermove.nothing', 'layermove.locked', 'layermove.held', 'layermove.moved', 'layermove.copied'];
const strings = Object.fromEntries(keys.map((k) => [k, k + ' ' + ['layer', 'name', 'n'].map((v) => `${v}={${v}}`).join(' ')]));
strings['layer.new.name'] = 'Layer {n}'; strings['layer.copy.word'] = 'copy'; strings['layer.dup.undo'] = 'dup {name}'; strings['layermove.undo'] = 'mv'; strings['layermove.undo.copy'] = 'cp';
I.init({ locale: 'en', strings });
const { Doc } = await imp('doc.js');
const { makeLayersApi } = await imp('addons/api-layers.js');
const line = (id, layer, y, extra = {}) => ({ id, type: 'line', layer, x1: 0, y1: y, x2: 5, y2: y, ...extra });
const grp = (name) => ({ CADCRAFT_GROUP: [[1000, name], [1070, 1]] });
const base = () => ({
  layers: [{ name: '0', color: 7 }, { name: 'Walls', color: 1, linetype: 'DASHED', lineweight: 50, tr: 40 }, { name: 'Doors', color: '#AABBCC', plot: false }, { name: 'Lockd', color: 3, locked: true },
    { name: 'Off', color: 200, on: false }, { name: 'Empty', color: 0 }, { name: 'Layer 4', color: 5 }],
  entities: [line(1, '0', 0), line(2, 'Walls', 1), line(3, 'Walls', 2), line(4, 'Doors', 3), line(5, 'Lockd', 4), line(6, 'Off', 5), line(7, 'Doors', 6, { xd: grp('G1') }), line(8, '0', 7, { xd: grp('G1') })],
});
const cases = JSON.parse(JSON.stringify([
  [['list']], [['get', 'walls']], [['get', 'nope']], [['get', 5]], [['current']], [['setCurrent', 'doors']], [['setCurrent', 'zzz']], [['setCurrent', 7]],
  [['add', { name: 'New', color: 3, on: true }]], [['add', {}]], [['add', { name: 'walls', color: 9 }]], [['add', { name: 'bad:x' }]], [['add', { name: 5 }]], [['add', { name: 'T', transparency: 33.6, lineweight: 25, linetype: ' HIDDEN ' }]],
  [['add', { name: 'T', color: 300 }]], [['add', { name: 'T', on: 1 }]], [['add', { name: 'T', transparency: 91 }]], [['add', { name: 'T', linetype: ' ' }]], [['add', { name: 'T', color: '#12ab9F' }]], [['add', null]],
  [['set', 'walls', { color: 5 }]], [['set', 'walls', { name: 'Wall2' }]], [['set', 'walls', { name: 'doors' }]], [['set', '0', { name: 'X' }]], [['set', 'walls', { name: 'a/b' }]], [['set', 'walls', {}]],
  [['set', 'walls', { name: 'WALLS' }]], [['set', 'walls', { name: 5 }]], [['set', '0', { on: false }]], [['set', '0', { frozen: true }]], [['set', 'nope', {}]], [['set', 'doors', { transparency: 12, plot: true }]],
  [['setCurrent', 'walls'], ['set', 'walls', { name: 'Wall2' }]],
  [['remove', 'Empty']], [['remove', '0']], [['remove', 'walls']], [['remove', 'walls', { moveTo: 'doors' }]], [['remove', 'walls', { moveTo: 'walls' }]], [['remove', 'walls', { moveTo: 'zzz' }]], [['remove', 'walls', { moveTo: 5 }]],
  [['remove', 'lockd']], [['remove', 'nope']], [['remove', 'Off', { moveTo: '0' }]], [['setCurrent', 'walls'], ['remove', 'walls']],
  [['of', [1, 2, 99]]], [['objects', 'walls']], [['objects', 'WALLS', { space: 'model' }]], [['objects', 'walls', { space: 'Layout9' }]], [['objects', 'nope']],
  [['move', [2, 3], 'doors']], [['move', [2, 2, 99], 'Walls']], [['move', [5], 'doors']], [['move', [5, 2], 'doors']], [['move', [6], '0']], [['move', [1], 'Fresh']], [['move', [1], 'Fresh', { create: true }]], [['move', [1], 'f:x', { create: true }]],
  [['move', [7], 'Walls']], [['move', [7], 'Walls', { groups: true }]], [['move', [1], 'Walls', { groups: false }], ['move', [1], 'walls']],
  [['nextName']], [['duplicate', 'walls']], [['duplicate', 'walls', { objects: false }]], [['duplicate', 'Lockd']], [['duplicate', 'nope']], [['duplicate', 'walls'], ['duplicate', 'Walls copy']],
].map((ops) => ops)));
const cvt = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const out = [];
for (const ops of cases) {
  const doc = new Doc(); doc.load(base());
  const said = [];
  const ctx = { doc, print: (s) => said.push(s) };
  const api = makeLayersApi(ctx, () => {});
  const results = [];
  for (const [fn, ...args] of ops) {
    let r, err = null;
    try { r = api[fn](...args); } catch (e) { err = String(e.message); }
    results.push({ fn, r: cvt(r ?? null), err, said: said.splice(0) });
  }
  const layers = [...doc.layers.values()].map((l) => ({ name: l.name, color: l.color, on: l.on, frozen: l.frozen, locked: l.locked, plot: l.plot, linetype: l.linetype ?? null, lineweight: l.lineweight ?? null, tr: l.tr ?? null }));
  const ents = [...doc.entities.values()].map((e) => [e.id, e.layer ?? null]);
  out.push({ ops, results, layers: cvt(layers), ents, cur: doc.current.layer, undo: doc.undoStack?.length ?? null });
}
console.log(JSON.stringify({ base: base(), out }));
