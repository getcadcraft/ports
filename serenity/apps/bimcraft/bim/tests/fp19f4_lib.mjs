// Shared by the fp19f4 oracles: loads a BimCraft 0.17.0 model text into the real model engine and runs the real `op` of model-ops.js on it.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
export async function session(rel, text) {
  const APP = path.join(path.resolve(rel), 'app');
  const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
  (await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
  const WebIFC = await imp('ifc/api.js'), { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js'), { ModelWriter } = await imp('model-write.js');
  const log = console.log; console.log = () => {}; console.warn = () => {};
  const eng = await IfcModel.create(WebIFC, null); await eng.load(new TextEncoder().encode(text)); console.log = log;
  const ed = new IfcEditor(WebIFC, eng);
  const ctx = { W: WebIFC, api: ed.api, mid: ed.mid };
  return { imp, ctx, ed, WebIFC, writer: () => new ModelWriter(WebIFC, ed.api, ed.mid) };
}
export const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v instanceof Set ? [...v] : v)));
export function attempt(f) { try { return { out: clean(f()) }; } catch (e) { return { throws: String(e.key ?? e.message) }; } }
// A building text with extra lines: build(E, pset, guid, q) adds entities (E returns the new id).
export function extendModel(base, build) {
  let n = 200; const L = [];
  const E = (s) => { L.push(`#${++n}=${s};`); return n; };
  let g = 0; const guid = () => { const a = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$'; let s = ''; let k = ++g * 7919 + 13; for (let i = 0; i < 22; i++) { s += a[k % 64]; k = Math.floor(k / 3) + i * 17 + g; } return s; };
  const q = (s) => "'" + String(s).replace(/'/g, "''") + "'";
  const pset = (id, name, props) => { const ps = props.map(([k, ty, v]) => E(`IFCPROPERTYSINGLEVALUE(${q(k)},$,${ty}(${v}),$)`)); const s = E(`IFCPROPERTYSET('${guid()}',#5,${q(name)},$,(${ps.map((i) => '#' + i).join(',')}))`); E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#5,$,$,(#${id}),#${s})`); return s; };
  const project = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]);
  build({ E, pset, guid, q, project });
  return base.replace('ENDSEC;\nEND-ISO-10303-21;', () => L.join('\n') + '\nENDSEC;\nEND-ISO-10303-21;');
}
