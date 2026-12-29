// The Node oracle for solids-model.js (BimCraft 0.17.0): addSolid, changeSolid, moveSolid, removeSolids, readSolids, faceAt, faceAlong,
// measureLimit and syncSolids on a house (four walls, a floor, a ceiling, a pitched roof) made by the release's own tools. Each scenario runs its
// steps as ONE change on a copy and records what each step returned or threw and every line that changed. The boolean engine is manifold-3d.
//   node tests/solids_model_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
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
const SM = await imp('solids-model.js'), PM = await imp('project-materials.js');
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
const ed0 = await loadM(base), w0 = new ModelWriter(WebIFC, ed0.api, ed0.mid);
const info = { walls: MW.readWalls(w0).map((x) => x.guid), levels: LV.readLevels(w0).map((l) => l.guid), materials: PM.readMaterials(w0).map((m) => ({ id: m.id, name: m.name, color: m.color })) };
// faces picked on the house (the same JSON goes to the Rust side)
const wallFace = quiet(() => SM.faceAlong(w0, info.walls[0], [3000, -2000, 1500], [0, 1, 0]));
const wallFaceFar = quiet(() => SM.faceAlong(w0, info.walls[2], [3000, 6000, 1500], [0, -1, 0]));
const at = quiet(() => SM.faceAt(w0, info.walls[0], [3000, 0, 1500]));
info.wallFace = clean(wallFace); info.wallFaceFar = clean(wallFaceFar); info.at = clean(at);
const mat = (i) => info.materials[i]?.id;
const RECT = (w, h) => [[0, 0], [w, 0], [w, h], [0, h]];
const PLAN = { o: [1000, 1000, 0], x: [1, 0, 0], n: [0, 0, 1] };
const ELEV = { o: [1000, -2000, 500], x: [1, 0, 0], n: [0, 1, 0] };
const roundv = (x) => (typeof x === 'number' ? Math.round(x * 1e9) / 1e9 : Array.isArray(x) ? x.map(roundv) : x && typeof x === 'object' ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, roundv(v)])) : x);
const level = (s) => ({ ...s, storey: info.levels[s.storey ?? 0] });
const view = (s) => ({ guid: s.guid, name: s.name, storey: s.storey, level: s.level, frame: s.frame, rec: s.rec, volume: s.volume ?? null, limitState: s.limitState });
const run = (w, s, made) => {
  switch (s.fn) {
    case 'add': { const r = SM.addSolid(w, level(s.spec)); return { id: r.id, guid: r.guid }; }
    case 'change': { const r = SM.changeSolid(w, s.guid, s.ch); return { id: r.id, guid: r.guid }; }
    case 'move': { const r = SM.moveSolid(w, s.guid, s.by); return { id: r.id, guid: r.guid }; }
    case 'remove': return { n: SM.removeSolids(w, s.guids) };
    case 'sync': return SM.syncSolids(w);
    case 'read': return SM.readSolids(w).map(view);
    case 'readQuick': return SM.readSolids(w, { measure: false }).map(view);
    case 'faceAt': return SM.faceAt(w, s.guid, s.p);
    case 'faceAlong': return SM.faceAlong(w, s.guid, s.from, s.dir, s.opts);
    case 'clean': return SM.cleanRecipe(s.spec);
    default: throw new Error('step ' + s.fn);
  }
};
const scenarios = [];
const sc = async (name, steps) => {
  const made = [];
  const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid);
  const before = B.snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { result = quiet(() => w.run((w) => { const results = []; for (const s of steps) { try { results.push({ ok: roundv(clean(run(w, s, made))) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } } return { results }; })); } catch (e) { threw = String(e.message); }
  if (result?.journal) result = { ...result, journal: { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } };
  const after = B.snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  scenarios.push({ name, steps, op: { name, result: roundv(clean(result)), threw, changed, deleted: deleted.sort((a, b) => a - b) } });
};
const G = (n) => 'SOLIDGUID' + String(n).padStart(12, '0') + 'A';
const ext = (n, o = {}) => ({ fn: 'add', spec: { guid: G(n), kind: 'extrude', outline: RECT(800, 600), d1: 1200, d2: 0, taper: 0, category: 'generic', material: '', cut: false, storey: 0, frame: PLAN, ...o } });
const READ = [{ fn: 'read' }, { fn: 'readQuick' }];
await sc('empty', [{ fn: 'sync' }, ...READ]);
await sc('extrude', [ext(1), ...READ]);
await sc('extrude-named-material', [ext(1, { name: '  Plinth  ', material: mat(0), d2: 300 }), ...READ]);
await sc('extrude-arc', [ext(1, { outline: [[0, 0, 0.5], [800, 0], [800, 600], [0, 600]] }), ...READ]);
await sc('extrude-circle', [ext(1, { outline: [[0, 0, 1], [400, 0, 1]], d1: 900 }), ...READ]);
await sc('taper', [ext(1, { taper: 10, d2: 200 }), ...READ]);
await sc('taper-too-big', [ext(1, { taper: 85 }), ext(2, { taper: 60, d1: 5000 }), ext(3, { taper: 30, d1: 5000 })]);
await sc('turn', [{ fn: 'add', spec: { guid: G(1), kind: 'turn', outline: [[200, 0], [500, 0], [500, 900], [200, 900]], axis: [0, 0, 0, 1000], angle: 360, category: 'column', storey: 0, frame: ELEV } }, ...READ]);
await sc('turn-partial', [{ fn: 'add', spec: { guid: G(1), kind: 'turn', outline: [[200, 0], [500, 0], [500, 900], [200, 900]], axis: [0, 0, 0, 1000], angle: 120, category: 'footing', material: mat(1), storey: 1, frame: PLAN } }, ...READ]);
await sc('categories', ['generic', 'furniture', 'column', 'beam', 'member', 'plate', 'footing'].map((c, i) => ext(i + 1, { category: c, frame: { ...PLAN, o: [500 * i, 500, 0] } })).concat(READ));
await sc('bad-specs', [
  ext(1, { outline: [[0, 0], [1, 1]] }), ext(2, { outline: [[0, 0], [100, 100], [100, 0], [0, 100]] }), ext(3, { d1: 0, d2: 0 }), ext(4, { d1: -5 }),
  ext(5, { storey: 9 }), ext(6, { frame: null }), ext(7, { frame: { o: [0, 0, NaN], x: [1, 0, 0], n: [0, 0, 1] } }),
  { fn: 'add', spec: { guid: G(8), kind: 'turn', outline: RECT(100, 100), axis: [0, 0, 0, 0], angle: 360, storey: 0, frame: PLAN } },
  { fn: 'add', spec: { guid: G(9), kind: 'turn', outline: RECT(100, 100), axis: [50, -10, 50, 200], angle: 360, storey: 0, frame: PLAN } },
  { fn: 'add', spec: { guid: G(10), kind: 'turn', outline: RECT(100, 100), axis: [-10, 0, -10, 200], angle: 0, storey: 0, frame: PLAN } },
  ...READ]);
await sc('tilted-frame', [ext(1, { frame: { o: [2000, 2000, 500], x: [1, 1, 0], n: [0, 0.6, 0.8] } }), ...READ]);
await sc('upto-face', [{ fn: 'add', spec: { guid: G(1), kind: 'extrude', outline: RECT(800, 600), d1: 100, d2: 0, taper: 0, limit: { guid: info.walls[0], point: wallFace.point, normal: wallFace.normal, side: 1 }, storey: 0, frame: ELEV } }, ...READ, { fn: 'sync' }, ...READ]);
await sc('upto-face-moved', [{ fn: 'add', spec: { guid: G(1), kind: 'extrude', outline: RECT(800, 600), d1: 100, d2: 0, taper: 0, limit: { guid: info.walls[0], point: wallFace.point, normal: wallFace.normal, side: 1 }, storey: 0, frame: ELEV } }, { fn: 'move', guid: G(1), by: [0, -500, 100] }, { fn: 'sync' }, ...READ]);
await sc('upto-face-behind', [{ fn: 'add', spec: { guid: G(1), kind: 'extrude', outline: RECT(800, 600), d1: 100, d2: 0, taper: 0, limit: { guid: info.walls[0], point: wallFace.point, normal: wallFace.normal, side: 1 }, storey: 0, frame: { ...ELEV, o: [1000, 2000, 500] } } }]);
await sc('upto-face-flat', [{ fn: 'add', spec: { guid: G(1), kind: 'extrude', outline: RECT(800, 600), d1: 100, d2: 0, taper: 0, limit: { guid: info.walls[0], point: wallFace.point, normal: wallFace.normal, side: 1 }, storey: 0, frame: PLAN } }]);
await sc('upto-face-gone', [{ fn: 'add', spec: { guid: G(1), kind: 'extrude', outline: RECT(800, 600), d1: 100, d2: 0, taper: 0, limit: { guid: 'NOSUCHGUID', point: [0, 0, 0], normal: [0, 1, 0], side: 1 }, storey: 0, frame: ELEV } }]);
await sc('upto-face-side-minus', [{ fn: 'add', spec: { guid: G(1), kind: 'extrude', outline: RECT(800, 600), d1: 0, d2: 100, taper: 0, limit: { guid: info.walls[2], point: wallFaceFar.point, normal: wallFaceFar.normal, side: -1 }, storey: 0, frame: { ...ELEV, o: [1000, 6000, 500] } } }, ...READ]);
await sc('face-picks', [
  { fn: 'faceAt', guid: info.walls[0], p: [3000, 0, 1500] }, { fn: 'faceAt', guid: info.walls[0], p: [3000, -100, 1500] }, { fn: 'faceAt', guid: info.walls[0], p: [3000, 0, 100000] }, { fn: 'faceAt', guid: 'nope', p: [0, 0, 0] },
  { fn: 'faceAlong', guid: info.walls[0], from: [3000, -2000, 1500], dir: [0, 1, 0] }, { fn: 'faceAlong', guid: info.walls[0], from: [3000, -2000, 1500], dir: [0, -1, 0] },
  { fn: 'faceAlong', guid: info.walls[0], from: [9000, -2000, 1500], dir: [0, 1, 0] }, { fn: 'faceAlong', guid: info.walls[0], from: [9000, -2000, 1500], dir: [0, 1, 0], opts: { near: false } },
  { fn: 'faceAlong', guid: info.walls[1], from: [-2000, 2000, 1500], dir: [1, 0, 0] }]);
await sc('change-depth', [ext(1), { fn: 'change', guid: G(1), ch: { d1: 2000, d2: 100 } }, { fn: 'change', guid: G(1), ch: { name: 'Renamed', material: mat(2) } }, ...READ]);
await sc('change-category', [ext(1, { material: mat(0) }), { fn: 'change', guid: G(1), ch: { category: 'column' } }, ...READ]);
await sc('change-frame', [ext(1), { fn: 'change', guid: G(1), ch: { frame: { o: [3000, 3000, 1000], x: [0, 1, 0], n: [0, 0, 1] } } }, { fn: 'move', guid: G(1), by: [100, 200, 300] }, ...READ]);
await sc('change-taper-outline', [ext(1), { fn: 'change', guid: G(1), ch: { taper: 5, outline: RECT(1000, 1000) } }, { fn: 'change', guid: G(1), ch: { taper: 95 } }, ...READ]);
await sc('change-limit', [ext(1, { frame: ELEV, d1: 100, limit: { guid: info.walls[0], point: wallFace.point, normal: wallFace.normal, side: 1 } }), { fn: 'change', guid: G(1), ch: { d1: 700 } }, { fn: 'sync' }, ...READ, { fn: 'change', guid: G(1), ch: { limit: { guid: info.walls[0], point: wallFace.point, normal: wallFace.normal, side: 1 } } }, ...READ]);
await sc('change-gone', [{ fn: 'change', guid: 'nope', ch: { d1: 5 } }, { fn: 'move', guid: 'nope', by: [1, 2, 3] }, { fn: 'remove', guids: ['nope'] }]);
await sc('remove', [ext(1), ext(2, { frame: { ...PLAN, o: [3000, 3000, 0] } }), { fn: 'remove', guids: [G(1)] }, ...READ, { fn: 'remove', guids: [G(2), G(1)] }, ...READ]);
await sc('cut-sync', [ext(1, { cut: true, frame: { o: [2000, -300, 500], x: [1, 0, 0], n: [0, 0, 1] }, outline: RECT(800, 600), d1: 1500 }), { fn: 'sync' }, { fn: 'sync' }, ...READ]);
await sc('cut-then-plain', [ext(1, { cut: true }), { fn: 'sync' }, { fn: 'change', guid: G(1), ch: { cut: false } }, { fn: 'sync' }, ...READ]);
await sc('cut-remove', [ext(1, { cut: true }), { fn: 'sync' }, { fn: 'remove', guids: [G(1)] }, { fn: 'sync' }, ...READ]);
await sc('cut-material-ignored', [ext(1, { cut: true, material: mat(0) }), ...READ]);
await sc('clean', [{ fn: 'clean', spec: { kind: 'extrude', outline: RECT(10, 10), d1: 5 } }, { fn: 'clean', spec: { kind: 'x', outline: RECT(10, 10), d1: 5, d2: 5, category: 'nope' } }]);
const file = path.join(out, 'solids_model_oracle.json');
fs.writeFileSync(file, JSON.stringify({ base, info, scenarios }));
console.log('bytes', fs.statSync(file).size, scenarios.length);
