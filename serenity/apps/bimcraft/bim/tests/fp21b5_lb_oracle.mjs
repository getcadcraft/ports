// Node oracle for load-bearing.js (BimCraft 0.17.0): the tick of walls, slabs, columns and beams, type defaults, the structure set (doors and windows follow their
// wall), the view switch and the two scene filters, on the base model (tests/data/fp21b3_base.ifc) and on a model with doors (tests/data/fp19b1_e_base.ifc).
//   node tests/fp21b5_lb_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder> > tests/data/fp21b5_lb_oracle.json
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const LB = await modWith(B, SCR, 'load-bearing.js', ['readOne', 'hostWallOf'], true);
const U = await B.imp('ifc-util.js');
const CLS = ['IFCWALL', 'IFCWALLSTANDARDCASE', 'IFCSLAB', 'IFCSLABSTANDARDCASE', 'IFCCOLUMN', 'IFCCOLUMNSTANDARDCASE', 'IFCBEAM', 'IFCBEAMSTANDARDCASE'];
const out = { models: [] };
for (const file of ['fp21b3_base.ifc', 'fp19b1_e_base.ifc']) {
  const text = fs.readFileSync(path.join(OUT, file), 'utf8');
  const ed0 = await B.load(text), w0 = new B.ModelWriter(B.WebIFC, ed0.api, ed0.mid);
  const all = CLS.flatMap((c) => U.ids(w0.api, w0.mid, c));
  const guidOf = (w, i) => w.guidOf(all[i]);
  const run = (w, s) => {
    switch (s.fn) {
      case 'read': {
        const set = [...LB.structureSet(w)].sort();
        return { of: all.map((id) => [id, LB.loadBearingOf(w, id)]), set, defaults: [...LB.typeDefaults(w)], values: [...LB.loadBearingValues(w)], differs: LB.loadBearingDiffers(w), word: all.map((id) => LB.loadBearingWord(w, id)),
          keys: [...LB.structureKeys(w, 100000)].map(String).sort(), host: ['IFCDOOR', 'IFCWINDOW', 'IFCOPENINGELEMENT'].flatMap((c) => U.ids(w.api, w.mid, c)).map((id) => [id, LB.hostWallOf(w, id)]) };
      }
      case 'setLB': { const r = LB.setLoadBearing(s.idx.map((i) => guidOf(w, i)), s.value)(w); return { id: r.id, ids: r.ids }; }
      case 'typeDef': { const r = LB.setTypeDefault(s.kind, s.key, s.value)(w); return { id: r.id, ids: r.ids }; }
      case 'mode': { if (s.set) { const r = LB.setStructureMode(s.key, s.set)(w); return { id: r.id }; } return { mode: LB.structureMode(w, s.key) }; }
      case 'typeKeys': return { keys: all.map((id) => [id, LB.loadBearingOf(w, id)?.typeKey ?? null]) };
      default: throw new Error(s.fn);
    }
  };
  const m = { file, all, ops: [] };
  const sc = async (name, steps) => m.ops.push(await scenario(B, name, text, steps, run));
  const first = (await B.runOp('keys', text, (w) => run(w, { fn: 'typeKeys' }))).result;
  const tks = (first.keys || []).map((k) => k[1]);
  const tk = tks.find(Boolean) || 'ext-2x6';
  const kindOf = (id) => { const c = U.ids(w0.api, w0.mid, 'IFCWALL').includes(id) ? 'wall' : 'wall'; return c; };
  void kindOf;
  await sc('read', [{ fn: 'read' }]);
  await sc('set own true', [{ fn: 'setLB', idx: [0], value: true }, { fn: 'read' }]);
  await sc('set own false', [{ fn: 'setLB', idx: [0, 1], value: false }, { fn: 'read' }]);
  await sc('set then null', [{ fn: 'setLB', idx: [0, 1], value: true }, { fn: 'setLB', idx: [0], value: null }, { fn: 'read' }]);
  await sc('set all', [{ fn: 'setLB', idx: all.map((_, i) => i), value: true }, { fn: 'read' }]);
  await sc('type default wall', [{ fn: 'typeDef', kind: 'wall', key: tk, value: true }, { fn: 'read' }, { fn: 'setLB', idx: [0], value: false }, { fn: 'read' }, { fn: 'setLB', idx: [0], value: null }, { fn: 'read' }]);
  await sc('type default false then clear', [{ fn: 'typeDef', kind: 'wall', key: tk, value: false }, { fn: 'read' }, { fn: 'typeDef', kind: 'wall', key: tk, value: null }, { fn: 'read' }]);
  await sc('type default other kinds', [{ fn: 'typeDef', kind: 'column', key: 'Concrete 300 x 500', value: true }, { fn: 'typeDef', kind: 'beam', key: 'x', value: false }, { fn: 'typeDef', kind: 'floor', key: 'y', value: true }, { fn: 'read' }]);
  await sc('type default bad', [{ fn: 'typeDef', kind: 'chair', key: 'x', value: true }]);
  await sc('type default bad key', [{ fn: 'typeDef', kind: 'wall', key: '', value: true }]);
  await sc('modes', [{ fn: 'mode', key: 'plan' }, { fn: 'mode', key: 'plan', set: 'fade' }, { fn: 'mode', key: 'plan' }, { fn: 'mode', key: 'sec1', set: 'hide' }, { fn: 'mode', key: 'sec1' }, { fn: 'mode', key: 'zz' }]);
  await sc('mode bad', [{ fn: 'mode', key: 'plan', set: 'blink' }]);
  await sc('mode no key', [{ fn: 'mode', key: '', set: 'fade' }]);
  out.models.push(m);
}
// the scene filters
const set = new Set(['g1', 'g2', 'k5', '7']);
const scene = { walls: [{ key: 'k1', guid: 'g1', poly: [1], pieces: [2], extra: 1 }, { key: 'k2', guid: 'g9', poly: [3], pieces: [4] }, { key: 7, guid: 'gx' }], through: [{ key: 'k1', guid: 'g1', a: 1 }, { key: 'k3', guid: 'g3', a: 2 }],
  cut: [{ key: 'k1', segs: [1] }, { key: 'k2', segs: [2], z: 1 }, { key: 'k5', segs: [3] }], symbols: [{ key: 's1', guid: 'g9', wall: 'k1', lines: [1] }, { key: 's2', guid: 'g8', lines: [2], arcs: [], dashed: true, poly: [1], box: [1], solid: [1, 2] }, { key: 's3', mark: 'A', lines: [3] },
    { key: 's4', callout: 1 }, { key: 's5', solid: 0 }, { key: 'g2', lines: [] }], below: [1], above: [2], wallEdges: [1] };
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x)));   // undefined fields are not in the JSON, as in the Rust
const mset = new Set(['g1', 'g2', 'k5', '7']);
out.scene = [];
for (const mode of ['off', 'fade', 'hide', 'zz']) out.scene.push({ mode, r: J(LB.applyStructure(scene, mode, mset)) });
out.scene.push({ mode: 'noset', r: J(LB.applyStructure(scene, 'fade', null)) }, { mode: 'nullscene', r: J(LB.applyStructure(null, 'fade', mset)) });
out.scene.push({ mode: 'hide empty', r: J(LB.applyStructure({ walls: [{ key: 'a', guid: 'b' }], wallEdges: [1] }, 'hide', mset)) });
const view = { lines: [[0, 0, 1, 1, 100], [0, 0, 2, 2, 200], [1, 1, 2, 2], [1, 1, 3, 3, null]], cuts: [{ key: 100, loops: [1] }, { key: 200, loops: [2] }, { loops: [3] }], faces: [{ key: 100 }, { key: 300 }, {}], ground: 1 };
const keys = new Set([100, 'g1']);
out.view = [];
for (const mode of ['off', 'fade', 'hide']) out.view.push({ mode, r: J(LB.applyStructureView(view, mode, keys)) });
out.view.push({ mode: 'nokeys', r: J(LB.applyStructureView(view, 'fade', null)) }, { mode: 'nolines', r: J(LB.applyStructureView({ x: 1 }, 'fade', keys)) }, { mode: 'nofaces', r: J(LB.applyStructureView({ lines: [[1, 1, 1, 1, 5]] }, 'fade', keys)) });
out.classify = clean(LB.classifyStructure([{ guid: 'g1' }, { guid: 'zz' }, { guid: 'g2' }], new Set(['g1', 'g2'])));
out.classify2 = clean(LB.classifyStructure([{ guid: 'g1' }], null));
process.stdout.write(JSON.stringify(out));
