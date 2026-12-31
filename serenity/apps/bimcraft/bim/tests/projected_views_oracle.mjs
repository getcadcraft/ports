// The Node oracle for projected-views.js and the section-line half of res-sheets.js (BimCraft 0.17.0): readSectionLines (kind, jog points, hidden),
// sectionDir, placeSectionLineIn (an elevation marker, a jogged line, a hidden line), readOwnProjectedView, readProjectedView (with the template a view
// follows), setProjectedIn and projectedBox. Each scenario runs its steps in ONE change on a copy of a base model of data/wall_write_bases_oracle.json
// and records what every step returned or threw and every line that changed.
//   node tests/projected_views_oracle.mjs <data dir> <scratch dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith } from './fp21b3_lib.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const out = process.argv[2], scratch = path.resolve(process.argv[3]); fs.mkdirSync(scratch, { recursive: true });
const bases = Object.fromEntries(Object.entries(JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info).map(([k, v]) => [k, v.text]));
const PV = await modWith(B, scratch, 'projected-views.js', [], true);
const RS = await B.imp('res-sheets.js'), U = await B.imp('ifc-util.js'), SJ = await B.imp('section-jog.js');
const G = (c) => c + 'bcdefghijklmnopqrstuv';   // a valid section key: first character 0-3, then 21 more
const S = [G('0'), G('1'), G('2'), G('3'), '3abcdefghijklmnopqrst_$', '4abcdefghijklmnopqrstu'];;
const shown = (s) => ({ guid: s.guid, name: s.name, kind: s.kind, level: s.level, a: s.a, b: s.b, look: s.look, depth: s.depth, points: s.points ?? null, hidden: s.hidden === true });
const dirOf = (sl) => { const d = RS.sectionDir(sl); return { o: d.o, dir: d.dir, u: d.u }; };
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
          case 'place': r = { guid: RS.placeSectionLineIn(w, { ...s.spec, level }).guid }; break;
          case 'pset': w.upsertPset(pj, s.name, s.rows); r = true; break;
          case 'sections': r = RS.readSectionLines(w).map(shown); break;
          case 'dir': r = RS.readSectionLines(w).map(dirOf); break;
          case 'own': r = PV.readOwnProjectedView(w, s.key); break;
          case 'read': r = PV.readProjectedView(w, s.key); break;
          case 'set': r = PV.setProjectedIn(w, s.key, s.changes); break;
          case 'box': r = PV.projectedBox(s.view); break;
          case 'only': r = PV.cleanOnly(s.only, s.overall); break;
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
const rec = (o) => JSON.stringify({ version: 1, detail: 'coarse', scale: 0, crop: null, ...o });
const T = (name, settings, kind = 'section') => ({ fn: 'pset', name: 'CadCraft_KindTemplates', rows: [[name, 'IFCTEXT', JSON.stringify({ kind, settings })]] });
const sections = [place({ guid: S[0], a: [0, 0], b: [5000, 0], look: 'left', depth: 3000 }), place({ guid: S[1], name: 'B', a: [0, 2000], b: [6000, 2500], look: 'right', points: [[0, 2000], [3000, 2000], [3000, 2500], [6000, 2500]] }), place({ guid: S[2], name: 'C', a: [0, 4000], b: [0, 9000], hidden: true }),
  place({ guid: S[3], kind: 'elevation', a: [2000, -500], b: [3000, -500], look: 'left', points: [[2000, -500], [2500, -500], [2500, -400], [3000, -400]] }), place({ guid: '2abcdefghijklmnopqrstu', kind: 'elevation', a: [100, 100], b: [900, 100], name: '' }), place({ guid: '0aaaaaaaaaaaaaaaaaaaaa', kind: 'elevation', name: 'N', a: [100, 100], b: [900, 100] }),
  place({ guid: '0bbbbbbbbbbbbbbbbbbbbb', a: [0, 0], b: [50, 0] }), place({ guid: '0ccccccccccccccccccccc', points: [[0, 0], [1000, 0], [1000, 500], [3000, 600]], a: [0, 0], b: [3000, 600] }), place({ guid: '0ddddddddddddddddddddd', points: [[0, 0], [1000, 0], [1000, 500]], a: [0, 0], b: [1000, 500] })];
await sc('sections', 'open', [...sections, { fn: 'sections' }, { fn: 'dir' },
  { fn: 'pset', name: 'CadCraft_SectionLine', rows: [] }]);
