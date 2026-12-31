// The Node oracle for the section-line operations of res-sheets.js (placeElevationMarker, changeSectionLine with its name, jog points and
// ends, removeSectionLines with the callouts on the lines) and element-sheet.js setAxonAngles (BimCraft 0.17.0), on the base models of
// data/wall_write_bases_oracle.json. res-sheets.js is run from a copy whose local `op` runs the body in the writer given (no follow-ups).
//   node tests/section_lines_ops_oracle.mjs <data dir> <scratch dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, modWith } from './fp21b3_lib.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const out = process.argv[2], scratch = path.resolve(process.argv[3]); fs.mkdirSync(scratch, { recursive: true });
const bases = Object.fromEntries(Object.entries(JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info).map(([k, v]) => [k, v.text]));
const reroot = (src) => src.replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`).replace(/(from|import) '\.\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, '..', f)).href}'`);
const LINE = "const op = (fn) => (ed) => new ModelWriter(ed.W, ed.api, ed.mid).run(fn);";
let rs = fs.readFileSync(path.join(B.APP, 'res-sheets.js'), 'utf8');
if (!rs.includes(LINE)) throw new Error('res-sheets.js: the local op line changed');
fs.writeFileSync(path.join(scratch, '_rs_ops.mjs'), reroot(rs.replace(LINE, 'const op = (fn) => (w) => fn(w);')));
const RS = await import(pathToFileURL(path.join(scratch, '_rs_ops.mjs')).href);
const ES = await modWith(B, scratch, 'element-sheet.js', [], true);
const U = await B.imp('ifc-util.js');
const shown = (s) => ({ guid: s.guid, name: s.name, kind: s.kind, level: s.level, a: s.a, b: s.b, look: s.look, depth: s.depth, points: s.points ?? null, hidden: s.hidden === true });
const G = (c, k = 'bcdefghijklmnopqrstuv') => c + k;
const scenarios = [];
const sc = async (name, base, steps) => {
  const o = await B.runOp(name, bases[base], (w) => {
    const results = [];
    const level = w.api.GetLine(w.mid, U.ids(w.api, w.mid, 'IFCBUILDINGSTOREY')[0], false).GlobalId.value;
    const pj = U.ids(w.api, w.mid, 'IFCPROJECT')[0];
    for (const s of steps) {
      let r;
      try {
        switch (s.fn) {
          case 'place': r = { guid: RS.placeSectionLine({ ...s.spec, level })(w).guid }; break;
          case 'marker': r = { guid: RS.placeElevationMarker({ ...s.spec, level })(w).guid }; break;
          case 'change': r = RS.changeSectionLine(s.guid, s.ch)(w).ids.length; break;
          case 'remove': r = RS.removeSectionLines(s.guids)(w).ids.length; break;
          case 'pset': w.upsertPset(pj, s.name, s.rows); r = true; break;
          case 'sections': r = RS.readSectionLines(w).map(shown); break;
          case 'callouts': r = Object.keys(w.readPset(pj, 'CadCraft_CalloutViews') || {}).sort(); break;
          case 'axon': r = ES.setAxonAngles(s.id, s.changes)(w); break;
          case 'sheets': r = [...ES.readElementSheets(w).values()]; break;
          default: throw new Error('step ' + s.fn);
        }
        results.push({ ok: clean(r) ?? null });
      } catch (e) { results.push({ threw: String(e.message) }); }
    }
    return { results };
  });
  scenarios.push({ name, base, steps, op: o });
};
const place = (spec) => ({ fn: 'place', spec });
const callout = (id, parent) => ({ fn: 'pset', name: 'CadCraft_CalloutViews', rows: [[id, 'IFCTEXT', JSON.stringify({ name: id, parent, crop: [0, 0, 1000, 1000], scale: 0 })]] });
const g0 = G('0'), g1 = G('1'), g2 = G('2');
await sc('lines', 'open', [place({ guid: g0, a: [0, 0], b: [5000, 0], name: 'A' }), place({ guid: g1, kind: 'elevation', a: [0, 100], b: [900, 100], name: 'E' }), place({ guid: g2, a: [0, 500], b: [4000, 500] }), { fn: 'sections' },
  { fn: 'marker', spec: { guid: G('3'), at: [1000, 1000], toward: [1000, 3000] } }, { fn: 'marker', spec: { guid: G('3', 'xxxxxxxxxxxxxxxxxxxxx'), at: [0, 0], toward: [300, 400], name: 'Q' } }, { fn: 'marker', spec: { at: [0, 0], toward: [50, 0] } },
  { fn: 'marker', spec: { guid: G('3', 'yyyyyyyyyyyyyyyyyyyyy'), at: [10, 10], toward: [10, 10] } }, { fn: 'marker', spec: { guid: G('2', 'zzzzzzzzzzzzzzzzzzzzz'), at: [5, 5], toward: [5, 505], hidden: true } }, { fn: 'sections' },
  { fn: 'change', guid: g0, ch: { name: '  Bx  ' } }, { fn: 'change', guid: g1, ch: { name: 'N1', look: 'right', depth: 200 } }, { fn: 'change', guid: g0, ch: { name: 'ABCDEFGHIJKL', look: 'up', depth: -5 } }, { fn: 'change', guid: g2, ch: { a: [10, 20], b: [4000, 600], depth: 0 } },
  { fn: 'change', guid: g0, ch: { points: [[0, 0], [2000, 0], [2000, 400], [5000, 400]] } }, { fn: 'sections' }, { fn: 'change', guid: g0, ch: { points: null } }, { fn: 'sections' }, { fn: 'change', guid: g0, ch: { points: [[0, 0], [1000, 0], [1000, 400], [2000, 700]] } },
  { fn: 'change', guid: g0, ch: { points: 'x' } }, { fn: 'change', guid: g0, ch: { points: [[0, 0]] } }, { fn: 'change', guid: g0, ch: { points: [] } }, { fn: 'change', guid: g0, ch: { points: [[0, 0], [1000, 0], [1000, 400]] } }, { fn: 'change', guid: g0, ch: { points: [[0, 0], [1000, 0], [1000, 400]], name: 'K' } }, { fn: 'sections' },
  { fn: 'change', guid: 'nope', ch: {} }, { fn: 'change', guid: g0, ch: {} },
  callout('callout-1', 'section:' + g0), callout('callout-2', 'callout:callout-1'), callout('callout-3', 'section:' + g1), callout('callout-4', 'plan:abc'), { fn: 'callouts' }, { fn: 'remove', guids: [g0] }, { fn: 'callouts' }, { fn: 'sections' }, { fn: 'remove', guids: ['nope'] }, { fn: 'remove', guids: [] }, { fn: 'remove', guids: [g1, g2] }, { fn: 'callouts' }, { fn: 'sections' }]);
