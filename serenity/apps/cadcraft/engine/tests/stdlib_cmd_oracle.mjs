// Oracle for cmd/stdlib_cmd.rs (stdlib.js installStandard: STEELMEMBER and PARTSLIST; CadCraft 0.17.0):
//   node tests/stdlib_cmd_oracle.mjs <0.17.0 app dir> > tests/data/stdlib_cmd_oracle.json
// The commands are typed into the JavaScript Engine over a stub host; the printed lines, the objects drawn and the solids made are read back.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const { Doc } = await imp('doc.js');
const { Engine, commandRegistry } = await imp('commands.js');
const Sd = await imp('stdlib.js');
const M3 = await imp('model3d.js');
const { solidInfo } = await imp('m3d/model.js');
Sd.installStandard(commandRegistry.add, commandRegistry.option);
const part = (x, type, std, size, len, mat, kg) => ({ type: 'insert', block: 'B', layer: '0', x, y: 0, sx: 1, sy: 1, rot: 0,
  attrs: { 'CC-PART-TYPE': type, 'CC-PART-STD': std, 'CC-PART-SIZE': size, 'CC-PART-LENGTH': len, 'CC-PART-MATERIAL': mat, 'CC-WEIGHT-KG': kg } });
function harness(doc = new Doc()) {
  const log = [];
  const host = { cursor: { x: 0, y: 0 }, selection: new Set(), shift: false, print: (s) => log.push(s), prompt() {}, setSelection() {}, preview() {},
    pickAt: () => null, pickWindow: () => [], zoomExtents() {}, zoomWindow() {} };
  const eng = new Engine(doc, host);
  const tick = () => new Promise((r) => setTimeout(r, 0));
  const type = async (...lines) => { for (const l of lines) { eng.text(l); await tick(); } };
  return { doc, log, type };
}
const solids = (doc) => { const m = doc.model3d; const out = []; for (const [, inst] of m.root.insts) { const d = m.def(inst.def); const i = solidInfo(d); const b = m.bbox(d, inst.m); out.push({ name: d.name, closed: i.closed, volume: i.closed ? Math.abs(i.volume) : null, faces: i.faces, min: b.min, max: b.max }); } return out; };
const strip = (e) => { const o = { ...e }; delete o.id; delete o.key; return o; };
const out = {};
const parts = () => [part(0, 'Hex head screw', 'ISO 4017', 'M10 × 30', '30', 'Steel', 0.025), part(20, 'Hex head screw', 'ISO 4017', 'M10 × 30', '30', 'Steel', 0.025), part(40, 'Hex nut', 'ISO 4032', 'M10', '', 'Steel', 0.01), part(60, 'W shape', 'AISC', 'W12x26', '3000', 'A992', 120)];
const withParts = () => { const d = new Doc(); d.load({ layers: [{ name: '0', color: 7 }], blocks: [{ name: 'B', entities: [] }], entities: parts() }); return d; };
{ const h = harness(); await h.type('PARTSLIST'); out.parts_none = { log: h.log, n: h.doc.count() }; }
for (const [name, lines, th] of [['parts_default', ['PARTSLIST', '0,-500', ''], undefined], ['parts_height', ['PARTSLIST', '10,-20', '4'], undefined], ['parts_cancel', ['PARTSLIST', ''], undefined], ['parts_texth', ['PARTSLIST', '0,0', ''], 5]]) {
  const d = withParts(); if (th) d.current.textHeight = th; const u0 = d.undoStack.length; const n0 = d.count();
  const h = harness(d); await h.type(...lines);
  out[name] = { log: h.log, added: d.count() - n0, steps: d.undoStack.length - u0, ents: d.all().slice(n0).map(strip) };
}
{ const d = withParts(); d.meta.units = 'inches'; d.meta.lunits = 4; const h = harness(d); await h.type('PARTSLIST', '0,0', ''); out.parts_units = { log: h.log, ents: d.all().slice(4).map(strip) }; }
const run = async (name, lines, setup) => { const d = new Doc(); setup?.(d); const h = harness(d); const u0 = d.undoStack.length; await h.type(...lines); out[name] = { log: h.log, steps: d.undoStack.length - u0, solids: d.model3d ? solids(d) : [] }; };
await run('beam', ['STEELMEMBER', 'W12x26', '0,0', '6000,0']);
await run('beam_inches', ['STEELMEMBER', 'W12x26', '0,0', '240,0'], (d) => { d.meta.units = 'inches'; });
await run('beam_diagonal', ['STEELMEMBER', 'w8x10', '10,20', '3010,4020']);
await run('column', ['STEELMEMBER', 'HSS6x6x1/4', 'C', '1000,1000', '3000']);
await run('column_zero', ['STEELMEMBER', 'W12x26', 'C', '0,0', '0']);
await run('unknown', ['STEELMEMBER', 'W99x1']);
await run('remembered', ['STEELMEMBER', 'HSS6x6x1/4', '0,0', '1000,0', 'STEELMEMBER', '', '0,500', '1000,500']);
await run('start_cancel', ['STEELMEMBER', 'W12x26', '']);
console.log(JSON.stringify(out));
