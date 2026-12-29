// Node oracle for model-openings.js of BimCraft 0.17.0: addOpening / updateOpening / deleteOpenings / regenOpenings / readOpenings (and
// opening-styles.js writeStyles / readStyles) on a model with straight and curved walls. Each scenario runs its steps as ONE change on a
// copy and records what every step returned or threw and every line that changed. GlobalIds: the Rust side's mulberry32 stream (seed 1).
//   node tests/openings17_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter } = B;
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js'), OPN = await imp('model-openings.js'), OPS = await imp('model-ops.js'), N = await imp('new-model.js'), ST = await imp('opening-styles.js');
const text = new TextDecoder();
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const SEG = (a, b, t, extra) => ({ a, b, ...(t ? { typeKey: t } : {}), ...(extra || {}) });
const src = N.newBuilding({ name: 'Op', levels: N.stackLevels(2, 3000, (i) => 'Level ' + (i + 1)), fileName: 'o.ifc', now: new Date('2026-12-13T12:00:00Z') });
const ed0 = await load(src);
const w0 = new ModelWriter(B.WebIFC, ed0.api, ed0.mid);
const levels = LV.readLevels(w0).map((l) => l.guid);
quiet(() => ed0.modelChange(OPS.drawWalls({ storey: levels[0], segs: [SEG([0, 0], [30000, 0]), SEG([30000, 0], [30000, 6000], 'int-2x4'), SEG([0, 6000], [6000, 6000], 'cmu-8', { height: 2400 }), SEG([0, 9000], [4000, 9000], 'ext-2x6', { bulge: 0.5 }), SEG([0, 12000], [800, 12000], 'ext-2x6')], typeKey: 'ext-2x6' }), { label: 'x', verb: 'x' }));
quiet(() => ed0.modelChange(OPS.drawWalls({ storey: levels[1], segs: [SEG([0, 0], [8000, 0])], typeKey: 'ext-2x6' }), { label: 'x', verb: 'x' }));
const base = text.decode(ed0.save());
const info = await (async () => { const ed = await load(base), w = new ModelWriter(B.WebIFC, ed.api, ed.mid); return { walls: MW.readWalls(w).map((x) => x.guid), levels: LV.readLevels(w).map((l) => ({ id: l.id, guid: l.guid })) }; })();
let seed = 1;
const mul = () => { seed = (seed + 0x6D2B79F5) | 0; const a = seed; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { configurable: true, value: { getRandomValues: (b) => { for (let k = 0; k < b.length; k++) b[k] = mul() & 255; return b; } } });
const G = (n) => '0OpenOra' + String(n).padStart(14, '0');
const run = (w, s) => {
  const wall = (x) => (typeof x === 'number' ? info.walls[x] : x);
  switch (s.fn) {
    case 'add': { const r = OPN.addOpening(w, { ...s.spec, wall: wall(s.spec.wall) }); return { guid: r.guid, opening: r.opening }; }
    case 'update': { const ch = { ...s.ch }; if (ch.wall !== undefined) ch.wall = wall(ch.wall); return OPN.updateOpening(w, s.guid, ch); }
    case 'delete': return OPN.deleteOpenings(w, s.guids);
    case 'regen': { const ws = MW.readWalls(w); return { n: OPN.regenOpenings(w, ws.find((x) => x.guid === wall(s.wall))) }; }
    case 'styles': { w.upsertPset; const list = s.styles.map((x) => ST.cleanStyle(x)); ST.writeStyles(w, list); return { n: ST.readStyles(w).length, read: ST.readStyles(w) }; }
    case 'read': {
      const ws = MW.readWalls(w);
      return OPN.readOpenings(w, null, ws).map((o) => ({ guid: o.guid, kind: o.kind, typeKey: o.typeKey, typeName: o.typeName, opening: o.opening, wall: o.wallGuid, offset: o.offset, width: o.width, height: o.height, sill: o.sill, hand: o.hand, face: o.face, name: o.name, mark: o.mark,
        family: o.family, sizeName: o.sizeName, values: o.values, head: o.head ?? null, instance: o.instance, shade: o.shade, project: o.project, detail: o.detail, style: o.style, keynote: o.keynote ?? null }));
    }
    case 'symbol': {
      const ws = MW.readWalls(w), os = OPN.readOpenings(w, null, ws), o = os.find((x) => x.guid === s.guid), hw = ws.find((x) => x.id === o.wall);
      const r = OPN.openingSymbol(o, hw); return r;
    }
    default: throw new Error('unknown ' + s.fn);
  }
};
const scenarios = [];
const sc = async (name, steps) => {
  const o = await B.runOp(name, base, (w) => {
    seed = 1; const results = [];
    for (const s of steps) { try { results.push({ ok: clean(run(w, s)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } }
    return { results };
  });
  scenarios.push({ name, steps, op: o });
};
const add = (n, spec) => ({ fn: 'add', spec: { guid: G(n), openingGuid: G(n + 500), ...spec } });
const doors = ['door-single', 'door-double', 'door-sliding', 'door-pocket', 'door-garage', 'door-bifold', 'door-french', 'door-barn', 'door-entry-sidelites', 'door-pivot', 'door-revolving', 'door-louvred'];
const wins = ['win-fixed', 'win-single-hung', 'win-double-hung', 'win-casement', 'win-slider', 'win-awning', 'win-picture', 'win-basement-egress', 'win-transom', 'win-tiltturn', 'win-louvred'];
await sc('add-doors', doors.map((k, i) => add(1 + i, { wall: 0, typeKey: k, offset: 300 + i * 2300, hand: i % 2 ? 'b' : 'a', face: i % 3 ? 'left' : 'right' })));
await sc('add-windows', wins.map((k, i) => add(20 + i, { wall: 0, typeKey: k, offset: 300 + i * 2500, sill: 900, hand: i % 2 ? 'b' : 'a', face: i % 3 ? 'left' : 'right' })));
await sc('add-defaults', [add(40, { wall: 0, typeKey: 'door-single' }), add(41, { wall: 0, typeKey: 'win-fixed' }), { fn: 'read' }]);
await sc('add-errors', [add(42, { wall: 'nope', typeKey: 'door-single' }), add(43, { wall: 0, typeKey: 'bogus' }), add(44, { wall: 0, typeKey: 'win-roof' }), add(45, { wall: 4, typeKey: 'door-double', width: 3000 }), add(46, { wall: 0, typeKey: 'win-fixed', height: 9000 }), add(47, { wall: 0, typeKey: 'door-single', height: 4000 }), add(48, { wall: 2, typeKey: 'win-fixed', sill: 1500, height: 1000 })]);
await sc('add-curved', [add(50, { wall: 3, typeKey: 'door-single', offset: 500 }), add(51, { wall: 3, typeKey: 'win-casement', offset: 2200, sill: 900, face: 'right' }), { fn: 'read' }]);
await sc('add-low-wall', [add(52, { wall: 2, typeKey: 'win-picture', offset: 1000, sill: 600, height: 1000 }), add(53, { wall: 2, typeKey: 'door-single', height: 2200 })]);
await sc('add-detail', [add(54, { wall: 0, typeKey: 'win-picture', offset: 500, detail: { barsAcross: 2, barsUp: 3, barWidth: 30 } }), add(55, { wall: 0, typeKey: 'door-garage', offset: 5000, detail: { panels: 5, track: 800 } }), add(56, { wall: 0, typeKey: 'door-garage', offset: 12000 }), add(57, { wall: 0, typeKey: 'door-louvred', offset: 20000, detail: { blades: 9, fill: 'solid' } }), add(58, { wall: 0, typeKey: 'win-louvred', offset: 24000, sill: 900, detail: { blades: 5, fill: 'solid' } }), add(59, { wall: 0, typeKey: 'door-pivot', offset: 27000, detail: { pivot: 300 } }), add(60, { wall: 0, typeKey: 'door-single', offset: 9000, detail: null }), { fn: 'read' }]);
await sc('add-style', [{ fn: 'styles', styles: [{ id: 'ostyle-a1', name: 'Pivot', typeKey: 'door-pivot', detail: { pivot: 250 } }, { id: 'ostyle-w1', name: 'Bars', typeKey: 'win-picture', detail: { barsAcross: 1, barsUp: 1 } }] }, add(61, { wall: 0, typeKey: 'door-pivot', style: 'ostyle-a1' }), add(62, { wall: 0, typeKey: 'win-picture', offset: 8000, sill: 900, style: 'ostyle-w1' }), add(63, { wall: 0, typeKey: 'win-picture', offset: 12000, sill: 900, style: 'ostyle-a1' }), { fn: 'read' }]);
await sc('add-family-values', [add(64, { wall: 0, typeKey: 'win-fixed', family: 'win-casement', offset: 2000, sill: 900, values: { Width: 1200, Height: 1000 } }), add(65, { wall: 0, typeKey: 'door-single', family: 'door-double', offset: 6000 }), add(66, { wall: 0, typeKey: 'door-single', family: 'win-fixed' }), add(67, { wall: 0, typeKey: 'win-fixed', family: 'nofamily', offset: 14000, sill: 900 }), { fn: 'read' }]);
const two = [add(70, { wall: 0, typeKey: 'door-single', offset: 1000 }), add(71, { wall: 0, typeKey: 'win-double-hung', offset: 5000, sill: 900, width: 1200 }), add(72, { wall: 0, typeKey: 'door-pivot', offset: 9000 }), add(73, { wall: 0, typeKey: 'win-tiltturn', offset: 12000, sill: 900, hand: 'b' })];
await sc('update-basic', [...two, { fn: 'update', guid: G(70), ch: { offset: 3000 } }, { fn: 'update', guid: G(70), ch: { width: 1200, height: 2200, hand: 'b', face: 'right' } }, { fn: 'update', guid: G(71), ch: { sill: 600, height: 1500 } }, { fn: 'update', guid: G(71), ch: { typeKey: 'win-casement' } }, { fn: 'update', guid: G(70), ch: { typeKey: 'door-double' } },
  { fn: 'update', guid: G(70), ch: { typeKey: 'win-fixed' } }, { fn: 'update', guid: G(70), ch: { width: 50 } }, { fn: 'update', guid: G(70), ch: { offset: 40000 } }, { fn: 'update', guid: G(70), ch: { height: 5000 } }, { fn: 'update', guid: 'missing', ch: {} }, { fn: 'update', guid: G(73), ch: { hand: 'a' } }, { fn: 'read' }]);
await sc('update-wall', [...two, { fn: 'update', guid: G(70), ch: { wall: 1, offset: 500 } }, { fn: 'update', guid: G(71), ch: { wall: 3, offset: 800 } }, { fn: 'update', guid: G(72), ch: { wall: 4 } }, { fn: 'update', guid: G(70), ch: { wall: 'nope' } }, { fn: 'read' }]);
await sc('update-detail-style', [...two, { fn: 'update', guid: G(72), ch: { detail: { pivot: 400 } } }, { fn: 'update', guid: G(71), ch: { detail: { barsAcross: 2, barsUp: 2 } } }, { fn: 'styles', styles: [{ id: 'ostyle-a1', name: 'Pivot', typeKey: 'door-pivot', detail: { pivot: 250 } }, { id: 'ostyle-g1', name: 'Garage', typeKey: 'door-garage' }] }, { fn: 'update', guid: G(72), ch: { style: 'ostyle-a1' } }, { fn: 'update', guid: G(70), ch: { style: 'ostyle-g1' } }, { fn: 'update', guid: G(70), ch: { style: 'ostyle-zz' } }, { fn: 'update', guid: G(72), ch: { style: null } }, { fn: 'read' }]);
await sc('update-shade-project', [...two, { fn: 'update', guid: G(71), ch: { shade: { kind: 'canopy', projection: 700 } } }, { fn: 'update', guid: G(73), ch: { shade: { kind: 'louvres', tilt: 20 } } }, { fn: 'update', guid: G(71), ch: { project: { kind: 'box', out: 400 } } }, { fn: 'update', guid: G(73), ch: { project: { kind: 'bay', out: 500, angle: 45 } } }, { fn: 'update', guid: G(71), ch: { project: { kind: 'bow', panes: 5, out: 300 }, width: 1800 } }, { fn: 'update', guid: G(71), ch: { project: { kind: 'box', out: 100 } } }, { fn: 'update', guid: G(71), ch: { shade: null, width: 400 } }, { fn: 'update', guid: G(70), ch: { shade: { kind: 'canopy' } } }, { fn: 'read' }, { fn: 'symbol', guid: G(71) }, { fn: 'symbol', guid: G(73) }]);
await sc('update-family', [...two, { fn: 'update', guid: G(71), ch: { family: 'win-casement' } }, { fn: 'update', guid: G(71), ch: { values: { Width: 1500 } } }, { fn: 'update', guid: G(70), ch: { family: 'door-double', width: 1600 } }, { fn: 'update', guid: G(70), ch: { family: 'win-fixed' } }, { fn: 'update', guid: G(71), ch: { sizeName: 'Big' , width: 2000 } }, { fn: 'read' }]);
await sc('delete-regen', [...two, { fn: 'delete', guids: [G(70), 'nothing', G(72)] }, { fn: 'regen', wall: 0 }, { fn: 'read' }]);
await sc('regen-curved', [add(80, { wall: 3, typeKey: 'door-single', offset: 500 }), add(81, { wall: 3, typeKey: 'win-casement', offset: 2200, sill: 900 }), { fn: 'regen', wall: 3 }, { fn: 'read' }]);
await sc('symbols', [...two.slice(0, 3), add(74, { wall: 0, typeKey: 'door-sliding', offset: 14000 }), add(75, { wall: 0, typeKey: 'door-bifold', offset: 16000 }), add(76, { wall: 0, typeKey: 'door-barn', offset: 18000, hand: 'b' }), add(77, { wall: 0, typeKey: 'door-entry-sidelites', offset: 21000 }), add(78, { wall: 0, typeKey: 'door-revolving', offset: 24000 }), add(79, { wall: 0, typeKey: 'door-garage', offset: 26500 }), add(82, { wall: 0, typeKey: 'win-basement-egress', offset: 3500, sill: 900 }), add(83, { wall: 3, typeKey: 'door-double', offset: 1000 }), ...[70, 71, 72, 74, 75, 76, 77, 78, 79, 82, 83].map((n) => ({ fn: 'symbol', guid: G(n) }))]);
const files = []; { let cur = [], size = 0; for (const s of scenarios) { const n = JSON.stringify(s).length; if (size + n > 420000 && cur.length) { files.push(cur); cur = []; size = 0; } cur.push(s); size += n; } if (cur.length) files.push(cur); }
fs.writeFileSync(path.join(out, 'openings17_base_oracle.json'), JSON.stringify({ text: base, info }));
files.forEach((list, i) => { const f = `openings17_part${i + 1}_oracle.json`; fs.writeFileSync(path.join(out, f), JSON.stringify({ scenarios: list })); console.log(f, fs.statSync(path.join(out, f)).size, list.map((x) => x.name).join(',')); });
console.log('threw', scenarios.filter((n) => n.op.threw).map((n) => n.name + ':' + n.op.threw).join(' | '));
for (const s of scenarios) console.log(s.name, JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))));
