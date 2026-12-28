// The Node oracle for the representation sub-contexts the writer makes when a file lacks them (ifc-place.js contexts(), BimCraft 0.17.0).
// Writes tests/data/writer_subcontext_oracle.json:  node tests/writer_subcontext_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const text = B.fixtures.adoptFixture();   // Body and Axis sub-contexts, no FootPrint
const ops = [];
for (const key of ['body', 'foot', 'axis', 'other']) ops.push(await B.runOp('ctx-' + key, text, (w) => ({ ctx: w.ctxOf(key) }), { key }));
ops.push(await B.runOp('ctx-foot-twice', text, (w) => ({ a: w.ctxOf('foot'), b: w.ctxOf('foot') }), {}));
fs.writeFileSync(path.join(process.argv[2], 'writer_subcontext_oracle.json'), JSON.stringify({ text, ops }));
console.log('ok', ops.length);
