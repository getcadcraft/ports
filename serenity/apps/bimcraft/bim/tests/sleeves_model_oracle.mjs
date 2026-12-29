// The Node oracle for sleeves-model.js and the sleeve rule / run pieces / crossings of mep/structure.js (BimCraft 0.17.0): addSleeves, removeSleeves,
// readSleeves, followSleeves (through syncCutters) and sleeveRules / sizeByRule / crossingsOf on a house with a pipe and two ducts crossing its walls
// and floor. `addSleeves(rows)` is `op(fn)`: the oracle runs `fn` itself (a copy of the module with `op` as the identity, in the scratch folder), so
// one scenario is one change, as in the Rust test. Each scenario records what each step returned or threw and every line that changed.
//   node tests/sleeves_model_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, ModelWriter, WebIFC, APP } = B;
const scratch = path.resolve(process.argv[3], 'sleeves-app');
// the app folder as links, except sleeves-model.js: a copy whose `op` is the identity
fs.rmSync(scratch, { recursive: true, force: true }); fs.mkdirSync(scratch, { recursive: true });
for (const f of fs.readdirSync(APP)) if (f !== 'sleeves-model.js') fs.symlinkSync(path.join(APP, f), path.join(scratch, f));
fs.writeFileSync(path.join(scratch, 'sleeves-model.js'), fs.readFileSync(path.join(APP, 'sleeves-model.js'), 'utf8').replace("import { op } from './model-ops.js';", 'const op = (fn) => fn;'));
const SL = await import(pathToFileURL(path.join(scratch, 'sleeves-model.js')).href);
const manifoldDir = path.resolve(process.argv[5]);
const M = await (await import(pathToFileURL(path.join(manifoldDir, 'manifold.js')).href)).default();
M.setup();
const { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js');
const loadM = async (text) => { const eng = await IfcModel.create(WebIFC, null, { manifold: M }); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js'), OPS = await imp('model-ops.js'), N = await imp('new-model.js');
const MM = await imp('mep-model.js'), ST = await imp('mep/structure.js'), CM = await imp('cutters-model.js'), U = await imp('ifc-util.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const text = new TextDecoder();
const SEG = (a, b, t) => ({ a, b, ...(t ? { typeKey: t } : {}) });
const src = N.newBuilding({ name: 'Sleeved', levels: N.stackLevels(2, 3000, (i) => 'Level ' + (i + 1)), fileName: 's.ifc', now: new Date('2026-12-13T12:00:00Z') });
let base;
{
  const ed = await loadM(src);
  const w0 = new ModelWriter(WebIFC, ed.api, ed.mid);
  const g = LV.readLevels(w0).map((l) => l.guid);
  const mc = (o) => quiet(() => ed.modelChange(o, { label: 'x', verb: 'x' }));
  mc(OPS.drawWalls({ storey: g[0], segs: [SEG([0, 0], [6000, 0]), SEG([6000, 0], [6000, 4000]), SEG([6000, 4000], [0, 4000]), SEG([0, 4000], [0, 0])], typeKey: 'ext-2x6' }));
  mc(OPS.placeFloor({ storey: g[0], seed: [3000, 2000], mode: 'room', kind: 'wood' }));
  mc(MM.placeRun({ storey: g[0], kind: 'pipe', system: 'cw', mat: 'copper', cls: 'L', size: '1', points: [[1500, -2500, 1500], [1500, 2000, 1500]], slope: 0, guid: 'RUNPIPE00000000000001' }));
  mc(MM.placeRun({ storey: g[0], kind: 'duct', system: 'supply', shape: 'rect', w: 300, h: 200, flow: 0, points: [[3000, 2000, 2000], [8000, 2000, 2000]], guid: 'RUNDUCT00000000000001' }));
  mc(MM.placeRun({ storey: g[0], kind: 'duct', system: 'exhaust', shape: 'round', w: 250, flow: 0, points: [[4500, 1000, 1000], [4500, 1000, -2000]], guid: 'RUNDUCT00000000000002' }));
  base = text.decode(ed.save());
}
const info0 = await (async () => { const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid); return { levels: LV.readLevels(w).map((l) => l.guid), runs: MM.readRuns(w).map((r) => r.guid) }; })();
// every crossing of a run with a wall or floor, as the crossings list gives them (rows for addSleeves)
const rowsFor = (w) => {
  const runs = MM.readRuns(w), cands = CM.candidatesOf(w).filter((c) => c.kind !== 'mass' && !c.curved), rows = [];
  for (const run of runs) {
    let L; try { L = MM.planLayout(runs.filter((r) => r.storey === run.storey).map((r) => ({ ...r }))); } catch (e) { continue; }
    const pieces = ST.runPieces(run, L.runs.get(run.guid), (x) => x), Mx = w.storeyWorld(run.storey);
    for (const c of cands) {
      const tris = [];
      for (const { mesh, m } of CM.meshesOf(w, c.id)) { const P = mesh.pos, at = (i) => [0, 1, 2].map((k) => (m[k] * P[3 * i] + m[4 + k] * P[3 * i + 1] + m[8 + k] * P[3 * i + 2] + m[12 + k]) * w.unitMm); for (let t = 0; t + 2 < mesh.idx.length; t += 3) tris.push([at(mesh.idx[t]), at(mesh.idx[t + 1]), at(mesh.idx[t + 2])]); }
      for (const x of ST.crossingsOf(pieces, tris, (p) => U.apply4(Mx, p[0], p[1], p[2]))) rows.push({ run: run.guid, hostId: c.id, ...x });
    }
  }
  return rows;
};
const rows = await (async () => { const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid); return clean(quiet(() => rowsFor(w))); })();
const roundv = (x) => (typeof x === 'number' ? Math.round(x * 1e9) / 1e9 : Array.isArray(x) ? x.map(roundv) : x && typeof x === 'object' ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, roundv(v)])) : x);
const view = (s) => ({ guid: '<g>', run: s.run, host: s.host, at: s.at, system: s.system, sizeLabel: s.sizeLabel, state: s.state, shape: s.shape, width: s.width, depth: s.depth, diameter: s.diameter, storey: s.storey, openings: s.openings, failed: s.failed });
const run = (w, s) => {
  switch (s.fn) {
    case 'add': { const r = SL.addSleeves(s.rows.map((i) => rows[i]), { drop: s.drop || [] })(w); return { added: r.added, changed: r.changed, dropped: r.dropped, skipped: r.skipped, n: r.ids.length }; }
    case 'remove': { const have = SL.readSleeves(w).map((x) => x.guid); return SL.removeSleeves(have.filter((_, i) => s.which.includes(i)))(w).count; }
    case 'read': return SL.readSleeves(w).map(view);
    case 'sync': return CM.syncCutters(w);
    case 'setRules': { const id = U.ids(w.api, w.mid, 'IFCPROJECT')[0]; w.upsertPset(id, ST.RULES_PSET, [['Rules', 'IFCTEXT', JSON.stringify(ST.sleeveRules(s.rules))]]); return ST.readSleeveRules(w); }
    case 'readRules': return ST.readSleeveRules(w);
    case 'cleanRules': return ST.sleeveRules(s.list);
    case 'sizeRule': return ST.sizeByRule(s.o, s.rules);
    case 'solid': { const r = MM.readRuns(w).find((x) => x.guid === s.run); const sol = SL.sleeveSolid(r, rows[s.row], ST.readSleeveRules(w)); return sol; }
    default: throw new Error('step ' + s.fn);
  }
};
const scenarios = [];
const sc = async (name, steps, from = base, edits = []) => {
  let t = from; for (const e of edits) { if (!t.includes(e.from)) throw new Error('edit does nothing: ' + e.from); t = t.replace(e.from, e.to); }
  const ed = await loadM(t), w = new ModelWriter(WebIFC, ed.api, ed.mid);
  const before = B.snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { result = quiet(() => w.run((w) => { const results = []; for (const s of steps) { try { results.push({ ok: roundv(clean(run(w, s))) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } } return { results }; })); } catch (e) { threw = String(e.message); }
  if (result?.journal) result = { ...result, journal: { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } };
  const after = B.snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/g, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  scenarios.push({ name, from: from === base ? 'base' : 'withSleeves', edits, steps, op: { name, result: roundv(clean(result)), threw, changed, deleted: deleted.sort((a, b) => a - b) } });
  return ed;
};
const ALL = rows.map((_, i) => i);
await sc('pure-rules', [
  { fn: 'cleanRules', list: [{ system: 'pipe:cw', from: '10,5', to: '200', clearance: 40, round: 5 }, { system: 'bogus', from: -1, to: 'x', clearance: 5000 }, null, 7, { system: 'duct:supply', from: 0, to: null }, {}] },
  { fn: 'cleanRules', list: 'no' }, { fn: 'readRules' },
  { fn: 'sizeRule', o: { kind: 'pipe', system: 'cw', insulation: 0, outer: { w: 28, h: 28 } }, rules: [] },
  { fn: 'sizeRule', o: { kind: 'pipe', system: 'cw', insulation: 10, outer: { w: 28, h: 28 } }, rules: [{ system: 'pipe:cw', from: 0, to: 20, clearance: 5, round: 0 }, { system: 'any', from: 0, to: null, clearance: 30, round: 20 }] },
  { fn: 'sizeRule', o: { kind: 'duct', system: 'supply', insulation: 0, outer: { w: 300, h: 200 } }, rules: [{ system: 'duct:supply', from: 0, to: 500, clearance: 12, round: 25 }] },
  { fn: 'setRules', rules: [{ system: 'any', from: 0, to: null, clearance: 50, round: 25 }] }, { fn: 'readRules' }]);
await sc('solids-of-crossings', ALL.map((i) => ({ fn: 'solid', run: rows[i].run, row: i })));
await sc('add-all', [{ fn: 'add', rows: ALL }, { fn: 'read' }, { fn: 'sync' }, { fn: 'read' }]);
await sc('add-first', [{ fn: 'add', rows: [0] }, { fn: 'read' }]);
await sc('add-none', [{ fn: 'add', rows: [] }]);
await sc('add-bad-host', [{ fn: 'add', rows: [] }].concat([]));
await sc('add-twice', [{ fn: 'add', rows: ALL }, { fn: 'add', rows: ALL }, { fn: 'read' }]);
// a model with the sleeves (made in a change of its own, as the oracle's own base)
let withSleeves;
{
  const ed = await loadM(base), w = new ModelWriter(WebIFC, ed.api, ed.mid);
  quiet(() => w.run((x) => { SL.addSleeves(ALL.map((i) => rows[i]))(x); CM.syncCutters(x); return {}; }));
  withSleeves = text.decode(ed.save());
}
const ws = (name, steps, edits = []) => sc(name, steps, withSleeves, edits);
await ws('with-read', [{ fn: 'read' }, { fn: 'sync' }, { fn: 'read' }]);
await ws('with-rules-changed', [{ fn: 'setRules', rules: [{ system: 'any', from: 0, to: null, clearance: 60, round: 25 }] }, { fn: 'sync' }, { fn: 'read' }]);
await ws('with-remove', [{ fn: 'remove', which: [0] }, { fn: 'read' }, { fn: 'sync' }, { fn: 'read' }]);
await ws('with-add-again', [{ fn: 'add', rows: ALL }, { fn: 'read' }]);
await ws('with-drop', [{ fn: 'add', rows: [0], drop: [] }, { fn: 'remove', which: [0, 1, 2, 3] }, { fn: 'read' }]);
const edit = (from, to) => ({ from, to });
// the pipe's definition moved along the wall, then away from it; a sleeve's run or host tag changed to what is not in the file
const probe = await loadM(withSleeves), pw = new ModelWriter(WebIFC, probe.api, probe.mid);
const sleeves = quiet(() => SL.readSleeves(pw));
const PTS = "IFCTEXT('[[1500,-2500,1500],[1500,2000,1500]]')";
await ws('with-run-moved-along', [{ fn: 'sync' }, { fn: 'read' }], [edit(PTS, "IFCTEXT('[[2500,-2500,1500],[2500,2000,1500]]')")]);
await ws('with-run-moved-away', [{ fn: 'sync' }, { fn: 'read' }], [edit(PTS, "IFCTEXT('[[1500,-2500,1500],[1500,-500,1500]]')")]);
await ws('with-run-raised', [{ fn: 'sync' }, { fn: 'read' }], [edit(PTS, "IFCTEXT('[[1500,-2500,1800],[1500,2000,1800]]')")]);
await ws('with-run-gone', [{ fn: 'sync' }, { fn: 'read' }, { fn: 'sync' }], [edit("IFCIDENTIFIER('RUNPIPE00000000000001')", "IFCIDENTIFIER('NOSUCHRUN')")]);
await ws('with-host-gone', [{ fn: 'sync' }, { fn: 'read' }], [edit("IFCIDENTIFIER('" + sleeves[0].host + "')", "IFCIDENTIFIER('NOSUCHHOST')")]);
const file = path.join(out, 'sleeves_model_oracle.json');
fs.writeFileSync(file, JSON.stringify({ base, withSleeves, info: info0, rows: roundv(rows), scenarios }));
console.log('bytes', fs.statSync(file).size, scenarios.length, rows.length);
