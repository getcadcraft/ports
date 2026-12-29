// Node oracle for tree-mesh.js (BimCraft 0.17.0): treeSpec, treeMesh, treeKey, treePlan, treeOutline.
// Writes <out-dir>/fp20_b2_tree_mesh_oracle.json.
//   node tests/fp20_b2_tree_mesh_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const out = process.argv[2], REL = path.resolve(process.argv[3]);
const T = await import(pathToFileURL(path.join(REL, 'app', 'tree-mesh.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v)));
const specs = [undefined, {}, { height: 12, crown: 6 }, { height: 0.1, crown: 100 }, { height: 100, crown: 0.01 }, { height: '9', crown: '4.5', shape: 'oval' }, { height: null, crown: null }, { height: true, crown: [3] }, { height: 'x', crown: {}, trunkClear: 'y', trunkDia: 'NaN' }, { height: 10, trunkClear: 20 }, { height: 10, trunkClear: -3 }, { height: 10, trunkDia: 0.001 }, { height: 10, trunkDia: 9 }, { shape: 'palm' }, { shape: 'ROUND' }, { shape: 5 }, { leaf: false }, { leaf: 0 }, { leaf: null }, { leaf: undefined }, { leaf: 'false' }, { height: 20, crown: 8, shape: 'cone', trunkClear: 3, trunkDia: 0.4 }, { height: 1.2, crown: 0.9, shape: 'column', leaf: false }, { height: 15, crown: 14, shape: 'umbrella' }, { height: 7, crown: 3, shape: 'weeping', trunkClear: 0 }, { height: 7, crown: 3, shape: 'weeping', trunkClear: 5 }, { height: 0.5, crown: 0.2, trunkClear: 0.45 }, { height: 60, crown: 40, shape: 'weeping' }, { height: 3.333, crown: 2.2222, shape: 'oval', trunkDia: 0.0555 }];
const SHAPES = T.SHAPES;
for (const shape of SHAPES) for (const leaf of [true, false]) for (const [height, crown] of [[8, 5], [4.25, 2.75], [30, 12]]) specs.push({ shape, leaf, height, crown });
const seeds = [1, 0, 7, -5, 2.7, 1e10, -1e10, 4294967296, 2147483647, 123456789012, 0.5];
const rec = { specs: [], meshes: [], keys: [], plans: [], outlines: [], consts: { SHAPES, CROWN_MAX: T.CROWN_MAX, TREE_MAX: T.TREE_MAX } };
let nulls = 0;
for (const o of specs) {
  let r, th = null; try { r = clean(T.treeSpec(o)); } catch (e) { th = String(e.message); }
  rec.specs.push({ o: clean(o) ?? null, undef: o === undefined, result: r ?? null, threw: th });
}
try { T.treeSpec(null); } catch (e) { rec.nullThrows = true; }
const leafSpecs = [...SHAPES.map((shape) => ({ shape, height: 8, crown: 5 })), { height: 0.1, crown: 100 }, { height: 'x', crown: {} }, { height: 10, trunkClear: 20 }, { height: 60, crown: 40, shape: 'weeping' }, { height: 4.25, crown: 2.75, shape: 'cone', trunkDia: 0.05 }, { height: 7, crown: 3, shape: 'weeping', trunkClear: 0 }];
const bareSpecs = [{ leaf: false }, { leaf: false, shape: 'cone', height: 20, crown: 8 }, { leaf: false, shape: 'weeping', height: 7, crown: 3 }, { leaf: false, height: 1.2, crown: 0.9, shape: 'column' }, { leaf: false, shape: 'umbrella', height: 15, crown: 14 }];
for (const o of leafSpecs) { const m = T.treeMesh(o, 1); rec.meshes.push({ o: clean(o), seed: 1, pos: Array.from(m.pos), idx: Array.from(m.idx), trunkTris: m.trunkTris, crownTris: m.crownTris }); }
for (const o of bareSpecs) for (const sd of [1, 0, 7, -5, 2.7, 1e10, 4294967296, 2147483647, 123456789012]) { const m = T.treeMesh(o, sd); rec.meshes.push({ o: clean(o), seed: sd, pos: Array.from(m.pos), idx: Array.from(m.idx), trunkTris: m.trunkTris, crownTris: m.crownTris }); }
for (const o of specs) { if (o && o.leaf === false) continue; }
for (const o of specs) if (o && o.leaf === false && Object.keys(o).length === 1) { const m = T.treeMesh(o, 33); void m; }
for (const o of specs) for (const sd of [1, 0, 7.9, -3, 1e10]) rec.keys.push({ o: clean(o) ?? null, undef: o === undefined, seed: sd, key: T.treeKey(o, sd) });
for (const o of specs.slice(0, 20)) for (const n of [24, 1, 0, 3]) rec.plans.push({ o: clean(o) ?? null, undef: o === undefined, n, result: clean(n === 24 && Math.random() < 0 ? 0 : T.treePlan(o, n)) });
for (const o of specs) rec.outlines.push({ o: clean(o) ?? null, undef: o === undefined, result: clean(T.treeOutline(o)) });
// a seed that is not given: treeMesh(spec) and treeKey(spec) use 1
rec.defaults = { mesh: Array.from(T.treeMesh({ leaf: false }).pos), key: T.treeKey({ leaf: false }), plan: clean(T.treePlan({ crown: 3 })).ring.length };
fs.writeFileSync(path.join(out, 'fp20_b2_tree_mesh_oracle.json'), JSON.stringify(rec));
console.log('bytes', fs.statSync(path.join(out, 'fp20_b2_tree_mesh_oracle.json')).size, 'meshes', rec.meshes.length, 'threw', rec.specs.filter((s) => s.threw).length, rec.nullThrows);
