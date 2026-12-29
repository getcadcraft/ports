// Node oracle for planting-model.js (BimCraft 0.17.0): placeTree, placePlanting, changePlanting, releasePlanting, removePlantings,
// removeTrees, changeTree, moveTreeIn and the reads (readTrees, readPlantings, plantList, plantListRows, keepOuts, layout, specOfPlant).
// The real ops run on a model (the adoption fixture with four walls added) in sequence; every op's result, thrown key, changed lines and
// deleted lines are recorded. Trees and Plantings made by a layout get random GlobalIds, so later ops name them by their place in
// readTrees / readPlantings; GlobalIds are masked in the record.
//   node tests/fp20_b2_planting_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const out = process.argv[2], B = await boot(process.argv[4]);
const PM = await B.imp('planting-model.js'), MW = await B.imp('model-walls.js'), LV = await B.imp('model-levels.js');
const mask = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'string' && /^[0-9A-Za-z_$]{22}$/.test(v) && /[0-9]/.test(v) ? '<guid>' : v)));
const maskLines = (j) => j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"');
// the building: the fixture plus a closed 12 m x 9 m room of four walls at 20 m, 10 m
const baseText = B.fixtures.adoptFixture();
let building;
{
  const ed = await B.load(baseText), w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
  const st = LV.readLevels(w)[0].id;
  quiet(() => w.run(() => { const P = [[20000, 10000], [32000, 10000], [32000, 19000], [20000, 19000]]; P.forEach((a, i) => MW.addWall(w, { storey: st, a, b: P[(i + 1) % 4], typeKey: 'ext-2x6', guid: 'PlantingOracleWall' + i + 'xxxx' })); }));
  building = new TextDecoder().decode(quiet(() => ed.save()));
}
// fixed sizes (one tree type each) keep the record small; the layouts at the end use the default mix and its varying sizes
const MIXF = [{ key: 'oak', kind: 'tree', share: 2, minWidth: 4000, maxWidth: 4000, height: 7 }, { key: 'box', name: 'Box', kind: 'shrub', share: 1, minWidth: 1200, maxWidth: 1200, height: 1.2 }];
const area = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const SEQS = {
  building: { text: building, ops: [
    { kind: 'placeTree', spec: { x: 5000, y: 5000, spec: { height: 6, crown: 3, shape: 'oval' }, species: 'oak', speciesName: 'Oak', guid: 'FixedTreeGuid000000001' } },
    { kind: 'placeTree', spec: { x: 8000, y: 5000, height: 6, crown: 3, shape: 'oval', kind: 'tree' } },
    { kind: 'placeTree', spec: { x: 9000, y: 6000, z: 150, spec: { height: 1.2, crown: 0.9, leaf: false }, seed: 5, kind: 'shrub', name: 'Hedge bit' } },
    { kind: 'placeTree', spec: { x: 'x', y: 2 } },
    { kind: 'placeTree', spec: { x: 1, y: 'abc' } },
    { kind: 'placeTree', spec: { x: 0, y: 0, spec: { height: 30, crown: 12, shape: 'weeping', trunkDia: 0.5 }, seed: 3.7 } },
    { kind: 'placePlanting', spec: { mode: 'area', points: area(0, 0, 18000, 14000), spacing: 6000, seed: 3, sizeVar: 0, mix: MIXF, guid: 'FixedPlantingGuid00001', name: 'Orchard' }, read: true },
    { kind: 'placePlanting', spec: { mode: 'area', points: area(0, 25000, 15000, 10000), count: 5, regularity: 0.9, sizeVar: 0, mix: MIXF } },
    { kind: 'placePlanting', spec: { mode: 'line', points: [[0, 40000], [20000, 41000], [30000, 40000]], spacing: 4000, offset: 500, sizeVar: 0, mix: [{ key: 'hedge', kind: 'shrub', share: 1, minWidth: 1000, maxWidth: 1000, height: 1.5, name: 'Box' }] }, read: true },
    { kind: 'placePlanting', spec: { mode: 'area', points: [[0, 0], [10, 10]] } },
    { kind: 'placePlanting', spec: { mode: 'line', points: [[0, 0]] } },
    { kind: 'placePlanting', spec: { points: area(0, 0, 5000, 5000), mix: [{ key: 'x', share: 0 }] } },
    { kind: 'placePlanting', spec: { points: area(0, 0, 100, 100), spacing: 5000, margin: 5000 } },
    { kind: 'placePlanting', spec: { points: [[0, 0], ['a', 5], [5, 5]] } },
    { kind: 'placePlanting', spec: { points: area(60000, 0, 8000, 8000), spacing: 4500, sizeVar: 0, mix: [{ key: 'pine', kind: 'tree', share: 3, minWidth: 2000, maxWidth: 2000, shape: 'cone', height: 9 }, { key: 'bare', share: 1, leaf: false, minWidth: 2500, maxWidth: 2500 }], seed: 11, offset: 7 } },
    { kind: 'changePlanting', plantingIndex: 0, ch: { spacing: 5000 } },
    { kind: 'changeTree', treeIndex: 5, ch: { x: 3000, height: 9 } },
    { kind: 'changePlanting', plantingIndex: 0, ch: { spacing: 7000, name: ' Orchard 2 ' }, read: true },
    { kind: 'changePlanting', plantingIndex: 1, ch: { points: area(0, 25000, 20000, 12000), count: 4 } },
    { kind: 'changePlanting', plantingIndex: 2, ch: { mode: 'line', points: [[0, 40000], [30000, 40000]], spacing: 6000 } },
    { kind: 'changePlanting', plantingIndex: 7, ch: {} },
    { kind: 'changePlanting', guid: 'nope', ch: {} },
    { kind: 'changeTree', treeIndex: 0, ch: { x: 6000, y: 6500, z: 0, name: ' Old oak ' } },
    { kind: 'changeTree', treeIndex: 1, ch: { height: 11, crown: 5, shape: 'cone', leaf: false, seed: 4 } },
    { kind: 'changeTree', treeIndex: 1, ch: { seed: 9 } },
    { kind: 'changeTree', treeIndex: 1, ch: { species: 'elm', speciesName: 'Elm', kind: 'shrub' } },
    { kind: 'changeTree', treeIndex: 2, ch: { x: 'bad', leaf: true, trunkDia: 0.3 } },
    { kind: 'changeTree', treeIndex: 6, ch: { height: 15, crown: 8 } },
    { kind: 'changeTree', guid: 'nope', ch: { x: 1 } },
    { kind: 'moveTree', treeIndex: 0, dx: 500, dy: -250 },
    { kind: 'moveTree', treeIndex: 7, dx: 1000, dy: 0 },
    { kind: 'moveTree', guid: 'nope', dx: 1, dy: 1 },
    { kind: 'removeTrees', treeIndexes: [3] },
    { kind: 'removeTrees', treeIndexes: [], guids: ['nope'] },
    { kind: 'releasePlanting', plantingIndex: 1 },
    { kind: 'releasePlanting', guid: 'nope' },
    { kind: 'removePlantings', plantingIndexes: [2] },
    { kind: 'removePlantings', plantingIndexes: [], guids: ['nope'] },
  ] },
  open: { text: baseText, ops: [
    { kind: 'placePlanting', spec: { points: area(0, 0, 20000, 16000), spacing: 8000, seed: 2, sizeVar: 0, mix: MIXF }, read: true },
    { kind: 'placePlanting', spec: { points: [[0, 0], [30000, 0]], mode: 'line', count: 4, sizeVar: 0, mix: MIXF }, read: true },
    { kind: 'changePlanting', plantingIndex: 0, ch: { mix: [{ key: 'a', kind: 'tree', share: 1, minWidth: 5000, maxWidth: 5000 }] }, read: true },
    { kind: 'removeTrees', treeIndexes: [0, 1, 2] },
    { kind: 'removePlantings', plantingIndexes: [0, 1], read: true },
  ] },
};
const rec = { seqs: {}, specOfPlant: [], reads: {} };
const guidOf = async (w, kind, i) => (kind === 'tree' ? PM.readTrees(w) : PM.readPlantings(w))[i]?.guid ?? 'missing';
for (const [name, S] of Object.entries(SEQS)) {
  const ed = await B.load(S.text);
  const list = [];
  // a writer keeps what it read about the property sets: every read below is made by a new one
  const W = () => new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
  for (const op of S.ops) {
    const before = new Map([...B.snap(ed.api, ed.mid)].map(([k, v]) => [k, maskLines(v)])), top = ed.api.GetMaxExpressID(ed.mid);
    let result = null, threw = null;
    const rt = (i) => quiet(() => guidOf(W(), 'tree', i)), rp = (i) => quiet(() => guidOf(W(), 'planting', i));
    try {
      let r;
      switch (op.kind) {
        case 'placeTree': r = quiet(() => PM.placeTree(op.spec)(ed)); break;
        case 'placePlanting': r = quiet(() => PM.placePlanting(op.spec)(ed)); break;
        default: r = null;
      }
      if (op.kind === 'changePlanting') { const g = op.guid ?? await rp(op.plantingIndex); r = quiet(() => PM.changePlanting(g, op.ch)(ed)); }
      if (op.kind === 'changeTree') { const g = op.guid ?? await rt(op.treeIndex); r = quiet(() => PM.changeTree(g, op.ch)(ed)); }
      if (op.kind === 'removeTrees') { const gs = [...(op.treeIndexes || []).map((i) => quiet(() => PM.readTrees(W()))[i]?.guid), ...(op.guids || [])]; r = quiet(() => PM.removeTrees(gs)(ed)); }
      if (op.kind === 'releasePlanting') { const g = op.guid ?? await rp(op.plantingIndex); r = quiet(() => PM.releasePlanting(g)(ed)); }
      if (op.kind === 'removePlantings') { const gs = [...(op.plantingIndexes || []).map((i) => quiet(() => PM.readPlantings(W()))[i]?.guid), ...(op.guids || [])]; r = quiet(() => PM.removePlantings(gs)(ed)); }
      if (op.kind === 'moveTree') { const g = op.guid ?? await rt(op.treeIndex); { const w2 = W(); r = quiet(() => w2.run(() => PM.moveTreeIn(w2, g, op.dx, op.dy))); } }
      result = r;
    } catch (e) { threw = String(e.message); }
    if (result && typeof result === 'object' && result.journal) result = { ...result, journal: { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } };
    const after = new Map([...B.snap(ed.api, ed.mid)].map(([k, v]) => [k, maskLines(v)])), changed = {}, deleted = [];
    for (const [id, j] of after) if (before.get(id) !== j) changed[id] = JSON.parse(j);
    for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
    const entry = { ...op, result: clean(result), threw, changed, deleted: deleted.sort((a, b) => a - b) };
    if (op.read || op === S.ops[S.ops.length - 1]) entry.reads = mask(clean({ trees: quiet(() => PM.readTrees(W())), plantings: quiet(() => PM.readPlantings(W())), list: quiet(() => PM.plantList(W())), rows: PM.plantListRows(quiet(() => PM.plantList(W())), (r) => 'L:' + r.key), keepOuts: quiet(() => PM.keepOuts(W())) }));
    list.push(entry);
  }
  const lay = [];
  for (const r of [{ points: area(0, 0, 18000, 14000), spacing: 5000, seed: 3 }, { mode: 'line', points: [[0, 40000], [20000, 41000]], spacing: 2500, offset: 500 }, { points: area(19000, 9000, 14000, 11000), count: 6, seed: 9, margin: 0 }, { points: [[0, 0], [1, 1]] }, {}]) {
    let o, th = null; try { o = clean(quiet(() => PM.layout(W(), r))); } catch (e) { th = String(e.message); }
    lay.push({ rec: r, result: o, threw: th });
  }
  rec.seqs[name] = { text: S.text, ops: list, layouts: lay };
}
for (const p of [{ kind: 'tree', width: 5.3, height: 7.7 }, { kind: 'shrub', width: 1.05, height: 1.26, shape: 'oval' }, { kind: 'tree', width: 0.01, height: 0.01 }, { kind: 'shrub', width: 0.99999999999, height: 0.2, leaf: false }, { kind: 'tree', width: 3, height: 2, leaf: false, shape: 'palm' }, { kind: 'tree', width: 100, height: 100 }, { kind: 'tree', width: 2.6, height: 5.125, shape: '' }, { kind: 'shrub', width: 0.3, height: 0.3, leaf: true }])
  rec.specOfPlant.push({ p, result: clean(PM.specOfPlant(p)) });
rec.consts = clean({ TREE_PSET: PM.TREE_PSET, PLANTING_PSET: PM.PLANTING_PSET, MIX_DEFAULT: PM.MIX_DEFAULT, PLANTING_DEFAULTS: PM.PLANTING_DEFAULTS, LIMITS: PM.LIMITS });
// one file per run of ops (each stays under about 500 KB), and one with the rest
for (const [name, seq] of Object.entries(rec.seqs)) fs.writeFileSync(path.join(out, `fp20_b2_planting_oracle_${name}.json`), JSON.stringify({ name, ...seq }));
fs.writeFileSync(path.join(out, 'fp20_b2_planting_oracle.json'), JSON.stringify({ specOfPlant: rec.specOfPlant, consts: rec.consts, seqs: Object.keys(rec.seqs) }));
console.log('bytes', ['', '_building', '_open'].map((n) => fs.statSync(path.join(out, `fp20_b2_planting_oracle${n}.json`)).size).join(' '), Object.entries(rec.seqs).map(([k, s]) => k + ':' + s.ops.map((o) => (o.threw ? 'T:' + o.threw : 'ok')).join(',')).join(' | '));
