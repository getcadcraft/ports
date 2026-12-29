// Node oracle for the UK section names of struct-types.js (BimCraft 0.17.0): the families, names, findSection spellings and member specs
// that the b3 oracle (fp21b3_cols_oracle.mjs) left out.
//   node tests/fp21b5_uk_oracle.mjs <out-dir with fp21b3_base.ifc> <scratch dir> <bimcraft-0.17.0 release folder>   > tests/data/fp21b5_uk_oracle.json
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8');
const ST = await B.imp('struct-types.js');
const out = { pure: {} };
const UK = ['UB', 'UC', 'PFC', 'EA', 'UEA', 'SHS', 'RHS', 'CHS', 'CFSHS', 'CFRHS', 'CFCHS'];
out.pure.names = Object.fromEntries(UK.map((f) => { const n = ST.sectionNames(f); return [f, { n: n.length, first: n[0], last: n.at(-1), mid: n[n.length >> 1], all: n.length }]; }));
const names = ['UC203x203x46', '203x203x46UC', '203x203x46 UC', 'UB305x165x40', '305×165×40UB', 'L100x100x10', 'L100x75x8', 'L100X100X10.0', 'SHS100x5', 'HFSHS100x5', 'CFSHS100x5', 'RHS200x100x8', 'HFRHS200x100x8',
  '200x100x8RHS', 'CHS114.3x6.3', 'EA', 'EA100x100x10', 'EA100x100x10.0', 'UEA100x75x8', 'PFC200x75x23', 'UB', '305X165X40 UB', 'SHS100X100X5', 'SHS100X5.0', 'RHS200X100X8.0', 'CFSHS50X3', 'CFCHS48.3x3', 'HFCHS88.9x5', 'ub305x165x40', 'UB305x165x41', '100x100x10 EA', '254x146x31 UB', 'UB254x146x31', 'W12X26'];
out.pure.records = names.map((n) => [n, clean(ST.sectionRecord(n))]);
const sp = (s, w) => { try { return clean(ST.memberSpec(s, w)); } catch (e) { return { threw: thrown(e) }; } };
const specs = ['UB305x165x40', 'PFC200x75x23', 'SHS100x5', 'SHS100x100x5.0', 'CHS114.3x6.3', 'RHS200x100x8', 'EA100x100x10', 'UEA100x75x8', 'UC203x203x46', 'CFSHS50x3', 'CFRHS50x25x2.0', 'CFCHS48.3x3', 'UB999x1x1'].map((section) => ({ shape: 'steel', section }));
const ed0 = await B.load(text), w0 = new B.ModelWriter(B.WebIFC, ed0.api, ed0.mid);
out.pure.specs = specs.map((s) => {
  const r = { s: clean(s), noW: sp(s, null), withW: sp(s, w0) };
  try { const spec = ST.memberSpec(s, w0); r.loops = clean(ST.sectionLoops(spec)); r.key = spec.profile ? ST.profileKey(spec.profile) : null; } catch (e) { r.loops = null; }
  return r;
});
process.stdout.write(JSON.stringify(out));
