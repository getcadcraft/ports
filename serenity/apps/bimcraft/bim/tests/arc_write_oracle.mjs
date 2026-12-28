// The Node oracle for arcAxisCurve / profileCurve of model-arcs.js and headBody of head-body.js (BimCraft 0.17.0).
// Writes <out-dir>/arc_write_oracle.json.
//   node tests/arc_write_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const A = await B.imp('model-arcs.js'), HB = await B.imp('head-body.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = B.fixtures.adoptFixture();
const texts = { v4: base };
const v2 = base.replace(/FILE_SCHEMA\(\('IFC4'\)\)/, "FILE_SCHEMA(('IFC2X3'))");
if (v2 !== base) { try { const ed = await B.load(v2); texts.v23 = v2; void ed; } catch (e) { /* not loadable */ } }
const ops = [];
const walls = [{ a: [0, 0], b: [5000, 0], bulge: 0.2 }, { a: [1000, 500], b: [1000, 4500], bulge: -0.5 }, { a: [0, 0], b: [3000, 3000], bulge: 0.9 }, { a: [0, 0], b: [5000, 0], bulge: 0 }, { a: [200, 100], b: [-4000, 2500], bulge: -0.05 }, { a: [0, 0], b: [0, 0], bulge: 0.3 }];
for (const t of Object.keys(texts)) for (const [i, wl] of walls.entries()) ops.push(await B.runOp(`arcAxisCurve-${t}-${i}`, texts[t], (w) => ({ id: A.arcAxisCurve(w, wl) }), { text: t, wall: wl }));
const profs = [[[0, 0], [1000, 0], [1000, 800], [0, 800]], [[0, 0], [1000, 0], [1000, 800, 0.5], [0, 800]], [[0, 0, 1], [1000, 0, 1]], [[0, 0], [1000, 0, -0.3], [1000, 800], [0, 800, 0.2]], [[0, 0, 0.5], [100, 0, 0.5], [100, 100], [0, 100]]];
for (const t of Object.keys(texts)) for (const [i, p] of profs.entries()) ops.push(await B.runOp(`profileCurve-${t}-${i}`, texts[t], (w) => ({ id: A.profileCurve(w, p) }), { text: t, pts: p }));
const heads = [null, { kind: 'flat' }, { kind: 'arch', rise: 300 }, { kind: 'halfround' }, { kind: 'rounded', radius: 150 }, { kind: 'circle' }, { kind: 'outline', pts: [[0, 0], [900, 0], [900, 1200, 0.4], [0, 1200]] }];
for (const t of Object.keys(texts)) for (const [i, h] of heads.entries()) for (const [wd, ht, dp] of [[1000, 1000, 150], [900, 1500, 50]]) ops.push(await B.runOp(`headBody-${t}-${i}-${wd}`, texts[t], (w) => ({ id: HB.headBody(w, h, wd, ht, dp) }), { text: t, head: h, width: wd, height: ht, deep: dp }));
fs.writeFileSync(path.join(out, 'arc_write_oracle.json'), JSON.stringify({ texts, ops }));
console.log('bytes', fs.statSync(path.join(out, 'arc_write_oracle.json')).size, 'ops', ops.length, 'threw', ops.filter((o) => o.threw).length, Object.keys(texts));
