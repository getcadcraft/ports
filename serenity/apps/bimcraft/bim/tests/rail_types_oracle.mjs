// The Node oracle for rail-types.js (BimCraft 0.17.0): cleanSpec, railingTypeFromItem / railingTypeItem, typedRailingParts, planSymbol (pure), and the
// writer side (typedRailingItems, styleTyped, ensureRailingType, readRailingTypes) on the `open` base of data/wall_write_bases_oracle.json: each
// model scenario runs its steps in ONE change and records what every step returned and every line that changed.
//   node tests/rail_types_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean } from './wall_e_common.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const R = await B.imp('rail-types.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info.open.text;
const pure = [];
const P = (fn, args, f) => { let o; try { o = { ok: clean(f(...args)) }; } catch (e) { o = { threw: String(e.message) }; } pure.push({ fn, args, out: o }); };
const specs = {
  guard: { sub: 'guard', name: 'Guard A', height: 1070, infill: 'balusters', postSize: 60, postSpacing: 1500, infillSize: 20, infillGap: 100, railSize: 50 },
  balustrade: { sub: 'balustrade', name: 'Glass', infill: 'panel', fill: 'glass', frame: 'stainless', topProfile: 'round', postSpacing: 1200, bottomRail: false },
  mesh: { sub: 'guard', name: 'Mesh', infill: 'mesh', bottomRail: true, frame: 'steel', postSpacing: 2000 },
  cable: { sub: 'guard', name: 'Cable', infill: 'cable', infillSize: 8, infillGap: 120, frame: 'timber', postSpacing: 0 },
  rails: { sub: 'balustrade', infill: 'rails', bottomRail: true, height: 1100, postSpacing: 900, infillGap: 150 },
  hand: { sub: 'handrail', name: 'Hand', wallGap: 60, bracketSpacing: 1000, wallSide: 'right', frame: 'aluminium' },
  handLeft: { sub: 'handrail', height: 950 },
  bad: { sub: 'nope' },
};
const OBJS = [...Object.values(specs), null, undefined, 5, 'x', [], {}, { sub: 'guard', height: 50 }, { sub: 'guard', height: 99999, railSize: 1, postSize: 5, postSpacing: 100, infillSize: 900, infillGap: 1 }, { sub: 'guard', uuid: 'abcdef12-3456' }, { sub: 'guard', uuid: 'xyz' }, { sub: 'guard', uuid: 'abcdef12-3456', kind: 'handrail' },
  { sub: 'guard', name: '  a\u0001b ' + 'n'.repeat(200) }, { sub: 'handrail', wallGap: 5000, bracketSpacing: 5, wallSide: 'up', topProfile: 'oval', frame: 'gold' }, { sub: 'guard', bottomRail: 0 }, { sub: 'guard', bottomRail: 'yes' }, { sub: 'guard', infill: 'cable', fill: 'glass' }, { sub: 'guard', infill: 'weird', height: '1000' }, { sub: 'guard', height: NaN }, { sub: 'guard', infill: 'panel', postSpacing: 50 }];
for (const o of OBJS) P('cleanSpec', [o], R.cleanSpec);
const item = (o = {}) => ({ kind: 'type', name: 'It', uuid: 'abcdef12-3456-7890', type: { element: 'barrier', barrier: { subtype: 'guard', height: 1100, infill: 'panel', postSize: 70, postSpacing: 1800, railSize: 45, infillSize: 12, infillGap: 90, profile: 'round' } },
  source_attrs: { 'CC-RAILING-FRAME': 'steel', 'CC-RAILING-FILL': 'mesh', 'CC-RAILING-BOTTOM-RAIL': 'yes', 'CC-RAILING-KIND': 'handrail', 'CC-RAILING-TOP-PROFILE': 'rect' }, ...o });
