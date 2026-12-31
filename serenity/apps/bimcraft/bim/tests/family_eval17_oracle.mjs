// Node oracle for family-model.js 0.17.0 evaluateFamily where it reads size tables: parameters read from a row (exact, lower, higher, between,
// words, no row, blank, cycles) and formulas and hotspots that call lookup().
//   node tests/family_eval17_oracle.mjs <out-json> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3] || '.'), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const M = await imp('family-model.js');
const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
const pipe = { name: 'Pipe', columns: [{ key: 'DN', kind: 'number' }, { key: 'OD', kind: 'length' }, { key: 'Spec', kind: 'words' }, { key: 'T', kind: 'length' }],
  rows: [[15, 21.3, 'A', 2], [20, 26.9, 'B', null], [25, 33.7, 'C', 3.2], [40, 48.3, 'C', 3.6]] };
const cls = { name: 'Class', columns: [{ key: 'Spec', kind: 'words' }, { key: 'DN', kind: 'number' }, { key: 'Bolts', kind: 'number' }], rows: [['A', 15, 4], ['A', 25, 8], ['B', 15, 6], ['B', 25, 12]] };
const look = (o = {}) => ({ table: 'Pipe', read: 'OD', keys: [{ col: 'DN', param: 'DN' }], match: 'exact', ...o });
const base = (params, extra = {}) => ({ format: 'cadcraft-family', version: 1, key: 'fam-test', name: 'Test', kind: 'generic', host: 'none', tables: [pipe, cls],
  params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'Sp', kind: 'text', value: 'A' }, ...params],
  solids: [{ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: '100', y1: '100', z1: '100' }], booleans: [], ...extra });
