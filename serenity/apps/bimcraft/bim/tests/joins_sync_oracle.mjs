// The Node oracle for the mesh side of joins-model.js (BimCraft 0.17.0): meet, touchingPairs, addJoins, switchJoins, removeJoins, syncJoins (the openings
// a join cuts into its loser, their keys, the numbers taken off), unsyncJoins, joinOpenings, joinCuts. The base is a house made by the release's own tools
// (four walls and a wood floor drawn out to the walls' outer faces, raised so that it overlaps their feet); each scenario runs its steps as ONE change on a
// copy and records what each step returned or threw and every line that changed. The boolean engine is manifold-3d 3.5.4 (the same the Rust side runs).
//   node tests/joins_sync_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, ModelWriter, WebIFC } = B;
const manifoldDir = path.resolve(process.argv[5]);
const M = await (await import(pathToFileURL(path.join(manifoldDir, 'manifold.js')).href)).default();
M.setup();
const { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js');
const loadM = async (text) => { const eng = await IfcModel.create(WebIFC, null, { manifold: M }); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js'), OPS = await imp('model-ops.js'), N = await imp('new-model.js');
const JM = await imp('joins-model.js'), CM = await imp('cutters-model.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const text = new TextDecoder();
const SEG = (a, b, t) => ({ a, b, ...(t ? { typeKey: t } : {}) });
const src = N.newBuilding({ name: 'Roofed', levels: N.stackLevels(3, 3000, (i) => 'Level ' + (i + 1)), fileName: 'r.ifc', now: new Date('2026-12-13T12:00:00Z') });
let base;
{
  const ed = await loadM(src);
  const w0 = new ModelWriter(WebIFC, ed.api, ed.mid);
  const g = LV.readLevels(w0).map((l) => l.guid);
  const mc = (o) => quiet(() => ed.modelChange(o, { label: 'x', verb: 'x' }));
  mc(OPS.drawWalls({ storey: g[0], segs: [SEG([0, 0], [6000, 0]), SEG([6000, 0], [6000, 4000]), SEG([6000, 4000], [0, 4000]), SEG([0, 4000], [0, 0])], typeKey: 'ext-2x6' }));
  mc(OPS.placeFloor({ storey: g[0], seed: [3000, 2000], mode: 'building', kind: 'wood', offset: 150 }));
  base = text.decode(ed.save());
}
const info = await (async () => { const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid); const E = [...JM.joinElements(w).values()]; return { elements: E.map((e) => ({ guid: e.guid, kind: e.kind })) }; })();
const roundv = (x) => (typeof x === 'number' ? Math.round(x * 1e9) / 1e9 : x);
const G = (i) => info.elements[i].guid;
const pairs = (list) => list.map(([a, b]) => [G(a), G(b)]);
const opens = (w) => JM.joinOpenings(w).map((o) => ({ winner: o.winner, loser: o.loser, volume: roundv(o.volume), area: roundv(o.area), layers: o.layers.map(roundv), key: o.key }));
const run = (w, s) => {
  switch (s.fn) {
    case 'read': return JM.readJoins(w);
    case 'touching': return JM.touchingPairs(w, s.of.map(G));
    case 'meet': { const E = JM.joinElements(w); return JM.meet(w, E.get(G(s.a)), E.get(G(s.b))); }
    case 'add': return JM.addJoins(w, pairs(s.pairs));
    case 'switch': return JM.switchJoins(w, pairs(s.pairs));
    case 'remove': return JM.removeJoins(w, pairs(s.pairs));
    case 'sync': return JM.syncJoins(w);
    case 'unsync': JM.unsyncJoins(w); return { ok: 1 };
    case 'openings': return opens(w);
    case 'cuts': return [...JM.joinCuts(w).values()].map((c) => ({ volume: roundv(c.volume), area: roundv(c.area), layers: c.layers.map(roundv) }));
    case 'cutter': { const r = CM.addCutter(w, { shape: 'box', width: 600, depth: 800, height: 1000, storey: LV.readLevels(w)[0].guid, origin: [3000, 0, 0], angles: [0, 0, 0], targets: null }); CM.syncCutters(w); return { ok: 1 }; }
    default: throw new Error('step ' + s.fn);
  }
};
const scenarios = [];
const sc = async (name, steps) => {
  const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid);
  const before = B.snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { result = quiet(() => w.run((w) => { const results = []; for (const s of steps) { try { results.push({ ok: clean(run(w, s)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } } return { results }; })); } catch (e) { threw = String(e.message); }
  if (result?.journal) result = { ...result, journal: { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } };
  const after = B.snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  scenarios.push({ name, steps, op: { name, result: clean(result), threw, changed, deleted: deleted.sort((a, b) => a - b) } });
};
const F = info.elements.findIndex((e) => e.kind === 'floor'), W0 = info.elements.findIndex((e) => e.kind === 'wall');
const W1 = info.elements.findIndex((e, i) => e.kind === 'wall' && i > W0);
await sc('read', [{ fn: 'read' }, { fn: 'sync' }, { fn: 'openings' }, { fn: 'cuts' }]);
await sc('meet', [{ fn: 'meet', a: W0, b: F }, { fn: 'meet', a: W0, b: W1 }]);
await sc('touching', [{ fn: 'touching', of: [F] }, { fn: 'touching', of: [W0] }]);
await sc('add-refused', [{ fn: 'add', pairs: [[W0, W1]] }]);
await sc('add-sync', [{ fn: 'add', pairs: [[W0, F]] }, { fn: 'read' }, { fn: 'sync' }, { fn: 'openings' }, { fn: 'cuts' }]);
await sc('add-twice', [{ fn: 'add', pairs: [[W0, F]] }, { fn: 'add', pairs: [[F, W0]] }, { fn: 'sync' }, { fn: 'sync' }, { fn: 'openings' }]);
await sc('add-all', [{ fn: 'add', pairs: [[W0, F], [W1, F], [W0 + 2, F], [W0 + 3, F]] }, { fn: 'sync' }, { fn: 'openings' }, { fn: 'cuts' }]);
await sc('switch', [{ fn: 'add', pairs: [[W0, F]] }, { fn: 'sync' }, { fn: 'switch', pairs: [[W0, F]] }, { fn: 'sync' }, { fn: 'openings' }, { fn: 'cuts' }]);
await sc('remove', [{ fn: 'add', pairs: [[W0, F]] }, { fn: 'sync' }, { fn: 'remove', pairs: [[W0, F]] }, { fn: 'sync' }, { fn: 'openings' }, { fn: 'remove', pairs: [[W0, F]] }]);
await sc('unsync-sync', [{ fn: 'add', pairs: [[W0, F], [W1, F]] }, { fn: 'sync' }, { fn: 'unsync' }, { fn: 'sync' }, { fn: 'openings' }]);
await sc('with-cutter', [{ fn: 'add', pairs: [[W0, F]] }, { fn: 'sync' }, { fn: 'cutter' }, { fn: 'unsync' }, { fn: 'sync' }, { fn: 'openings' }]);
const file = path.join(out, 'joins_sync_oracle.json');
fs.writeFileSync(file, JSON.stringify({ base, info, scenarios }));
console.log('bytes', fs.statSync(file).size, scenarios.length);