const handItem = { kind: 'type', name: 'H', type: { element: 'barrier', barrier: { subtype: 'handrail', height: 920, railSize: 38, wallGap: 70, bracketSpacing: 1100, profile: 'round' } }, source_attrs: { 'CC-RAILING-WALL-SIDE': 'right', 'CC-RAILING-FRAME': 'timber' } };
for (const it of [item(), handItem, item({ kind: 'part' }), item({ type: { element: 'wall' } }), item({ type: { element: 'barrier', barrier: { subtype: 'nope', height: 1 } } }), item({ type: { element: 'barrier', barrier: { subtype: 'guard' } } }), null, 5, item({ source_attrs: 5 }), item({ source_attrs: { 'CC-RAILING-BOTTOM-RAIL': 'no' } }), item({ source_attrs: {} })]) P('railingTypeFromItem', [it], R.railingTypeFromItem);
for (const [s, n] of [[specs.guard, 'Renamed'], [specs.hand, 'Hand'], [specs.balustrade, undefined], [specs.bad, 'x'], [specs.mesh, ''], [{ sub: 'guard' }, 'Plain']]) P('railingTypeItem', [s, n], R.railingTypeItem);
const paths = { straight: [[0, 0, 0], [3000, 0, 0]], bent: [[0, 0, 0], [2000, 0, 300], [2000, 1500, 300]], tiny: [[0, 0, 0], [0.5, 0, 0], [3000, 0, 100], [3000.5, 0, 100], [3000, 2400, 100]], one: [[0, 0, 0]], empty: [], short: [[0, 0, 0], [150, 0, 0]], diag: [[0, 0, 0], [1234.5, 777.7, 90], [3000, 100, -50]], zero: [[0, 0, 0], [0, 0, 500]] };
for (const [k, s] of Object.entries(specs)) { if (k === 'bad') continue; for (const [pk, p] of Object.entries(paths)) { const sp = R.cleanSpec(s); P('typedRailingParts', [p, sp], R.typedRailingParts); P('planSymbol', [p.map(([x, y]) => [x, y]), sp], R.planSymbol); } }
// ------------------------------------------------------------------------------------------------ the writer
const scenarios = [];
const sc = async (name, steps) => {
  const o = await B.runOp(name, base, (w) => {
    st = 1;
    const results = [];
    for (const s of steps) {
      try {
        let r;
        switch (s.fn) {
          case 'ensure': r = R.ensureRailingType(w, s.spec); break;
          case 'read': r = R.readRailingTypes(w).map((x) => ({ id: x.id, guid: x.guid, spec: x.spec })); break;
          case 'items': { const spec = R.cleanSpec(s.spec); const parts = R.typedRailingParts(s.path, spec); const prof = s.railProfile ? w.profile([[-20, -20], [20, -20], [20, 20], [-20, 20]]) : null; const items = R.typedRailingItems(w, parts, spec, prof); if (s.style) R.styleTyped(w, items, spec); r = items; break; }
          default: throw new Error('step ' + s.fn);
        }
        results.push({ ok: clean(r) ?? null });
      } catch (e) { results.push({ threw: String(e.message) }); }
    }
    return { results };
  });
  scenarios.push({ name, steps, op: o });
};
await sc('ensure', [{ fn: 'read' }, { fn: 'ensure', spec: specs.guard }, { fn: 'ensure', spec: specs.guard }, { fn: 'ensure', spec: { ...specs.guard, height: 1100 } }, { fn: 'ensure', spec: specs.hand }, { fn: 'ensure', spec: specs.rails }, { fn: 'ensure', spec: specs.bad }, { fn: 'read' }]);
const small = [[0, 0, 0], [1500, 0, 0], [1500, 900, 150]];
for (const [k, s] of Object.entries(specs)) { if (k === 'bad' || k === 'handLeft') continue; await sc('items-' + k, [{ fn: 'items', spec: s, path: small, style: true }, { fn: 'items', spec: s, path: paths.short, railProfile: true, style: true }, { fn: 'items', spec: s, path: paths.one }]); }
await sc('items-diag', [{ fn: 'items', spec: specs.balustrade, path: paths.diag, style: true }, { fn: 'items', spec: specs.hand, path: paths.diag, style: true }, { fn: 'items', spec: specs.cable, path: paths.zero }]);
const file = path.join(out, 'rail_types_oracle.json');
fs.writeFileSync(file, JSON.stringify({ pure, scenarios }));
console.log('bytes', fs.statSync(file).size, 'pure', pure.length, 'scenarios', scenarios.length);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))), Object.keys(s.op.changed).length);