const keyed = (k) => ({ fn: 'own', key: k });
const A = 'section:' + S[0], Bk = 'section:' + S[1], N = 'elevation:north';
await sc('records', 'open', [sections[0], sections[1], sections[2],
  ...[A, Bk, N, 'elevation:up', 'section:' + S[5], 'section:' + S[4], 'nope', '', 'section:' + 'x'.repeat(22)].map((k) => ({ fn: 'own', key: k })), ...[A, N].map((k) => ({ fn: 'read', key: k })),
  { fn: 'set', key: A, changes: { detail: 'fine', scale: 50, crop: [0, 0, 1000, 800] } }, { fn: 'own', key: A }, { fn: 'read', key: A },
  { fn: 'set', key: A, changes: { cutPriority: false, floodLine: false, depthCue: { near: 0, far: 4000, faint: 25 }, noSheetRef: true, display: { byElement: { abc: { halftone: true, seeThrough: 40 } }, byCategory: { IfcWall: { halftone: true } } } } },
  { fn: 'own', key: A }, { fn: 'set', key: A, changes: { phase: 'demo', pale: true, designChoice: { 'set-1': 'Option B', bad: '', n: 5 }, only: ['g1', '', 5, 'g2'], overall: true } }, { fn: 'own', key: A }, { fn: 'read', key: A },
  { fn: 'set', key: A, changes: { phase: 'all', pale: true, depthCue: { on: false }, only: [], overall: true, display: {}, designChoice: {} } }, { fn: 'own', key: A },
  { fn: 'set', key: A, changes: { detail: 'medium', depthCue: { near: 5, far: 1, faint: 30 } } }, { fn: 'own', key: A },
  { fn: 'set', key: N, changes: { scale: 100 } }, { fn: 'set', key: 'elevation:east', changes: {} }, { fn: 'set', key: Bk, changes: { crop: null } },
  { fn: 'set', key: A, changes: { detail: 'huge' } }, { fn: 'set', key: A, changes: { scale: -1 } }, { fn: 'set', key: A, changes: { scale: 10001 } }, { fn: 'set', key: A, changes: { scale: '5' } }, { fn: 'set', key: A, changes: { crop: [0, 0, 0, 5] } }, { fn: 'set', key: A, changes: { crop: [0, 0, 5] } }, { fn: 'set', key: A, changes: { crop: 'x' } },
  { fn: 'set', key: A, changes: { version: 2 } }, { fn: 'set', key: A, changes: { version: 1, scale: 7 } }, { fn: 'set', key: 'section:' + S[4], changes: {} }, { fn: 'set', key: 'section:' + S[5], changes: {} }, { fn: 'set', key: 'bad', changes: {} },
  { fn: 'pset', name: 'CadCraft_ProjectedViews', rows: [['elevation:south', 'IFCTEXT', 'not json']] }, { fn: 'own', key: 'elevation:south' }, { fn: 'set', key: A, changes: { scale: 3 } }, { fn: 'read', key: 'elevation:south' },
  { fn: 'pset', name: 'CadCraft_ProjectedViews', rows: [['elevation:south', 'IFCTEXT', rec({ version: 2 })]] }, { fn: 'own', key: 'elevation:south' }, { fn: 'set', key: A, changes: { scale: 4 } },
  { fn: 'pset', name: 'CadCraft_ProjectedViews', rows: [['elevation:south', 'IFCTEXT', rec({ scale: 20, phase: 'result', pale: true, depthCue: { near: 1, far: 9, faint: 50 }, extra: 'kept', designChoice: { s: 'o' }, only: ['a'] })]] }, { fn: 'own', key: 'elevation:south' },
  { fn: 'pset', name: 'CadCraft_ProjectedViews', rows: [['elevation:south', 'IFCTEXT', '']] }, { fn: 'own', key: 'elevation:south' }, { fn: 'set', key: A, changes: { scale: 5 } },
  { fn: 'pset', name: 'CadCraft_ProjectedViews', rows: [['weird-key', 'IFCTEXT', rec({})]] }, { fn: 'own', key: A }, { fn: 'set', key: A, changes: { scale: 6 } },
  ...[{ crop: [1, 2, 3, 4] }, { crop: null }, {}].map((view) => ({ fn: 'box', view })), { fn: 'only', only: ['a', 'b'], overall: true }, { fn: 'only', only: ['a'], overall: 'yes' }, { fn: 'only', only: 'a' }, { fn: 'only', only: [] }]);
await sc('templates', 'open', [sections[0], sections[3], T('T1', { detail: 'fine', scale: 100, crop: [1, 2, 30, 40], cutPriority: false, depthCue: { near: 0, far: 5000, faint: 30 }, noSheetRef: true, phase: { view: 'demo', pale: true }, display: { byCategory: { IfcWall: { halftone: true } } }, designChoice: { s: 'o' } }),
  T('T2', { detail: 'medium', scale: 20 }, 'elevation'), T('T3', { detail: 'coarse' }, 'rcp'),
  { fn: 'pset', name: 'CadCraft_ViewTemplateRefs', rows: [[A, 'IFCTEXT', 'T1'], [N, 'IFCTEXT', 'T2'], ['elevation:south', 'IFCTEXT', 'T3'], ['elevation:west', 'IFCTEXT', 'Gone']] },
  ...[A, N, 'elevation:south', 'elevation:west', 'elevation:east', Bk].map((key) => ({ fn: 'read', key })),
  { fn: 'set', key: A, changes: { scale: 70, display: { byElement: { z: { halftone: true } } } } }, { fn: 'read', key: A }, { fn: 'own', key: A },
  { fn: 'pset', name: 'CadCraft_ProjectedViews', rows: [[A, 'IFCTEXT', 'broken']] }, { fn: 'read', key: A }]);
const file = path.join(out, 'projected_views_oracle.json');
fs.writeFileSync(file, JSON.stringify({ scenarios }));
console.log('bytes', fs.statSync(file).size);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw.slice(0, 40) : 'ok'))));
