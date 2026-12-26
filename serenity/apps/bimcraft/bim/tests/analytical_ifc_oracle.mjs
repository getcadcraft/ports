// The Node oracle for analytical-ifc.js (BimCraft 0.16.0): writes the analytical model into the wall-adopt fixture (in
// millimetres and in metres + kilonewtons), removes it, reads it back, reads edited and foreign-looking copies of the
// written file, and writes tests/data/analytical_ifc_oracle.json. Run from anywhere:
//   node tests/analytical_ifc_oracle.mjs <out-dir> <bimcraft-0.16.0 release folder>
// (the release's own wall-adopt fixture is the starting file; its tests/tools/frame model comes from cleanFrame)
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const APP = path.join(REL, 'app');
const { adoptFixture, GUID } = await import(pathToFileURL(path.join(REL, 'tests/tools/bimcraft-test/wall-adopt-fixture.mjs')).href);
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const quiet = (fn) => { const l = console.log, w = console.warn, e = console.error; console.log = console.warn = console.error = () => {}; try { return fn(); } finally { console.log = l; console.warn = w; console.error = e; } };
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const WebIFC = await imp('ifc/api.js');
const { IfcModel } = await imp('ifc-model.js');
const { IfcEditor } = await imp('ifc-edit.js');
const { ModelWriter } = await imp('model-write.js');
const AI = await imp('analytical-ifc.js');
const { cleanFrame } = await imp('frame/frame-model.js');
const out = process.argv[2];
fs.mkdirSync(out, { recursive: true });
const load = async (text) => { const eng = await IfcModel.create(WebIFC, null); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const R = (from, to) => ({ op: 'replace', from, to }), D = (contains) => ({ op: 'drop', contains });
const apply = (text, edits) => edits.reduce((t, e) => {
  if (e.op === 'drop') return t.split('\n').filter((l) => !l.includes(e.contains)).join('\n');
  if (!t.includes(e.from)) throw new Error('mutation did nothing: ' + e.from);
  return t.replace(e.from, e.to);
}, text);
const END = 'ENDSEC;\nEND-ISO';
const norm = (v) => (v === null || v === undefined ? null : Array.isArray(v) ? v.map(norm) : typeof v === 'object'
  ? (v.type === 5 && 'value' in v ? { h: v.value } : 'value' in v ? { t: v.name ?? null, v: norm(v.value) } : { o: 1 }) : v);
const lineJson = (api, mid, id, fresh) => {
  let l; try { quiet(() => { l = api.GetLine(mid, id, false); }); } catch { return null; }
  if (!l) return null;
  const o = { c: l.constructor.name };
  for (const k of Object.keys(l)) if (k !== 'expressID' && k !== 'type') { const v = k === 'GlobalId' && fresh ? '<guid>' : norm(l[k]); if (v !== null) o[k] = v; }
  return o;
};
const snap = (api, mid) => { const m = new Map(); for (const id of api.GetAllLines(mid)) { const j = lineJson(api, mid, id, false); if (j) m.set(id, JSON.stringify(j)); } return m; };

const tops = adoptFixture({ tops: true });
const FP = R(END, `#89999=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('FootPrint','Model',*,*,*,*,#12,$,.PLAN_VIEW.,$);\n${END}`);
const KN = R('.MILLI.,.METRE.', '$,.METRE.');
const KILO = R(END, `#89998=IFCSIUNIT(*,.FORCEUNIT.,.KILO.,.NEWTON.);\n${END}`);
const variants = { mm: [FP], metre: [FP, KN, KILO] };

// ------------------------------------------------------------------ the frame models
const rigid = [false, false, false, false, false, false];
const mat = { id: 'g1', name: 'Steel', E: 200000, G: 77000, rho: 7850 }, con = { id: 'g2', name: 'Concrete', E: 30000, G: 12500, rho: 2400 };
const sec = { id: 's1', name: 'S', A: 1e4, Iy: 1e8, Iz: 1e8, J: 1e6 };
const nodes = [['a', 0, 0, 0], ['b', 6000, 0, 0], ['c', 6000, 4000, 0], ['d', 0, 4000, 0], ['e', 0, 0, 3000], ['f', 6000, 0, 3000], ['g', 6000, 4000, 3000]].map(([id, x, y, z]) => ({ id, x, y, z }));
const mem = (id, i, j, extra = {}) => ({ id, i, j, section: 's1', material: 'g1', rel: { i: rigid, j: rigid }, ...extra });
const raw = {
  format: 'cadcraft-frame', version: 1, name: 'T', nodes, materials: [mat, con], sections: [sec],
  members: [mem(GUID(1), 'e', 'f'), mem(GUID(2) + '.1', 'f', 'g', { rel: { i: [false, false, false, false, true, false], j: [false, false, false, false, true, true] }, roll: 0.5 }), mem('C1', 'a', 'e'), mem('C2', 'b', 'f', { rel: { i: [false, false, false, false, true, true], j: [false, false, false, false, true, true] } }), mem(GUID(2) + '.2', 'g', 'c')],
  supports: [{ node: 'a', fix: [true, true, true, true, true, true] }, { node: 'b', fix: [true, true, false, false, false, false], k: [0, 0, 5000, 0, 2e9, 0] }, { node: 'g', fix: [false, false, true, false, false, false] }],
  plates: [{ id: 'P1', nodes: ['a', 'b', 'c', 'd'], t: 200, material: 'g2', from: { app: 'ifc', ref: GUID(21) } }, { id: 'P2', nodes: ['a', 'b', 'f', 'e'], t: 150, material: 'g2' }],
  cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 1, loads: [{ type: 'node', node: 'e', F: [1000, 0, -2000, 0, 3e6, 0] }, { type: 'udl', member: GUID(1), dir: 'Z', w: -5 }] },
    { id: 'L', name: 'Live', kind: 'live', selfWeight: 0, loads: [{ type: 'udl', member: GUID(1), dir: 'Z', w: -3, w2: -6, a: 1000, b: 4000 }, { type: 'point', member: GUID(1), dir: 'Z', P: -12000, a: 2500 }, { type: 'udl', member: GUID(2) + '.1', dir: 'y', w: 2 }, { type: 'point', member: 'C2', dir: 'x', P: 700, a: 100 }, { type: 'area', plate: 'P1', dir: 'Z', p: -0.003 }, { type: 'area', plate: 'P2', dir: 'n', p: 0.001 }, { type: 'area', plate: 'P2', dir: 'X', p: 0.0005 }] },
    { id: 'W', name: 'Wind', kind: 'wind', selfWeight: 0, loads: [{ type: 'udl', member: 'C1', dir: 'x', w: 1.5, a: 0, b: 3000 }, { type: 'node', node: 'zz', F: [1, 2, 3, 4, 5, 6] }, { type: 'udl', member: 'nope', dir: 'X', w: 1 }, { type: 'area', plate: 'nope', dir: 'Z', p: 1 }] },
    { id: 'S', name: 'Snow', kind: 'snow', selfWeight: -0.25, loads: [] }, { id: 'E', name: 'Quake', kind: 'seismic', selfWeight: 0, loads: [] }, { id: 'O', name: 'Other', kind: 'other', selfWeight: 0, loads: [] }],
  combos: [{ id: 'C1', name: '1.2D + 1.6L', factors: [{ case: 'D', f: 1.2 }, { case: 'L', f: 1.6 }] }, { id: 'C2', name: 'service', limit: 'service', clause: 'x', factors: [{ case: 'D', f: 1 }, { case: 'W', f: 0.5 }, { case: 'gone', f: 1 }] }],
};
const fm2 = cleanFrame(raw).model;
const bare = cleanFrame({ ...raw, plates: [], cases: [], combos: [] }).model;
const frames = { fm2, bare };

