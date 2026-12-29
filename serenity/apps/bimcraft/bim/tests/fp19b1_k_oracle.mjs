// Node oracle for compareTypePacks of type-pack.js (BimCraft 0.17.0); writes data/fp19b1_k_oracle.json.
//   node tests/fp19b1_k_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const T = await import(pathToFileURL(path.join(APP, 'type-pack.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x));
const layer = (mat, t, extra = {}) => ({ mat, t, function: 'structure', core: false, kind: 'material', materialId: mat, ...extra });
const type = (key, name, layers, extra = {}, rextra = {}) => ({ kind: 'wall', ifc: { class: 'IfcWallType', predefined: 'STANDARD' }, recipe: { version: 1, key, name, exterior: 0, layers, ...rextra }, thickness: layers.reduce((s, l) => s + l.t, 0), ...extra });
const mat = (id, extra = {}) => ({ id, name: id, category: 'masonry', defaultThickness: 100, color: '#aaa', ...extra });
const P1 = { format: 'cadcraft-type-pack', version: 1, materials: [mat('brick'), mat('plaster'), mat('wood')], types: [type('wall-a', 'A', [layer('brick', 100), layer('plaster', 20)]), type('wall-b', 'B', [layer('wood', 50)], { classification: { uniclass: { code: 'Ss_25', title: 'Walls' } } }, { lod: 300 })],
  families: [{ key: 'f1', name: 'F1' }], typeValues: [{ kind: 'door', key: 'd', values: [{ name: 'w', expr: '900', unit: 'mm' }] }] };
const same = JSON.parse(JSON.stringify(P1));
const P2 = JSON.parse(JSON.stringify(P1));
P2.types[0].recipe.name = 'A2'; P2.types[0].recipe.exterior = 1; P2.types[0].thickness = 130; P2.types[0].recipe.layers.push(layer('wood', 10, { priority: 2 })); P2.types[0].recipe.layers[0].t = 90; P2.types[0].recipe.layers[1].function = 'finish';
P2.types[1].recipe.lod = 200; P2.types[1].recipe.takeoff = { a: 1 }; P2.types[1].classification = { omniclass: { code: 'x', title: 'y' } };
P2.types.push(type('wall-c', 'C', [layer('brick', 10)])); P2.types.shift();
P2.materials[0].color = '#fff'; P2.materials[0].extra = 1; P2.materials.pop(); P2.materials.push(mat('glass'));
P2.families[0].name = 'F1b'; P2.families.push({ key: 'f2' }); P2.typeValues[0].values[0].expr = '800';
const cases = [[P1, same], [P1, P2], [P2, P1], [{}, {}], [{}, P1], [P1, {}], [{ types: [] }, { types: [], materials: [] }], [{ types: [{ recipe: { key: 'k', name: 'n', layers: [] } }] }, { types: [{ recipe: { key: 'k', name: 'n', layers: [{ t: 1 }] }, thickness: 1 }] }],
  [{ types: [{ recipe: { key: 'k', name: 'n', layers: [{ t: 1, a: undefined, b: null }] } }] }, { types: [{ recipe: { key: 'k', name: 'n', layers: [{ t: 1, b: 2, c: 3 }] } }] }]];
fs.writeFileSync(path.join(OUT, 'fp19b1_k_oracle.json'), JSON.stringify({ cases: cases.map(([a, b]) => ({ a: clean(a), b: clean(b), out: T.compareTypePacks(a, b) })) }));
console.log(cases.map(([a, b]) => T.compareTypePacks(a, b).length).join(' '));
