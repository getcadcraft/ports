// The Node oracle for the mesh side of cutters-model.js (BimCraft 0.17.0): hostsOf (slab-openings.js), candidatesOf, meshesOf / volumeOf, addCutter,
// changeCutter, removeCutters and syncCutters (openings, keeps, projections, volumes taken off). The base is a house made by the release's own tools
// (four walls, a floor, a ceiling and a pitched roof); each scenario runs its steps as ONE change on a copy and records what each step returned or
// threw and every line that changed. The boolean engine is manifold-3d 3.5.4 (the same engine the Rust side runs).
//   node tests/cutters_sync_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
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
const CM = await imp('cutters-model.js'), SO = await imp('slab-openings.js');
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
  mc(OPS.placeFloor({ storey: g[0], seed: [3000, 2000], mode: 'room', kind: 'wood' }));
  mc(OPS.placeCeiling({ storey: g[0], seed: [3000, 2000], mode: 'room', height: 2700 }));
  mc(OPS.placeRoof({ storey: g[0], seed: [3000, 2000], pitch: 30, overhang: 300, gables: [] }));
  base = text.decode(ed.save());
}
const info = await (async () => { const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid); return { walls: MW.readWalls(w).map((x) => x.guid), levels: LV.readLevels(w).map((l) => l.guid) }; })();
const resolve = (spec, made) => {
  const s = { ...spec };
  if (s.storey !== undefined) s.storey = info.levels[s.storey];
  if (s.targets) s.targets = s.targets.map((t) => (typeof t === 'number' ? info.walls[t] : t));
  return s;
};
const resolveCh = (c) => { const o = { ...c }; if (o.storey !== undefined) o.storey = info.levels[o.storey]; if (o.targets) o.targets = o.targets.map((t) => (typeof t === 'number' ? info.walls[t] : t)); return o; };
const roundv = (x) => (typeof x === 'number' ? Math.round(x * 1e9) / 1e9 : x);
const run = (w, s, made) => {
  switch (s.fn) {
    case 'add': { const r = CM.addCutter(w, resolve(s.spec)); made.push(r.guid); return { ok: 1 }; }
    case 'change': { const r = CM.changeCutter(w, made[s.cutter], resolveCh(s.changes)); return { ok: 1 }; }
    case 'remove': return { n: CM.removeCutters(w, s.cutters.map((i) => made[i])) };
    case 'sync': return CM.syncCutters(w);
    case 'candidates': return CM.candidatesOf(w).map((c) => ({ kind: c.kind, guid: c.guid, own: c.own, curved: !!c.curved }));
    case 'hosts': return SO.hostsOf(w).map((h) => ({ kind: h.kind, guid: h.guid, z0: h.z0, z1: h.z1, thickness: h.thickness, poly: h.poly ?? h.outline?.poly, targets: h.targets.length }));
    case 'volumes': return CM.candidatesOf(w).map((c) => roundv(CM.volumeOf(w, c.id)));
    case 'deduct': return [...CM.cutVolumes(w, CM.candidatesOf(w).map((c) => c.id)).values()].map((v) => ({ cut: roundv(v.cut), add: roundv(v.add), net: roundv(v.net), area: roundv(v.area) }));
    default: throw new Error('step ' + s.fn);
  }
};
const scenarios = [];
const sc = async (name, steps) => {
  const made = [];
  const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid);
  const before = B.snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { result = quiet(() => w.run((w) => { const results = []; for (const s of steps) { try { results.push({ ok: clean(run(w, s, made)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } } return { results }; })); } catch (e) { threw = String(e.message); }
  if (result?.journal) result = { ...result, journal: { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } };
  const after = B.snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  scenarios.push({ name, steps, op: { name, result: clean(result), threw, changed, deleted: deleted.sort((a, b) => a - b) } });
};
const box = (o) => ({ fn: 'add', spec: { shape: 'box', width: 600, depth: 800, height: 3000, storey: 0, origin: [3000, 0, 0], angles: [0, 0, 0], targets: null, ...o } });
const R = [{ fn: 'hosts' }, { fn: 'candidates' }, { fn: 'volumes' }];
await sc('read', R);
await sc('box-wall', [box({}), { fn: 'sync' }, { fn: 'volumes' }, { fn: 'deduct' }]);
await sc('box-wall-targets', [box({ targets: [0] }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('cylinder-wall', [box({ shape: 'cylinder', diameter: 400, height: 1200, origin: [1500, 0, 900], angles: [90, 0, 0] }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('cylinder-floor', [box({ shape: 'cylinder', diameter: 500, height: 600, origin: [2000, 2000, -300], angles: [0, 0, 0] }), { fn: 'sync' }, { fn: 'volumes' }, { fn: 'deduct' }]);
await sc('outline-ceiling', [box({ shape: 'outline', points: [[0, 0], [800, 0], [800, 500], [0, 500]], height: 800, origin: [2000, 1000, 2400] }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('box-roof', [box({ width: 500, depth: 500, height: 2500, origin: [3000, 1500, 3000] }), { fn: 'sync' }, { fn: 'volumes' }, { fn: 'deduct' }]);
await sc('keep-wall', [box({ mode: 'keep', width: 8000, depth: 400, height: 3500, origin: [-1000, -200, -200], targets: [0] }), { fn: 'sync' }, { fn: 'volumes' }, { fn: 'deduct' }]);
await sc('keep-untargeted', [box({ mode: 'keep', width: 8000, depth: 400, height: 3500, origin: [-1000, -200, -200] }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('add-wall', [box({ mode: 'add', width: 800, depth: 300, height: 2000, origin: [2000, -150, 0], targets: [0] }), { fn: 'sync' }, { fn: 'volumes' }, { fn: 'deduct' }]);
await sc('add-roof-refused', [box({ mode: 'add', width: 800, depth: 300, height: 2000, origin: [2000, 1000, 3000] }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('two-cutters', [box({}), box({ origin: [1000, 0, 1000], width: 300, depth: 500, height: 800 }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('sync-twice', [box({}), { fn: 'sync' }, { fn: 'sync' }, { fn: 'deduct' }]);
await sc('change-box', [box({}), { fn: 'sync' }, { fn: 'change', cutter: 0, changes: { width: 1000, origin: [2000, 0, 0] } }, { fn: 'sync' }, { fn: 'deduct' }]);
await sc('change-mode', [box({}), { fn: 'sync' }, { fn: 'change', cutter: 0, changes: { mode: 'add', targets: [0] } }, { fn: 'sync' }, { fn: 'deduct' }]);
await sc('change-bad', [box({}), { fn: 'change', cutter: 0, changes: { width: -5, shape: 'cylinder' } }, { fn: 'change', cutter: 0, changes: { points: [[0, 0]] } }]);
await sc('remove', [box({}), { fn: 'sync' }, { fn: 'remove', cutters: [0] }, { fn: 'sync' }, { fn: 'deduct' }, { fn: 'volumes' }]);
await sc('miss', [box({ origin: [20000, 20000, 0] }), { fn: 'sync' }, { fn: 'deduct' }]);
await sc('bad-spec', [{ fn: 'add', spec: { shape: 'box', width: 0, depth: 10, height: 10, storey: 0 } }, { fn: 'add', spec: { shape: 'box', width: 10, depth: 10, height: 10, storey: 9 } }, { fn: 'add', spec: { shape: 'solid', source: 'nope', storey: 0 } }]);
const file = path.join(out, 'cutters_sync_oracle.json');
fs.writeFileSync(file, JSON.stringify({ base, info, scenarios }));
console.log('bytes', fs.statSync(file).size, scenarios.length);
