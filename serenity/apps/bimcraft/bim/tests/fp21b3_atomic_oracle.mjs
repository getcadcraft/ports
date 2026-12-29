// Node oracle for model-write.js atomic() (BimCraft 0.17.0): how many IfcCartesianPoint lines the model has after each of several multi-run changes.
//   node tests/fp21b3_atomic_oracle.mjs <out-dir> <release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot } from './fp21b3_lib.mjs';
const OUT = process.argv[2], B = await boot(process.argv[3]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8');
const MW = await B.imp('model-write.js');
const count = (ed) => { const w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid); return w.api.GetLineIDsWithType(ed.mid, B.WebIFC.IFCCARTESIANPOINT).size(); };
const out = [];
const run = async (name, f) => {
  const ed = await B.load(text), before = count(ed), w = () => new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
  let threw = null;
  try { MW.atomic(ed.api, () => f(w)); } catch (e) { threw = String(e.message); }
  out.push({ name, threw, delta: count(ed) - before });
};
const pt = (w) => w.run((x) => x.make('IFCCARTESIANPOINT', [1, 2, 3]));
await run('ok', (w) => { pt(w()); pt(w()); });
await run('fail after two runs', (w) => { pt(w()); pt(w()); throw new Error('boom'); });
await run('fail inside a run', (w) => { pt(w()); w().run((x) => { x.make('IFCCARTESIANPOINT', [4, 5, 6]); throw new Error('inner'); }); });
await run('nested ok then outer fail', (w) => { MW.atomic(w().api, () => { pt(w()); }); pt(w()); throw new Error('outer'); });
await run('nested fail caught', (w) => { pt(w()); try { MW.atomic(w().api, () => { pt(w()); throw new Error('n'); }); } catch (e) { /* kept going */ } pt(w()); });
await run('nested fail uncaught', (w) => { MW.atomic(w().api, () => { pt(w()); pt(w()); }); MW.atomic(w().api, () => { pt(w()); throw new Error('n2'); }); });
fs.writeFileSync(path.join(OUT, 'fp21b3_atomic_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out));
