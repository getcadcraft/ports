// Shared by the node oracles of the FP19 slice e wall modules (BimCraft 0.17.0): boots the release's own app modules under node
// and runs a change on a model the way the Rust tests do, recording what it returned, what it threw and which lines changed.
//   used by: wall_assemblies_oracle.mjs, wall_adopt_more_oracle.mjs, ... (node <script> <out-dir> <scratch-dir> <bimcraft-0.17.0 folder>)
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
export const quiet = (fn) => { const l = console.log, w = console.warn, e = console.error; console.log = console.warn = console.error = () => {}; try { return fn(); } finally { console.log = l; console.warn = w; console.error = e; } };
export const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
export async function boot(rel) {
  const REL = path.resolve(rel), APP = path.join(REL, 'app');
  const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
  (await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
  const WebIFC = await imp('ifc/api.js');
  const { IfcModel } = await imp('ifc-model.js');
  const { IfcEditor } = await imp('ifc-edit.js');
  const { ModelWriter } = await imp('model-write.js');
  const fixtures = await import(pathToFileURL(path.join(REL, 'tests/tools/bimcraft-test/wall-adopt-fixture.mjs')).href);
  const load = async (text) => { const eng = await IfcModel.create(WebIFC, null); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
  const norm = (v) => (v === null || v === undefined ? null : Array.isArray(v) ? v.map(norm) : typeof v === 'object'
    ? (v.type === 5 && 'value' in v ? { h: v.value } : 'value' in v ? { t: v.name ?? null, v: norm(v.value) } : { o: 1 }) : v);
  const lineJson = (api, mid, id, fresh) => {
    let l; try { quiet(() => { l = api.GetLine(mid, id, false); }); } catch { return null; }
    if (!l) return null;
    const o = { c: l.constructor.name };
    for (const k of Object.keys(l)) if (k !== 'expressID' && k !== 'type') o[k] = k === 'GlobalId' && fresh ? '<guid>' : norm(l[k]);
    return o;
  };
  const snap = (api, mid) => { const m = new Map(); for (const id of api.GetAllLines(mid)) { const j = lineJson(api, mid, id, false); if (j) m.set(id, JSON.stringify(j)); } return m; };
  // one change on a copy of `text`: what `fn(w, editor)` returned (its journal reduced to ids), or what it threw, and the lines changed
  const runOp = async (name, text, fn, meta = {}) => {
    const ed = await load(text), w = new ModelWriter(WebIFC, ed.api, ed.mid);
    const before = snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
    let result = null, threw = null;
    try { result = quiet(() => w.run((w) => fn(w, ed))); } catch (e) { threw = String(e.message); }
    if (result?.journal) result = { ...result, journal: { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] } };
    const after = snap(ed.api, ed.mid), changed = {}, deleted = [];
    for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
    for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
    return { name, ...meta, result: clean(result), threw, changed, deleted: deleted.sort((a, b) => a - b) };
  };
  // a call that reads only (no journal)
  const readOp = async (name, text, fn, meta = {}) => {
    const ed = await load(text), w = new ModelWriter(WebIFC, ed.api, ed.mid);
    let result = null, threw = null;
    try { result = quiet(() => fn(w, ed)); } catch (e) { threw = String(e.message); }
    return { name, ...meta, result: clean(result), threw };
  };
  return { REL, APP, imp, WebIFC, load, snap, runOp, readOp, fixtures, ModelWriter };
}
// edits on STEP text, as the Rust tests apply them
export const R = (from, to) => ({ op: 'replace', from, to }), D = (contains) => ({ op: 'drop', contains });
export const apply = (text, edits) => edits.reduce((t, e) => {
  if (e.op === 'drop') return t.split('\n').filter((l) => !l.includes(e.contains)).join('\n');
  if (!t.includes(e.from)) throw new Error('mutation did nothing: ' + e.from);
  return t.replace(e.from, e.to);
}, text);
export const END = 'ENDSEC;\nEND-ISO';