const rec = (o) => JSON.stringify({ only: ['a', 'b'], title: 'T', down: 30, round: 45, ...o });
await sc('axon', 'open', [{ fn: 'pset', name: 'CadCraft_ElementSheets', rows: [['es-1', 'IFCTEXT', rec({})], ['es-2', 'IFCTEXT', rec({ down: 10, round: -90, parts: false, axon: false })], ['bad', 'IFCTEXT', rec({})], ['es-3', 'IFCTEXT', 'x']] }, { fn: 'sheets' },
  { fn: 'axon', id: 'es-1', changes: { down: 60, round: 120 } }, { fn: 'sheets' }, { fn: 'axon', id: 'es-1', changes: { down: 200, round: -999 } }, { fn: 'axon', id: 'es-1', changes: {} }, { fn: 'axon', id: 'es-1', changes: { down: 'x', round: '15' } }, { fn: 'axon', id: 'es-2', changes: { down: 5 } }, { fn: 'sheets' },
  { fn: 'axon', id: 'es-9', changes: {} }, { fn: 'axon', id: 'bad', changes: {} }, { fn: 'axon', id: 'es-3', changes: {} }, { fn: 'sheets' }]);
const file = path.join(out, 'section_lines_ops_oracle.json');
fs.writeFileSync(file, JSON.stringify({ scenarios }));
console.log('bytes', fs.statSync(file).size);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw.slice(0, 40) : 'ok'))));
