// Oracle for ifc_plan.rs (ifc-link.js ifcLevels / ifcPlan / parents / kindTable / refIds, CadCraft 0.17.0):
//   node tests/oracle_js/ifc_link_oracle.mjs <0.17.0 app dir> <repo root> > tests/data/ifc_link_oracle.json
// Each IFC fixture of the repository is read without a boolean engine (as the Rust side does: NoSolidOps); the levels and, for each
// level and a few cut heights, the plan (entities, layers, report counts) are written. Long entity lists keep their count, a sum
// of coordinates and the first and last entity.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const ROOT = path.resolve(process.argv[3] || '.');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const { ifcLevels, ifcPlan, KINDS } = await imp('ifc-link.js');
const { IfcFile } = await imp('ifc/model.js');
const FIXTURES = [
  ['house', 'tests/golden/fixtures/bimcraft-house.ifc'],
  ['door', 'apps/bimcraft/bim/tests/data/fp19b1_e_base.ifc'],
  ['walls', 'apps/bimcraft/bim/tests/data/fp19f4_b_model.ifc'],
  ['sample', 'fuzz/seeds/detail_ifc_import/sample.ifc'],
  ['levels3', 'apps/bimcraft/bim/tests/data/fp21b3_base.ifc'],
];
const num = (v) => (Number.isFinite(v) ? v : String(v));
const ptsOf = (e) => (e.type === 'poly' ? e.pts.flatMap((p) => [p.x, p.y, p.b]) : e.type === 'line' ? [e.x1, e.y1, e.x2, e.y2] : [e.cx, e.cy, e.r, e.a0, e.a1]);
const sum = (es) => es.reduce((s, e) => s + ptsOf(e).reduce((a, b) => a + b, 0), 0);
const kindsOf = (es) => { const m = {}; for (const e of es) { const k = e.type + ':' + e.layer; m[k] = (m[k] || 0) + 1; } return m; };
const out = { kinds: KINDS.map(([k, c, cls]) => [k, c, cls]), fixtures: {} };
for (const [name, rel] of FIXTURES) {
  const bytes = new Uint8Array(fs.readFileSync(path.join(ROOT, rel)));
  const levels = ifcLevels(bytes);
  const fx = { path: rel, levels: levels.map((l) => ({ ...l, id: l.id })), plans: [] };
  const variants = [];
  for (const l of levels.slice(0, 4)) { variants.push({ level: l.name }); }
  variants.push({ level: levels[0]?.name, cutHeight: 600 }, { level: levels[0]?.name, cutHeight: 2400, below: false }, { level: 'no such level', elevation: levels[levels.length - 1]?.elevation ?? 0 }, {});
  for (const opt of variants) {
    const r = await ifcPlan(bytes, opt);
    const es = r.entities;
    const rep = r.report;
    const keep = es.length <= 40 ? es : [...es.slice(0, 12), ...es.slice(-12)];
    fx.plans.push({ opt, count: es.length, sum: sum(es), kinds: kindsOf(es), entities: keep, layers: r.layers, levelElevation: r.levelElevation, meta: r.meta,
      report: { level: rep.level, levelMoved: rep.levelMoved, elements: rep.elements, byKind: rep.byKind, noShape: rep.noShape, triangles: rep.triangles, bounds: rep.bounds, openings: rep.openings, notes: rep.notes } });
  }
  out.fixtures[name] = fx;
}
// not an IFC file
const errs = {};
for (const [k, b] of [['text', 'hello'], ['noproject', 'ISO-10303-21;\nHEADER;\nFILE_SCHEMA((\'IFC4\'));\nENDSEC;\nDATA;\n#1=IFCWALL($,$,$,$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n'], ['empty', '']]) {
  try { ifcLevels(new TextEncoder().encode(b)); errs[k] = 'ok'; } catch (e) { errs[k] = { code: e.code, message: e.message }; }
}
out.errors = errs;
console.log(JSON.stringify(out));