// ------------------------------------------------------------------ a step: run, diff
const steps = [];
const fileJson = (f) => f && clean({ name: f.name, nodes: f.nodes, members: f.members, supports: f.supports, model: f.model, warnings: f.warnings, ours: f.ours, leftOut: f.leftOut, loadsRead: f.loadsRead, hasCases: f.hasCases, surfaceMembers: f.surfaceMembers });
const readAll = (ed, level = 'full') => {
  if (level === 'none') return null;
  const rd = (fn) => { try { return quiet(() => fn()); } catch (e) { return { threw: String(e.message).slice(0, 60) }; } };
  const file = rd(() => AI.readAnalyticalIfc(WebIFC, ed.api, ed.mid));
  const r = { file: file?.threw ? file : fileJson(file), info: clean(rd(() => AI.analyticalIfcInfo(WebIFC, ed.api, ed.mid))), choice: clean(rd(() => AI.readRecordsChoice(WebIFC, ed.api, ed.mid))) };
  if (file && !file.threw && level !== 'file') {
    const base = { zoom: 2, cases: [], keep: 'me' };
    r.settings = clean(rd(() => AI.settingsFromFile(file, base)));
    const st = AI.settingsFromFile(file, base);
    const analyses = {
      settings: st,
      beams: { ...st, cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 1, loads: [{ type: 'udl', member: GUID(2), dir: 'Z', w: -4, w2: -8, a: 500, b: 7000 }, { type: 'point', member: GUID(2), dir: 'Z', P: -900, a: 5000 }, { type: 'point', member: GUID(1), dir: 'z', P: 10, a: 99999 }, { type: 'node', at: [0, 0, 3000.5], F: [1, 2, 3, 4, 5, 6] }, { type: 'node', at: [9, 9, 9], F: [1, 0, 0, 0, 0, 0] }, { type: 'floor', area: 12, p: 3 }, { type: 'udl', member: 'unknown', dir: 'X', w: 1 }, { type: 'udl', member: 'C1', dir: 'X', w: 2 }] },
      { id: 'L', name: 'Live', kind: 'live', selfWeight: 0, loads: [] }, { id: 'N', name: 'New', kind: 'other', selfWeight: 0, loads: [{ type: 'udl', member: GUID(2), dir: 'Y', w: -1 }] }], combos: [{ id: 'C1', name: 'x', factors: [{ case: 'D', f: 1 }] }] },
      nocombos: { cases: st.cases },
      empty: {},
    };
    r.frames = {};
    for (const [k, a] of Object.entries(analyses)) {
      if (level === 'some' && !['settings', 'beams'].includes(k)) continue;
      r.frames[k] = rd(() => { const x = AI.frameFromFile(file, clean(a), { name: 'Name ' + k }); return clean({ model: x.model, parts: [...x.parts].map(([g, l]) => [g, l]), nodes: x.nodes, notes: x.notes, warnings: x.warnings, leftOutFile: x.leftOutFile }); });
    }
    r.analyses = clean(analyses);
  }
  return r;
};
const step = async (name, ed, fn, level = 'file', keep = true) => {
  const before = snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { result = quiet(() => fn(ed)); } catch (e) { threw = String(e.message).slice(0, 80); }
  const after = snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  const jn = result?.journal ? { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } : null;
  const s = { name, threw, journal: clean(jn), id: result?.id ?? null, ids: clean(result?.ids ?? null), leftOut: clean(fn.wrote?.leftOut ?? null), changed: keep ? changed : Object.keys(changed).length, deleted: keep ? deleted.sort((a, b) => a - b) : deleted.length, read: readAll(ed, level) };
  steps.push(s);
  return s;
};
const scenarios = [];
let warm = null;
for (const [si, [vname, vedits, fname, gidOf]] of [['mm', variants.mm, 'fm2', false], ['mm', variants.mm, 'fm2', true], ['metre', variants.metre, 'fm2', false], ['mm', variants.mm, 'bare', false]].entries()) {
  steps.length = 0;
  const ed = await load(apply(tops, vedits));
  const frame = { model: frames[fname] };
  if (gidOf) frame.gidOf = (b) => 'GID-' + b.id;
  await step('read-nothing', ed, () => null, 'file');
  // the first op of any run numbers the products (ensureNumbers): that is the app's, not the records': it is done before and kept in the file
  await step('warm-up', ed, () => AI.removeAnalyticalIfc()(ed), 'none', false);
  if (si === 0) warm = new TextDecoder().decode(ed.save());
  const w1 = AI.writeAnalyticalIfc(frame);
  const s1 = await step('write', ed, (e) => w1(e), si === 0 ? 'some' : si === 2 ? 'some' : 'file', si !== 3);
  s1.leftOut = clean(w1.leftOut);
  const text1 = new TextDecoder().decode(ed.save());
  const mut = [];
  if (si === 0) {
    const m = (name, edits) => mut.push({ name, edits });
    m('drop-pset', [D("'CadCraft_Analytical'")]);
    m('rename-model', [R("'CadCraft analytical model'", "'Somebody else'")]);
    m('local-area', [R('.GLOBAL_COORDS.,$,.TRUE_LENGTH.', '.LOCAL_COORDS.,$,.TRUE_LENGTH.')]);
    m('projected-area', [R('.TRUE_LENGTH.', '.PROJECTED_LENGTH.')]);
    m('drop-actions-group', [D('IFCRELASSIGNSTOGROUP(')]);
    m('drop-factor-rels', [D('IFCRELASSIGNSTOGROUPBYFACTOR')]);
    m('drop-conditions', [D('IFCBOUNDARYNODECONDITION')]);
    m('drop-loads', [D('IFCSTRUCTURALLOADSINGLEFORCE'), D('IFCSTRUCTURALLOADLINEARFORCE')]);
    m('drop-vertex-reps', [D('IFCTOPOLOGYREPRESENTATION')]);
    const sm = /IFCSTRUCTURALSURFACEMEMBER\([^\n]*SHELL\.,([0-9.]+)\);/.exec(text1)[0];
    m('thin-plate', [R(sm, sm.replace(/SHELL\.,[0-9.]+\);/, 'SHELL.,0.);'))]);
    m('unnamed-model', [R("'CadCraft analytical model'", '$')]);
    m('junk-psets', [R("'Rho'", "'Rho '")]);
    m('curve-action-as-point', [R('IFCSTRUCTURALCURVEACTION', 'IFCSTRUCTURALPOINTACTION')]);
    const firstLine = (re) => text1.split('\n').find((l) => re.test(l));
    const relLine = firstLine(/IFCRELCONNECTSSTRUCTURALMEMBER\(/), nodeLine = firstLine(/IFCSTRUCTURALPOINTCONNECTION\(/), rollLine = firstLine(/'Roll'/);
    m('one-end', [D(relLine.split("'")[1])]);
    m('unnamed-node', [R(nodeLine, nodeLine.replace(/^(#\d+=IFCSTRUCTURALPOINTCONNECTION\('[^']*',#\d+,)'[^']*'/, '$1$'))]);
    m('junk-roll', [R(rollLine, rollLine.replace(/IFCREAL\([^)]*\)/, "IFCLABEL('abc')"))]);
    m('planar-bilinear', [R('.TRUE_LENGTH.,.CONST.', '.TRUE_LENGTH.,.BILINEAR.')]);
    m('dangling-property', [D("'Section'")]);
  }
  const reads = [];
  for (const { name, edits } of mut) {
    let threw = null, ed2 = null;
    try { ed2 = await load(apply(text1, edits)); } catch (e) { threw = String(e.message).slice(0, 60); }
    reads.push({ name, edits, threw, read: ed2 ? readAll(ed2, ['local-area', 'projected-area', 'drop-actions-group'].includes(name) ? 'some' : 'file') : null });
  }
  // the project's choice: put, read, replaced by the next write, removed
  await step('put-choice', ed, (e) => { const w = new ModelWriter(WebIFC, e.api, e.mid); return w.run((x) => { AI.putRecordsChoice(x, { source: 'records', settings: '{"a":1}' }); return { id: 0, ids: [], made: new Map() }; }); }, 'file');
  const w2 = AI.writeAnalyticalIfc(frame);
  const s2 = await step('write-again', ed, (e) => w2(e), 'file', si === 0);
  s2.leftOut = clean(w2.leftOut);
  await step('put-choice-beams', ed, (e) => { const w = new ModelWriter(WebIFC, e.api, e.mid); return w.run((x) => { AI.putRecordsChoice(x, { source: 'beams' }); return { id: 0, ids: [], made: new Map() }; }); }, 'none');
  await step('remove', ed, () => AI.removeAnalyticalIfc()(ed), 'file', si === 0);
  scenarios.push({ variant: vname, extra: vedits.slice(1), frame: fname, model: frames[fname], gidOf, steps: steps.map((s) => s), text1: si === 0 ? text1 : null, mutations: reads });
}
fs.writeFileSync(path.join(out, 'analytical_ifc_oracle.json'), JSON.stringify({ warm, scenarios }));
console.log('ok', scenarios.length, 'scenarios', scenarios.map((s) => s.steps.length + 's/' + s.mutations.length + 'm').join(' '));