const cases = [];
const E = (name, recipe, values = {}, ctx = {}) => {
  const r = M.readFamily(recipe);
  if (!r.ok) { cases.push({ name, recipe: clean(recipe), values, ctx, readErrors: clean(r.errors) }); return; }
  const ev = M.evaluateFamily(r.family, values, ctx);
  cases.push({ name, recipe: clean(recipe), values, ctx, out: ev.ok ? { ok: true, values: clean(ev.values), texts: clean(ev.texts), notes: clean(ev.notes), hotspots: clean(ev.hotspots) } : { ok: false, error: clean(ev.error) } });
};
const OD = (o) => ({ key: 'OD', kind: 'length', value: 7, lookup: look(o) });
for (const dn of [15, 20, 25, 40, 17, 5, 100, 15.0000001, 0, -1]) {
  E('exact ' + dn, base([OD()]), { DN: dn });
  E('lower ' + dn, base([OD({ match: 'lower' })]), { DN: dn });
  E('higher ' + dn, base([OD({ match: 'higher' })]), { DN: dn });
  E('between ' + dn, base([OD({ match: 'between' })]), { DN: dn });
  E('blank cell ' + dn, base([OD({ read: 'T', match: 'between' })]), { DN: dn });
}
E('words read', base([{ key: 'Sp2', kind: 'text', value: 'z', lookup: look({ read: 'Spec' }) }]), { DN: 25 });
E('words read miss', base([{ key: 'Sp2', kind: 'text', value: 'z', lookup: look({ read: 'Spec' }) }]), { DN: 26 });
E('word key', base([{ key: 'Bo', kind: 'number', value: 1, lookup: { table: 'Class', read: 'Bolts', keys: [{ col: 'Spec', param: 'Sp' }, { col: 'DN', param: 'DN' }], match: 'exact' } }]), { DN: 25, Sp: 'B' });
E('word key lower', base([{ key: 'Bo', kind: 'number', value: 1, lookup: { table: 'Class', read: 'Bolts', keys: [{ col: 'Spec', param: 'Sp' }, { col: 'DN', param: 'DN' }], match: 'lower' } }]), { DN: 30, Sp: 'A' });
E('word key unknown word', base([{ key: 'Bo', kind: 'number', value: 1, lookup: { table: 'Class', read: 'Bolts', keys: [{ col: 'Spec', param: 'Sp' }, { col: 'DN', param: 'DN' }], match: 'exact' } }]), { DN: 25, Sp: 'Z' });
E('driven key', base([{ key: 'D2', kind: 'number', value: 1, formula: 'DN + 5' }, OD({ keys: [{ col: 'DN', param: 'D2' }] })]), { DN: 15 });
E('chain', base([OD(), { key: 'W', kind: 'length', value: 1, formula: 'OD * 2' }]), { DN: 25 });
E('lookup after formula order', base([{ key: 'W', kind: 'length', value: 1, formula: 'OD * 2' }, OD()]), { DN: 25 });
E('cycle', base([{ key: 'A', kind: 'number', value: 1, lookup: look({ read: 'DN', keys: [{ col: 'DN', param: 'B' }] }) }, { key: 'B', kind: 'number', value: 1, lookup: look({ read: 'DN', keys: [{ col: 'DN', param: 'A' }] }) }]));
E('cycle with formula', base([{ key: 'A', kind: 'number', value: 1, lookup: look({ read: 'DN', keys: [{ col: 'DN', param: 'B' }] }) }, { key: 'B', kind: 'number', value: 1, formula: 'A + 1' }]));
E('no table now', base([OD()], { tables: [cls] }));
for (const [n, f, v] of [['formula exact', 'lookup("Pipe","OD",DN)', 25], ['formula miss', 'lookup("Pipe","OD",DN)', 26], ['formula lower', 'lookup("Pipe","OD",DN,"lower")', 30], ['formula between', 'lookup("Pipe","OD",DN,"between")', 22.5], ['formula above', 'lookup("Pipe","OD",DN,"between")', 50], ['formula below', 'lookup("Pipe","OD",DN,"lower")', 3],
  ['formula arithmetic', '2 * lookup("Pipe","OD",DN + 5) + 1', 15], ['formula words key', 'lookup("Class","Bolts",Sp,DN)', 25], ['formula quoted word', 'lookup("Class","Bolts","B",DN)', 15], ['formula nested', 'lookup("Pipe","OD",lookup("Pipe","DN",DN))', 20],
  ['formula blank', 'lookup("Pipe","T",DN)', 20], ['formula words column', 'lookup("Pipe","Spec",DN)', 20], ['formula in if', 'if(lookup("Pipe","OD",DN) > 30, 1, 2)', 25]])
  E(n, base([{ key: 'X', kind: 'length', value: 3, formula: f }]), { DN: v });
E('formula default kept', base([{ key: 'X', kind: 'length', value: 3, formula: 'lookup("Pipe","OD",DN)' }, { key: 'Y', kind: 'length', value: 1, formula: 'X * 2' }]), { DN: 26 });
E('hotspot lookup', base([{ key: 'W', kind: 'length', value: 100 }], { hotspots: [{ id: 'h1', kind: 'point', axis: 'x', drives: 'W', at: ['lookup("Pipe","OD",DN)', '0', '0'] }] }), { DN: 25 });
E('hotspot lookup miss', base([{ key: 'W', kind: 'length', value: 100 }], { hotspots: [{ id: 'h1', kind: 'point', axis: 'x', drives: 'W', at: ['lookup("Pipe","OD",DN)', '0', '0'] }] }), { DN: 26 });
E('hotspot edge', base([{ key: 'W', kind: 'length', value: 100 }], { hotspots: [{ id: 'h1', kind: 'edge', axis: 'x', drives: 'W', at: ['0', '0', '0'], to: ['lookup("Pipe","OD",DN)', '1', '2'] }] }), { DN: 20 });
E('size values ignore driven', base([OD()]), { DN: 25, OD: 999 });
E('integer lookup', base([{ key: 'N', kind: 'integer', value: 1, lookup: look({ read: 'OD' }) }]), { DN: 25 });
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));
console.log(cases.length, 'cases', cases.filter((c) => c.out?.ok).length, 'ok', cases.filter((c) => c.readErrors).length, 'unreadable');
