// The Node oracle for res-railing.js (BimCraft 0.17.0): drawn railings (the square railing, a railing built to a railing type, a drawn profile for the
// rail): placeRailing, changeRailing, readRailings, specOfRailing, moveRailingIn, xformRailingIn, syncRailings, removeRailings. A scratch copy of the module
// has its `op` made the identity, so each step runs the BODY of the op inside the one change a scenario is. The `open` base of
// data/wall_write_bases_oracle.json; GlobalIds come from a seeded stream (mulberry32, seed 1) the Rust side draws the same way.
//   node tests/res_railing_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean } from './wall_e_common.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const scratch = process.argv[3]; fs.mkdirSync(scratch, { recursive: true });
const abs = (f) => pathToFileURL(path.join(B.APP, f)).href;
const src = fs.readFileSync(path.join(B.APP, 'res-railing.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${abs(f)}'`)
  .replace('const op = (fn) => (ed) => new ModelWriter(ed.W, ed.api, ed.mid).run(fn);', 'const op = (fn) => fn;');
if (!src.includes('const op = (fn) => fn;')) throw new Error('op not replaced');
const copy = path.join(scratch, '_bare_res-railing.js'); fs.writeFileSync(copy, src);
const RR = await import(pathToFileURL(path.resolve(copy)).href);
const LV = await B.imp('model-levels.js'), ST = await B.imp('struct-types.js'), RT = await B.imp('rail-types.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info.open;
const levels = (await (async () => { const ed = await B.load(base.text); const w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid); return LV.readLevels(w).map((l) => l.guid); })());
const profileId = await (async () => { const ed = await B.load(base.text); const w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid); return ST.memberProfiles(w)[0].id; })();
const GLASS = { sub: 'balustrade', name: 'Glass', infill: 'panel', fill: 'glass', frame: 'stainless', topProfile: 'round', postSpacing: 1200, bottomRail: false, height: 1050 };
const HAND = { sub: 'handrail', name: 'Hand', wallGap: 60, bracketSpacing: 900 };
const view = (r) => ({ guid: r.guid, level: r.level, points: r.points, height: r.height, base: r.base, kind: r.kind, profileId: r.profileId, spec: r.spec, typeId: r.typeId, gap: r.gap ?? null, hasStorey: r.storey !== null });
const scenarios = [];
const sc = async (name, steps) => {
  const o = await B.runOp(name, base.text, (w) => {
    st = 1;
    const results = [];
    const gOf = (ref) => results[ref]?.ok?.guid;
    for (const s of steps) {
      try {
        let r;
        switch (s.fn) {
          case 'place': { const x = RR.placeRailing({ ...s.spec, level: s.levelGuid ?? levels[s.level ?? 0] })(w); r = { id: x.id, guid: [...x.made.keys()][0] }; break; }
          case 'read': r = RR.readRailings(w).map(view); break;
          case 'change': r = { id: RR.changeRailing(gOf(s.ref), s.ch)(w).id }; break;
          case 'move': r = RR.moveRailingIn(w, gOf(s.ref), s.dx, s.dy); break;
          case 'xform': r = RR.xformRailingIn(w, gOf(s.ref), { pt: (p) => [-p[0] + 100, p[1] * 2] }, s.newGuid ?? null); break;
          case 'sync': r = RR.syncRailings(w); break;
          case 'remove': r = RR.removeRailings(s.refs.map(gOf))(w); break;
          case 'specOf': r = RR.specOfRailing(RR.readRailings(w).find((x) => x.guid === gOf(s.ref)), s.name ?? ''); break;
          default: throw new Error('step ' + s.fn);
        }
        results.push({ ok: clean(r) ?? null });
      } catch (e) { results.push({ threw: String(e.message) }); }
    }
    return { results };
  });
  scenarios.push({ name, steps, op: o });
};
const PL = (o = {}, x = {}) => ({ fn: 'place', spec: { points: [[0, 0], [900, 0], [900, 500]], ...o }, ...x });
const CH = (ref, ch) => ({ fn: 'change', ref, ch });
const RD = { fn: 'read' };
await sc('square', [PL(), RD, PL({ kind: 'handrail', height: 900, base: 150 }), PL({ gap: 80, points: [[0, 0], [600, 0]] }), PL({ points: [[0, 0]] }), PL({ height: 100 }), PL({}, { levelGuid: 'no-such-level' }), PL({ points: [[0, 0], [0.5, 0], [700, 0]] }), RD]);
await sc('typed', [PL({ type: GLASS }), PL({ type: GLASS, points: [[0, 0], [700, 0]] }), PL({ type: HAND, points: [[0, 0], [1000, 300]] }), PL({ type: { sub: 'nope' } }), RD]);
await sc('change', [PL(), CH(0, { height: 1200, base: 100 }), CH(0, { points: [[0, 0], [800, 0]] }), CH(0, { kind: 'handrail' }), CH(0, { height: 100 }), CH(0, { height: 'x' }), CH(0, { base: 'x', points: [[1, 2]] }), CH(0, {}), RD, CH(99, { height: 1000 })]);
await sc('change-type', [PL(), CH(0, { type: GLASS }), RD, CH(0, { spec: { infill: 'mesh', postSpacing: 900 } }), RD, CH(0, { type: HAND }), CH(0, { type: { sub: 'nope' } }), CH(0, { type: null }), RD, CH(0, { saveAs: 'My rail' }), RD, CH(0, { saveAs: 'My rail', kind: 'handrail' }), { fn: 'specOf', ref: 0, name: 'Other' }, { fn: 'specOf', ref: 0 }]);
await sc('profile', [PL({ profileId }), RD, PL({ profileId, type: GLASS }), CH(0, { profileId: '' }), CH(0, { profileId: 'nope' }), CH(1, { profileId: 'gone-too' }), RD, { fn: 'sync' }, CH(0, { profileId }), { fn: 'sync' }, RD]);
await sc('move-xform-remove', [PL(), PL({ type: GLASS, points: [[0, 0], [700, 0]] }), { fn: 'move', ref: 0, dx: 300, dy: -200 }, { fn: 'xform', ref: 0 }, { fn: 'xform', ref: 1, newGuid: 'COPYGUID0000000000001A' }, { fn: 'xform', ref: 1, newGuid: 'COPYGUID0000000000002A' }, RD, { fn: 'remove', refs: [0] }, { fn: 'remove', refs: [] }, RD, { fn: 'move', ref: 0, dx: 1, dy: 1 }]);
const file = path.join(out, 'res_railing_oracle.json');
fs.writeFileSync(file, JSON.stringify({ levels, profileId, scenarios }));
console.log('bytes', fs.statSync(file).size, 'profile', profileId);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))), Object.keys(s.op.changed).length);
